$settingsFile = [IO.Path]::GetTempFileName()
$global:NebulaSettingsFile = $settingsFile
$capture = New-Object IO.StringWriter
$stdout = [Console]::Out
$global:ExtraPromptLines = 4
function global:Get-PSReadLineOption { [pscustomobject]@{ ExtraPromptLineCount = $global:ExtraPromptLines } }
function global:Set-PSReadLineOption {
    param($ExtraPromptLineCount)
    if ($PSBoundParameters.ContainsKey('ExtraPromptLineCount')) { $global:ExtraPromptLines = $ExtraPromptLineCount }
}
try {
    [Console]::SetOut($capture)
    foreach ($enabled in 0, 1, 0) {
        [IO.File]::WriteAllText($settingsFile, "powerline=$enabled")
        $capture.GetStringBuilder().Length = 0
        $rendered = (prompt) -join ''
        if ($enabled) {
            if (-not $rendered.Contains([char]0x276F)) { throw 'Powerline did not resume' }
        } elseif ($rendered -cne $expected -or $global:ExtraPromptLines -ne 4) {
            throw 'Disabling Powerline must restore the original PowerShell prompt and its editor layout'
        }
        $global:NebulaPreviousPSConsoleHostReadLine = { 'echo test' }
        $line = PSConsoleHostReadLine
        $events = $capture.ToString() + $rendered
        foreach ($mark in '133;A', '133;C', '133;D;', '1337;SetUserVar=pebrel_shell=') {
            if ([regex]::Matches($events, [regex]::Escape("]$mark")).Count -ne 1) { throw "Expected exactly one $mark" }
        }
        if ($line -ne 'echo test') { throw 'ReadLine lost the accepted command' }
    }

    # A profile can write straight to its host and separately return zero or more objects.
    $global:ProfileCalls = 0
    function global:prompt {
        $global:ProfileCalls++
        [Console]::Write('profile-host')
        if ($global:ProfileReturnsText) { 'first'; 'second ' }
    }
    $null = PSConsoleHostReadLine
    foreach ($mode in $false, $true) {
        $global:ProfileReturnsText = $mode
        $capture.GetStringBuilder().Length = 0
        $parts = @(prompt)
        $events = $capture.ToString()
        if ($events.IndexOf(']133;A') -lt 0 -or $events.IndexOf('profile-host') -lt $events.IndexOf(']133;A')) { throw 'Lost host output or prompt boundary' }
        if ($parts.Count -ne (2 * [int]$mode)) { throw 'Changed the number of prompt results' }
        if ($mode -and ($parts[0] -cne 'first' -or $parts[1] -cne 'second ')) { throw 'Changed the profile prompt results' }
    }
    if ($global:ProfileCalls -ne 2) { throw 'The original prompt must run once per redraw' }
} finally {
    [Console]::SetOut($stdout)
    [IO.File]::Delete($settingsFile)
}
