$settingsFile = [IO.Path]::GetTempFileName()
$global:NebulaSettingsFile = $settingsFile
$capture = New-Object IO.StringWriter
$stdout = [Console]::Out
try {
    [Console]::SetOut($capture)
    [IO.File]::WriteAllText($settingsFile, "powershell_native_prompt=1`npowerline=1")
    $nativePrompt = (prompt) -join ''
    $visible = [regex]::Replace($nativePrompt, '\x1b\][^\x07]*\x07', '')
    if ($visible -cne $expected) { throw 'The original PowerShell prompt was replaced' }
    if (-not $nativePrompt.Contains("]133;A") -or -not $capture.ToString().Contains("]133;D;")) {
        throw 'Missing shell integration boundaries'
    }
    [IO.File]::WriteAllText($settingsFile, "powershell_native_prompt=0`npowerline=0")
    $simple = (prompt) -join ''
    if (-not $simple.Contains([char]0x276F)) { throw 'Missing simple Pebrel prompt' }
} finally {
    [Console]::SetOut($stdout)
    [IO.File]::Delete($settingsFile)
}
