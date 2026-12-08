param(
    [Parameter(Mandatory = $true)][string]$TestExecutable,
    [Parameter(Mandatory = $true)][string]$OutputDirectory
)

$ErrorActionPreference = 'Stop'
$TestExecutable = (Resolve-Path $TestExecutable).Path
$OutputDirectory = [IO.Path]::GetFullPath($OutputDirectory)
if (Test-Path $OutputDirectory) { throw 'Use a fresh spinner acceptance directory.' }
[void](New-Item -ItemType Directory -Path $OutputDirectory)
. (Join-Path $PSScriptRoot 'native-window-capture.ps1')

$operatingSystem = Get-CimInstance Win32_OperatingSystem
$environment = [ordered]@{
    os = $operatingSystem.Caption
    version = $operatingSystem.Version
    build = $operatingSystem.BuildNumber
    remoteSession = [NativeWindowCapture]::GetSystemMetrics(0x1000) -ne 0
    hardwareBeforeSoftwarePolicy = [Microsoft.Win32.Registry]::GetValue(
        'HKEY_LOCAL_MACHINE\SOFTWARE\Policies\Microsoft\Windows NT\Terminal Services',
        'bEnumerateHWBeforeSW', $null)
    displayControllers = @(Get-CimInstance Win32_VideoController | Select-Object Name, DriverVersion)
}
$environment | ConvertTo-Json -Depth 4 | Set-Content (Join-Path $OutputDirectory 'environment.json') -Encoding utf8

$start = [Diagnostics.ProcessStartInfo]::new($TestExecutable)
$start.UseShellExecute = $false
$start.RedirectStandardOutput = $true
$start.RedirectStandardError = $true
foreach ($argument in @('native_spinner_cadence', '--ignored', '--nocapture', '--test-threads=1')) {
    $start.ArgumentList.Add($argument)
}
$start.Environment['PEBREL_SPINNER_QA_DIR'] = $OutputDirectory
$start.Environment['PEBREL_CONFIG_DIR'] = Join-Path $OutputDirectory 'config'
$process = [Diagnostics.Process]::Start($start)
$stdout = $process.StandardOutput.ReadToEndAsync()
$stderr = $process.StandardError.ReadToEndAsync()
try {
    $readyPath = Join-Path $OutputDirectory 'ready.json'
    $deadline = [DateTime]::UtcNow.AddSeconds(40)
    while (!(Test-Path $readyPath) -and !$process.HasExited -and [DateTime]::UtcNow -lt $deadline) {
        Start-Sleep -Milliseconds 100
    }
    if (!(Test-Path $readyPath)) { throw 'Native spinner fixture did not become ready.' }
    $ready = Get-Content -Raw $readyPath | ConvertFrom-Json
    if ($ready.pid -ne $process.Id) { throw 'Fixture PID differs from the owned process.' }
    if (!$ready.gpu -or !$ready.gpu.device_name) { throw 'Fixture did not identify its render adapter.' }
    $handle = [NativeWindowCapture]::Find($process.Id)
    if ($handle -eq [IntPtr]::Zero) { throw 'Fixture has no native window.' }

    $process.Refresh()
    $before = $process.TotalProcessorTime.TotalSeconds
    $clock = [Diagnostics.Stopwatch]::StartNew()
    Start-Sleep -Seconds 5
    $process.Refresh()
    $cpu = $process.TotalProcessorTime.TotalSeconds - $before
    $clock.Stop()
    [ordered]@{
        cpuSeconds = $cpu
        elapsedSeconds = $clock.Elapsed.TotalSeconds
        percentOfOneCore = 100 * $cpu / $clock.Elapsed.TotalSeconds
        percentOfMachine = 100 * $cpu / $clock.Elapsed.TotalSeconds / [Environment]::ProcessorCount
        logicalProcessors = [Environment]::ProcessorCount
        gpu = $ready.gpu
    } | ConvertTo-Json | Set-Content (Join-Path $OutputDirectory 'cpu.json') -Encoding utf8

    $rect = [NativeWindowCapture+Rect]::new()
    if (![NativeWindowCapture]::GetWindowRect($handle, [ref]$rect)) { throw 'GetWindowRect failed.' }
    $bitmap = [Drawing.Bitmap]::new($rect.Right - $rect.Left, $rect.Bottom - $rect.Top)
    $graphics = [Drawing.Graphics]::FromImage($bitmap)
    try {
        $dc = $graphics.GetHdc()
        try {
            if (![NativeWindowCapture]::PrintWindow($handle, $dc, 2)) { throw 'PrintWindow failed.' }
        } finally { $graphics.ReleaseHdc($dc) }
        $bitmap.Save((Join-Path $OutputDirectory 'spinner.png'), [Drawing.Imaging.ImageFormat]::Png)
    } finally {
        $graphics.Dispose()
        $bitmap.Dispose()
    }
    Set-Content (Join-Path $OutputDirectory 'capture-complete') 'captured' -Encoding utf8
    if (!$process.WaitForExit(10000)) { throw 'Native spinner fixture did not exit.' }
    if ($process.ExitCode -ne 0) { throw "Native spinner fixture failed: $($process.ExitCode)." }
    $metrics = Get-Content -Raw (Join-Path $OutputDirectory 'metrics.json') | ConvertFrom-Json
    if ($metrics.updates_per_second -lt 55 -or $metrics.updates_per_second -gt 60.5) {
        throw 'Native spinner cadence is outside its running frame budget.'
    }
    if ($metrics.content_renders -ge $metrics.phase_updates / 4) {
        throw 'Native spinner animation is repeatedly rebuilding workspace content.'
    }
    $metrics | ConvertTo-Json
} finally {
    if (!$process.HasExited) { $process.Kill($true); $process.WaitForExit() }
    [IO.File]::WriteAllText((Join-Path $OutputDirectory 'stdout.log'), $stdout.GetAwaiter().GetResult())
    [IO.File]::WriteAllText((Join-Path $OutputDirectory 'stderr.log'), $stderr.GetAwaiter().GetResult())
    $process.Dispose()
}
