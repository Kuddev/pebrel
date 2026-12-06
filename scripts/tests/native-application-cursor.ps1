param(
    [Parameter(Mandatory = $true)][string]$TestExecutable,
    [Parameter(Mandatory = $true)][string]$OutputDirectory,
    [switch]$ExpectLowContrast
)

$ErrorActionPreference = 'Stop'
$TestExecutable = (Resolve-Path $TestExecutable).Path
$OutputDirectory = [IO.Path]::GetFullPath($OutputDirectory)
if (Test-Path $OutputDirectory) { throw 'Use a fresh cursor acceptance directory.' }
[void](New-Item -ItemType Directory -Path $OutputDirectory)
Add-Type -AssemblyName System.Drawing
Add-Type @'
using System;
using System.Runtime.InteropServices;
public static class CursorCapture {
    public struct Rect { public int Left, Top, Right, Bottom; }
    public struct Point { public int X, Y; }
    public delegate bool Enumerate(IntPtr window, IntPtr context);
    [DllImport("user32.dll")] public static extern bool EnumWindows(Enumerate callback, IntPtr context);
    [DllImport("user32.dll")] public static extern uint GetWindowThreadProcessId(IntPtr window, out uint pid);
    [DllImport("user32.dll")] public static extern bool IsWindowVisible(IntPtr window);
    [DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr window, out Rect rect);
    [DllImport("user32.dll")] public static extern bool ClientToScreen(IntPtr window, ref Point point);
    [DllImport("user32.dll")] public static extern bool PrintWindow(IntPtr window, IntPtr dc, uint flags);
    [DllImport("shcore.dll")] public static extern int SetProcessDpiAwareness(int value);
    public static IntPtr Find(uint pid) {
        IntPtr found = IntPtr.Zero;
        long largest = 0;
        EnumWindows(delegate(IntPtr window, IntPtr context) {
            uint owner;
            GetWindowThreadProcessId(window, out owner);
            Rect rect;
            if (owner == pid && IsWindowVisible(window) && GetWindowRect(window, out rect)) {
                long area = (long)(rect.Right - rect.Left) * (rect.Bottom - rect.Top);
                if (area > largest) { largest = area; found = window; }
            }
            return true;
        }, IntPtr.Zero);
        return found;
    }
}
'@
[void][CursorCapture]::SetProcessDpiAwareness(2)

function Get-Luminance($Color) {
    $channels = @($Color.R, $Color.G, $Color.B) | ForEach-Object {
        $value = $_ / 255.0
        if ($value -le 0.04045) { $value / 12.92 }
        else { [Math]::Pow(($value + 0.055) / 1.055, 2.4) }
    }
    return 0.2126 * $channels[0] + 0.7152 * $channels[1] + 0.0722 * $channels[2]
}

