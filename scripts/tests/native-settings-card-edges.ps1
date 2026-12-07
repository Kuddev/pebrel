param(
    [Parameter(Mandatory = $true)][string]$TestExecutable,
    [Parameter(Mandatory = $true)][string]$OutputDirectory
)

$ErrorActionPreference = 'Stop'
$TestExecutable = (Resolve-Path $TestExecutable).Path
$OutputDirectory = [IO.Path]::GetFullPath($OutputDirectory)
if (Test-Path $OutputDirectory) { throw 'Use a fresh settings card acceptance directory.' }
[void](New-Item -ItemType Directory -Path $OutputDirectory)
. (Join-Path $PSScriptRoot 'native-window-capture.ps1')

$reports = @()
foreach ($theme in @('Nord', 'NordLight')) {
    foreach ($mode in @('cursor', 'interface')) {
        $directory = Join-Path $OutputDirectory "$theme-$mode"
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
        $start.Environment['PEBREL_THEME_QA_MODE'] = $mode
        $start.Environment['PEBREL_THEME_QA_LIGHT'] = if ($theme -eq 'NordLight') { '1' } else { '0' }
        $start.Environment['PEBREL_THEME_QA_WIDTH'] = '1000'
        $start.Environment['PEBREL_THEME_QA_HEIGHT'] = '800'
        $process = [Diagnostics.Process]::Start($start)
        $stdout = $process.StandardOutput.ReadToEndAsync()
        $stderr = $process.StandardError.ReadToEndAsync()
        try {
            $readyPath = Join-Path $directory 'ready.json'
            $deadline = [DateTime]::UtcNow.AddSeconds(40)
            while (!(Test-Path $readyPath) -and !$process.HasExited -and [DateTime]::UtcNow -lt $deadline) {
                Start-Sleep -Milliseconds 100
            }
            if (!(Test-Path $readyPath)) { throw 'Native settings fixture did not become ready.' }
            $ready = Get-Content -Raw $readyPath | ConvertFrom-Json
            if ($ready.pid -ne $process.Id) { throw 'Fixture PID differs from the owned process.' }
            $label = if ($mode -eq 'cursor') { '光标' } else { '界面' }
            $card = $ready.bounds."settings-group-card-$label"
            if (!$card -or $card.width -lt 100 -or $card.y -lt 0) { throw 'Expected a visible settings card.' }
            $handle = [NativeWindowCapture]::Find($process.Id)
            if ($handle -eq [IntPtr]::Zero) { throw 'Fixture has no native window.' }
            $rect = [NativeWindowCapture+Rect]::new()
            $client = [NativeWindowCapture+Point]::new()
            if (![NativeWindowCapture]::GetWindowRect($handle, [ref]$rect)) { throw 'GetWindowRect failed.' }
            if (![NativeWindowCapture]::ClientToScreen($handle, [ref]$client)) { throw 'ClientToScreen failed.' }
            $scale = [NativeWindowCapture]::GetDpiForWindow($handle) / 96.0
            if ($scale -le 0) { throw 'Cannot determine native window scale.' }
            $bitmap = [Drawing.Bitmap]::new($rect.Right - $rect.Left, $rect.Bottom - $rect.Top)
            $graphics = [Drawing.Graphics]::FromImage($bitmap)
            try {
                $dc = $graphics.GetHdc()
                try {
                    if (![NativeWindowCapture]::PrintWindow($handle, $dc, 2)) { throw 'PrintWindow failed.' }
                } finally { $graphics.ReleaseHdc($dc) }
                $bitmap.Save((Join-Path $directory 'settings.png'), [Drawing.Imaging.ImageFormat]::Png)
                $x = [int][Math]::Floor($client.X - $rect.Left + ($card.x + $card.width / 2) * $scale)
                $top = [int][Math]::Floor($client.Y - $rect.Top + $card.y * $scale)
                $profile = @(0..([int][Math]::Ceiling(10 * $scale)) | ForEach-Object {
                    $color = $bitmap.GetPixel($x, $top + $_)
                    @($color.R, $color.G, $color.B) -join ','
                })
                $reports += [ordered]@{ theme = $theme; mode = $mode; card = $card; scale = $scale; profile = $profile }
            } finally {
                $graphics.Dispose()
                $bitmap.Dispose()
            }
            Set-Content (Join-Path $directory 'capture-complete') 'captured' -Encoding utf8
            if (!$process.WaitForExit(10000)) { throw 'Native settings fixture did not exit.' }
            if ($process.ExitCode -ne 0) { throw "Native settings fixture failed: $($process.ExitCode)." }
        } finally {
            if (!$process.HasExited) { $process.Kill($true); $process.WaitForExit() }
            [IO.File]::WriteAllText((Join-Path $directory 'stdout.log'), $stdout.GetAwaiter().GetResult())
            [IO.File]::WriteAllText((Join-Path $directory 'stderr.log'), $stderr.GetAwaiter().GetResult())
            $process.Dispose()
        }
    }
}
$reports | ConvertTo-Json -Depth 8 | Set-Content (Join-Path $OutputDirectory 'profiles.json') -Encoding utf8
foreach ($theme in @('Nord', 'NordLight')) {
    $pair = @($reports | Where-Object { $_.theme -eq $theme })
    if ($pair.Count -ne 2 -or $pair[0].card.height -ge $pair[1].card.height) {
        throw 'The acceptance must compare a short card with a taller card.'
    }
    if (($pair[0].profile -join ';') -ne ($pair[1].profile -join ';')) {
        throw "Settings card edge pixels differ between Cursor and Interface in $theme."
    }
}
Set-Content (Join-Path $OutputDirectory 'acceptance.txt') 'Both themes have identical edge pixels across card heights.' -Encoding utf8
