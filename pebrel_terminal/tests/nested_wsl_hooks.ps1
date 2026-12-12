param([string]$Integration = (Join-Path $PSScriptRoot '../src/tty/connection.ps1'))

$ErrorActionPreference = 'Stop'
$root = Join-Path ([IO.Path]::GetTempPath()) ('pebrel-wsl-hooks-' + [guid]::NewGuid())
$null = New-Item -ItemType Directory -Path $root
try {
    $env:PEBREL_QA_READY = Join-Path $root 'prepared.json'
    $env:PEBREL_CLI = Join-Path $root 'prepare.ps1'
    $env:PEBREL_REMOTE_HOOK_TOKEN = '0123456789abcdef0123456789abcdef'
    $global:PebrelShellToken = [Convert]::ToBase64String([Text.Encoding]::UTF8.GetBytes('pwsh:test'))
    @'
if ($env:PEBREL_QA_FAIL) { throw 'fixture failure' }
ConvertTo-Json -InputObject $args -Compress | Set-Content $env:PEBREL_QA_READY
'helper output'
'@ | Set-Content $env:PEBREL_CLI -Encoding ascii
    if ($env:OS -eq 'Windows_NT') {
        @'
@echo off
if exist "%PEBREL_QA_READY%" echo prepared
echo guest %~2 %~4 %~6
exit /b 17
'@ | Set-Content (Join-Path $root 'wsl.cmd') -Encoding ascii
    } else {
        $launcher = Join-Path $root 'wsl'
        @'
#!/bin/sh
[ ! -f "$PEBREL_QA_READY" ] || echo prepared
echo "guest $2 $4 $6"
exit 17
'@ | Set-Content $launcher -Encoding ascii
        chmod +x $launcher
    }
    $env:PATH = $root + [IO.Path]::PathSeparator + $env:PATH
    . $Integration
    $arguments = @('-d', 'Dev Guest', '-u', 'alice', '--exec', 'codex', '--user', 'guest only')
    $result = @(wsl @arguments)
    if ($LASTEXITCODE -ne 17 -or ($result -join '|') -ne 'prepared|guest Dev Guest alice codex') {
        throw "Guest started with unexpected status or output: $LASTEXITCODE / $result"
    }
    $passed = Get-Content $env:PEBREL_QA_READY | ConvertFrom-Json
    if (($passed -join '|') -ne ((@('prepare-wsl-hooks', '--') + $arguments) -join '|')) {
        throw "Guest arguments were changed: $passed"
    }
    Remove-Item $env:PEBREL_QA_READY
    $env:PEBREL_QA_FAIL = '1'
    $result = @(wsl @arguments)
    if ($LASTEXITCODE -ne 17 -or ($result -join '|') -ne 'guest Dev Guest alice codex') {
        throw 'A failed setup must still launch WSL.'
    }
    Remove-Item Env:PEBREL_QA_FAIL
    Remove-Item Env:PEBREL_REMOTE_HOOK_TOKEN
    $result = @(wsl @arguments)
    if (($result -join '|') -ne 'guest Dev Guest alice codex') { throw 'Disabled hook was installed.' }
    function global:wsl { 'user function' }
    . $Integration
    if ((wsl) -ne 'user function') { throw 'User wsl function was replaced.' }
} finally {
    Remove-Item -LiteralPath $root -Recurse -Force
}
