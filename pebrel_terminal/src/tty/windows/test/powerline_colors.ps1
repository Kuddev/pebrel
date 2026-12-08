function global:git { $global:LASTEXITCODE = 0; 'test-branch' }
$rendered = prompt
$colors = [regex]::Matches($rendered, '\x1b\[(?:38|48);5;(\d+)m')
if ($colors.Count -eq 0) { throw 'No indexed prompt colors' }
foreach ($color in $colors) {
    if ([int]$color.Groups[1].Value -gt 15) {
        throw "Prompt occupied extended color $($color.Groups[1].Value)"
    }
}
$e = [char]27
if (-not $rendered.Contains("$e[49m$e[39m  $((Get-Location).Path)  ")) {
    throw 'Path must use theme default foreground and background'
}
if (-not $rendered.Contains("$e[49m$e[39m $([char]0xf017)")) {
    throw 'Clock must use theme default foreground and background'
}
if ($rendered -notlike '*test-branch*') { throw 'Missing branch' }
if ($rendered -notlike "*$e]133;A*") { throw 'Missing prompt boundary' }
