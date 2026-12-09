param(
    [Parameter(Mandatory = $true)][string]$TestExecutable,
    [Parameter(Mandatory = $true)][string]$OutputDirectory
)
$ErrorActionPreference = 'Stop'
$TestExecutable = (Resolve-Path $TestExecutable).Path
$OutputDirectory = [IO.Path]::GetFullPath($OutputDirectory)
if (Test-Path $OutputDirectory) { throw 'Use a fresh scrollbar acceptance directory.' }
[void](New-Item -ItemType Directory -Path $OutputDirectory)
. (Join-Path $PSScriptRoot 'native-window-capture.ps1')
Add-Type @'
using System;
using System.Runtime.InteropServices;
public static class ScrollbarPointer {
    [DllImport("user32.dll")] public static extern bool SetForegroundWindow(IntPtr window);
    [DllImport("user32.dll")] public static extern IntPtr SendMessage(IntPtr window, uint message, IntPtr wParam, IntPtr lParam);
}
'@
$reports = @()
foreach ($theme in @('Nord', 'NordLight')) {
    $directory = Join-Path $OutputDirectory $theme
    [void](New-Item -ItemType Directory -Path $directory)
    $start = [Diagnostics.ProcessStartInfo]::new($TestExecutable)
    $start.UseShellExecute = $false
    $start.RedirectStandardOutput = $true
    $start.RedirectStandardError = $true
    foreach ($argument in @('native_theme_picker_visual_review', '--ignored', '--nocapture', '--test-threads=1')) {
        $start.ArgumentList.Add($argument)
    }
    $start.Environment['PEBREL_THEME_QA_DIR'] = $directory
    $start.Environment['PEBREL_CONFIG_DIR'] = Join-Path $directory 'config'
    $start.Environment['PEBREL_THEME_QA_MODE'] = 'sidebar'
    $start.Environment['PEBREL_THEME_QA_LIGHT'] = if ($theme -eq 'NordLight') { '1' } else { '0' }
    $start.Environment['PEBREL_THEME_QA_WIDTH'] = '1000'
    $start.Environment['PEBREL_THEME_QA_HEIGHT'] = '400'
    $handle = [IntPtr]::Zero
    $process = [Diagnostics.Process]::Start($start)
    $stdout = $process.StandardOutput.ReadToEndAsync()
    $stderr = $process.StandardError.ReadToEndAsync()
    try {
        $readyPath = Join-Path $directory 'ready.json'
        $deadline = [DateTime]::UtcNow.AddSeconds(40)
        while (!(Test-Path $readyPath) -and !$process.HasExited -and [DateTime]::UtcNow -lt $deadline) {
            Start-Sleep -Milliseconds 100
        }
        if (!(Test-Path $readyPath)) { throw 'Settings fixture did not become ready.' }
        $ready = Get-Content -Raw $readyPath | ConvertFrom-Json
        if ($ready.pid -ne $process.Id) { throw 'Fixture PID mismatch.' }
        $handle = [NativeWindowCapture]::Find($process.Id)
        if ($handle -eq [IntPtr]::Zero) { throw 'Fixture has no visible window.' }
        $rect = [NativeWindowCapture+Rect]::new()
        $client = [NativeWindowCapture+Point]::new()
        if (![NativeWindowCapture]::GetWindowRect($handle, [ref]$rect)) { throw 'GetWindowRect failed.' }
        if (![NativeWindowCapture]::ClientToScreen($handle, [ref]$client)) { throw 'ClientToScreen failed.' }
        $scale = [NativeWindowCapture]::GetDpiForWindow($handle) / 96.0
        $track = $ready.bounds.'settings-nav-scrollbar'
        $sidebar = $ready.bounds.'settings-sidebar'
        $back = $ready.bounds.'settings-back'
        if (!$track -or !$sidebar -or !$back -or $scale -le 0) { throw 'Missing layout geometry.' }
        [void][ScrollbarPointer]::SetForegroundWindow($handle)
        # Deliver one ordered Win32 event stream to the fixture. Mixing desktop
        # mouse_event injection with sent moves can lose button-down on hosted desktops.
        function Send-Pointer([uint32]$message, [double]$x, [double]$y, [int]$buttons = 0) {
            $px = [int][Math]::Round($x * $scale)
            $py = [int][Math]::Round($y * $scale)
            [void][ScrollbarPointer]::SendMessage($handle, $message, [IntPtr]$buttons, [IntPtr](($py -shl 16) -bor $px))
            Start-Sleep -Milliseconds 250
        }
        function Move-Pointer([double]$x, [double]$y, [bool]$drag = $false) {
            Send-Pointer 0x0200 $x $y ([int]$drag)
        }
        function Capture-Track([string]$name) {
            $bitmap = [Drawing.Bitmap]::new($rect.Right - $rect.Left, $rect.Bottom - $rect.Top)
            $graphics = [Drawing.Graphics]::FromImage($bitmap)
            try {
                $dc = $graphics.GetHdc()
                try {
                    if (![NativeWindowCapture]::PrintWindow($handle, $dc, 2)) { throw 'PrintWindow failed.' }
                } finally { $graphics.ReleaseHdc($dc) }
                $bitmap.Save((Join-Path $directory "$name.png"), [Drawing.Imaging.ImageFormat]::Png)
                $x = [int][Math]::Round($client.X - $rect.Left + ($track.x + $track.width - 6) * $scale)
                $top = [int][Math]::Ceiling($client.Y - $rect.Top + ($track.y + 4) * $scale)
                $bottom = [int][Math]::Floor($client.Y - $rect.Top + ($track.y + $track.height - 4) * $scale)
                return @(for ($y = $top; $y -lt $bottom; $y++) { $bitmap.GetPixel($x, $y).ToArgb() })
            } finally { $graphics.Dispose(); $bitmap.Dispose() }
        }
        $middle = $track.y + $track.height / 2
        Move-Pointer ($sidebar.x + $sidebar.width + 80) $middle
        $outside = Capture-Track 'outside'
        Move-Pointer ($sidebar.x + $sidebar.width / 2) $middle
        $hover = Capture-Track 'sidebar-hover'
        if (($hover -join ',') -eq ($outside -join ',')) { throw 'Sidebar hover did not reveal a scrollbar.' }
        Move-Pointer ($back.x + $back.width / 2) ($back.y + $back.height / 2)
        $header = Capture-Track 'header-hover'
        if (($hover -join ',') -ne ($header -join ',')) { throw 'Moving over fixed sidebar controls hid the scrollbar.' }
        Move-Pointer ($sidebar.x + $sidebar.width + 80) $middle
        $left = Capture-Track 'leave'
        if (($outside -join ',') -ne ($left -join ',')) { throw 'Scrollbar did not hide on leave.' }
        $x = $track.x + 2
        $y = $track.y + 6
        Move-Pointer $x $y
        Send-Pointer 0x0201 $x $y 1
        $pressed = Capture-Track 'pressed'
        if (($outside -join ',') -eq ($pressed -join ',')) { throw 'Button-down did not keep the scrollbar visible.' }
        Move-Pointer ($sidebar.width + 60) ($track.y + $track.height - 10) $true
        $drag = Capture-Track 'drag-outside'
        if (($outside -join ',') -eq ($drag -join ',')) { throw 'Dragging outside hid the scrollbar.' }
        if (($pressed -join ',') -eq ($drag -join ',')) { throw 'Dragging did not move the scrollbar thumb.' }
        Send-Pointer 0x0202 ($sidebar.width + 60) ($track.y + $track.height - 10)
        Move-Pointer ($sidebar.width + 60) $middle
        $released = Capture-Track 'released'
        if (($outside -join ',') -ne ($released -join ',')) { throw 'Released scrollbar remained visible outside.' }
        $reports += [ordered]@{ theme = $theme; scale = $scale; input = 'Win32 window messages'; hover = $true; header = $true; leave = $true; press = $true; drag = $true; release = $true }
        Set-Content (Join-Path $directory 'capture-complete') 'captured' -Encoding utf8
        if (!$process.WaitForExit(10000) -or $process.ExitCode -ne 0) { throw 'Native fixture failed to exit successfully.' }
    } finally {
        if ($handle -and !$process.HasExited) {
            [void][ScrollbarPointer]::SendMessage($handle, 0x0202, [IntPtr]::Zero, [IntPtr]::Zero)
        }
        if (!$process.HasExited) { $process.Kill($true); $process.WaitForExit() }
        [IO.File]::WriteAllText((Join-Path $directory 'stdout.log'), $stdout.GetAwaiter().GetResult())
        [IO.File]::WriteAllText((Join-Path $directory 'stderr.log'), $stderr.GetAwaiter().GetResult())
        $process.Dispose()
    }
}
$reports | ConvertTo-Json -Depth 5 | Set-Content (Join-Path $OutputDirectory 'acceptance.json') -Encoding utf8
