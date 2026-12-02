$ErrorActionPreference = 'Stop'
if ($env:RUNNER_ENVIRONMENT -ne 'github-hosted' -or $env:RUNNER_ARCH -ne 'ARM64') {
    throw 'This setup expects the disposable Windows ARM64 runner.'
}
# The inbox launcher can foreground its 60-second installation dialog while the
# GPUI picker is open. Install the signed Microsoft release before recording focus.
$file = Join-Path $env:RUNNER_TEMP 'wsl.3.0.5.0.arm64.msi'
$source = 'https://github.com/microsoft/WSL/releases/download/3.0.5/wsl.3.0.5.0.arm64.msi'
curl.exe --fail --silent --show-error --location --retry 2 --output $file $source
if ($LASTEXITCODE -ne 0) { throw 'Could not download the WSL runtime.' }
if ((Get-FileHash -Algorithm SHA256 $file).Hash -ne '0596d4e3f4df1d7c78eed39ac83576863a9fd663c90fac35f76ba7d2c8d79157') {
    throw 'Unexpected WSL package digest.'
}
$signature = Get-AuthenticodeSignature $file
if ($signature.Status -ne 'Valid' -or $signature.SignerCertificate.Subject -notmatch 'Microsoft Corporation') {
    throw 'Expected a valid Microsoft signature on the WSL installer.'
}
$process = Start-Process msiexec.exe -ArgumentList @('/i', $file, '/qn', '/norestart') -PassThru -Wait
if ($process.ExitCode -notin @(0, 3010)) { throw "WSL installation returned $($process.ExitCode)." }
& "$env:WINDIR/System32/wsl.exe" --version
if ($LASTEXITCODE -ne 0) { throw 'The WSL launcher did not report its installed version.' }
