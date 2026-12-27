# Capture the actual host stream, including the original profile's own mode.
$writer = New-Object IO.StringWriter
$old = [Console]::Out
$esc = [char]27
$enable = "$esc[?1003h$esc[?1006h"
$reset = "$esc[?1000l$esc[?1002l$esc[?1003l$esc[?1006l"
$global:NebulaPreviousPSConsoleHostReadLine = { $global:TestAcceptedLine }
try {
    [Console]::SetOut($writer)
    $null = prompt
    if ($writer.ToString().Contains($reset)) { throw 'Startup must preserve existing modes' }
    foreach ($code in 0, 1, 137) {
        $global:TestAcceptedLine = 'node mode.cjs'
        if ((PSConsoleHostReadLine) -cne $global:TestAcceptedLine) { throw 'Lost input' }
        [Console]::Write($enable)
        $null = $writer.GetStringBuilder().Clear()
        & $env:ComSpec /d /c "exit $code"
        $null = prompt
        $events = $writer.ToString()
        $ordinal = [StringComparison]::Ordinal
        if (-not $events.StartsWith($reset, $ordinal) -or $events.LastIndexOf($reset, $ordinal) -ne 0) {
            throw "Expected one leading reset after command exit $code; seen=$($events.IndexOf($reset,$ordinal)) last=$($events.LastIndexOf($reset,$ordinal)) length=$($events.Length)"
        }
        if (-not $events.Contains("]133;D;$code$([char]7)") -or $global:LASTEXITCODE -ne $code) {
            throw "Reset changed status $code"
        }
        if ($events.LastIndexOf($enable, $ordinal) -lt $reset.Length) { throw 'Lost profile mode' }
        $null = $writer.GetStringBuilder().Clear()
        $null = prompt
        if ($writer.ToString().Contains($reset)) { throw 'Redraw is not a command return' }
    }
    $global:TestAcceptedLine = '   '
    $null = PSConsoleHostReadLine
    $null = $writer.GetStringBuilder().Clear()
    $null = prompt
    if ($writer.ToString().Contains($reset)) { throw 'Blank input must not clear the editor' }
} finally {
    [Console]::SetOut($old)
}