$reports = @()
foreach ($theme in @('Nord', 'MintLight', 'ReportedGrey')) {
    foreach ($glyph in @('inverse', 'block')) {
        $directory = Join-Path $OutputDirectory "$theme-$glyph"
        $config = Join-Path $directory 'config'
        [void](New-Item -ItemType Directory -Path $config -Force)
        $start = [Diagnostics.ProcessStartInfo]::new($TestExecutable)
        $start.UseShellExecute = $false
        $start.RedirectStandardOutput = $true
        $start.RedirectStandardError = $true
        foreach ($argument in @('native_application_cursor_contrast_preview', '--ignored', '--nocapture', '--test-threads=1')) {
            $start.ArgumentList.Add($argument)
        }
        $start.Environment['PEBREL_CURSOR_QA_DIR'] = $directory
        $start.Environment['PEBREL_CONFIG_DIR'] = $config
        $start.Environment['PEBREL_CURSOR_QA_THEME'] = if ($theme -eq 'ReportedGrey') { 'Nord' } else { $theme }
        if ($theme -eq 'ReportedGrey') { $start.Environment['PEBREL_CURSOR_QA_REPORTED_SURFACE'] = '1' }
        else { [void]$start.Environment.Remove('PEBREL_CURSOR_QA_REPORTED_SURFACE') }
        $start.Environment['PEBREL_CURSOR_QA_GLYPH'] = $glyph
        $process = [Diagnostics.Process]::Start($start)
        $stdout = $process.StandardOutput.ReadToEndAsync()
        $stderr = $process.StandardError.ReadToEndAsync()
        try {
            $readyPath = Join-Path $directory 'ready.json'
            $deadline = [DateTime]::UtcNow.AddSeconds(30)
            while (!(Test-Path $readyPath) -and !$process.HasExited -and [DateTime]::UtcNow -lt $deadline) {
                Start-Sleep -Milliseconds 100
            }
            if (!(Test-Path $readyPath)) { throw 'Native cursor fixture did not become ready.' }
            $ready = Get-Content -Raw $readyPath | ConvertFrom-Json
            if ($ready.pid -ne $process.Id) { throw 'Fixture PID differs from the owned process.' }
            $handle = [CursorCapture]::Find($process.Id)
            if ($handle -eq [IntPtr]::Zero) { throw 'Fixture has no visible native window.' }
            $rect = [CursorCapture+Rect]::new()
            $client = [CursorCapture+Point]::new()
            if (![CursorCapture]::GetWindowRect($handle, [ref]$rect)) { throw 'GetWindowRect failed.' }
            if (![CursorCapture]::ClientToScreen($handle, [ref]$client)) { throw 'ClientToScreen failed.' }
            $bitmap = [Drawing.Bitmap]::new($rect.Right - $rect.Left, $rect.Bottom - $rect.Top)
            $graphics = [Drawing.Graphics]::FromImage($bitmap)
            try {
                $dc = $graphics.GetHdc()
                try {
                    if (![CursorCapture]::PrintWindow($handle, $dc, 2)) { throw 'PrintWindow failed.' }
                } finally { $graphics.ReleaseHdc($dc) }
                $bitmap.Save((Join-Path $directory 'cursor.png'), [Drawing.Imaging.ImageFormat]::Png)
                $x = [int][Math]::Floor($client.X - $rect.Left + ($ready.origin[0] + ($ready.cursor[0] + 0.5) * $ready.cell[0]) * $ready.scale)
                $y = [int][Math]::Floor($client.Y - $rect.Top + ($ready.origin[1] + ($ready.cursor[1] + 0.5) * $ready.cell[1]) * $ready.scale)
                $backgroundX = $x + [int][Math]::Round(3 * $ready.cell[0] * $ready.scale)
                $cursor = $bitmap.GetPixel($x, $y)
                $background = $bitmap.GetPixel($backgroundX, $y)
                $actualBackground = @($background.R, $background.G, $background.B)
                for ($channel = 0; $channel -lt 3; $channel++) {
                    if ([Math]::Abs($actualBackground[$channel] - $ready.background[$channel]) -gt 1) {
                        throw 'Captured background differs from the terminal surface.'
                    }
                }
                $a = Get-Luminance $cursor
                $b = Get-Luminance $background
                $contrast = ([Math]::Max($a, $b) + 0.05) / ([Math]::Min($a, $b) + 0.05)
                $report = [ordered]@{
                    theme = $theme; glyph = $glyph; contrast = $contrast
                    cursor = @($cursor.R, $cursor.G, $cursor.B)
                    background = @($background.R, $background.G, $background.B)
                    cursor_pixel = @($x, $y); background_pixel = @($backgroundX, $y)
                    scale = $ready.scale
                }
                $reports += $report
                $report | ConvertTo-Json | Set-Content (Join-Path $directory 'pixels.json') -Encoding utf8
                if ($ExpectLowContrast) {
                    if ($contrast -ge 3.0) { throw "Baseline unexpectedly reached contrast $contrast." }
                } elseif ($contrast -lt 3.0) {
                    throw "Application cursor contrast is only $contrast in $theme/$glyph."
                }
            } finally {
                $graphics.Dispose()
                $bitmap.Dispose()
            }
            Set-Content (Join-Path $directory 'capture-complete') 'captured' -Encoding utf8
            if (!$process.WaitForExit(10000)) { throw 'Native fixture did not exit after capture.' }
            if ($process.ExitCode -ne 0) { throw "Native fixture failed: $($process.ExitCode)." }
        } finally {
            if (!$process.HasExited) { $process.Kill($true); $process.WaitForExit() }
            [IO.File]::WriteAllText((Join-Path $directory 'stdout.log'), $stdout.GetAwaiter().GetResult())
            [IO.File]::WriteAllText((Join-Path $directory 'stderr.log'), $stderr.GetAwaiter().GetResult())
            $process.Dispose()
        }
    }
}
$reports | ConvertTo-Json -Depth 5 | Set-Content (Join-Path $OutputDirectory 'acceptance.json') -Encoding utf8
