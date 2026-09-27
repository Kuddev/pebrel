param([string]$OutputDirectory = (Join-Path $PSScriptRoot '../../dist/queuekeeper'))

$ErrorActionPreference = 'Stop'
Set-StrictMode -Version Latest
$OutputEncoding = [Console]::OutputEncoding = [Text.UTF8Encoding]::new($false)
$utf8 = [Text.UTF8Encoding]::new($false)
$destination = [IO.Path]::GetFullPath($OutputDirectory)

Push-Location $PSScriptRoot
try {
    New-Item -ItemType Directory -Path 'build' -Force | Out-Null
    Copy-Item -LiteralPath 'assets/queuekeeper.png' -Destination 'build/appicon.png' -Force
    & go run github.com/wailsapp/wails/v2/cmd/wails@v2.16.0 build -s -skipbindings -m -nosyncgomod -trimpath -webview2 error
    if ($LASTEXITCODE -ne 0) { throw 'Wails production build failed.' }

    $binary = Join-Path $PSScriptRoot 'build/bin/QueueKeeper.exe'
    $metadataJSON = & go version -m -json $binary
    if ($LASTEXITCODE -ne 0) { throw 'Reading binary metadata failed.' }
    $metadata = ($metadataJSON -join "`n") | ConvertFrom-Json
    $notice = [Text.StringBuilder]::new()
    [void]$notice.AppendLine('# QueueKeeper - third-party notices')
    [void]$notice.AppendLine('Generated from the modules linked into the production executable.')
    [void]$notice.AppendLine('The application source follows the repository LICENSE (GPL-3.0).')

    $goRoot = (& go env GOROOT).Trim()
    foreach ($name in @('LICENSE', 'PATENTS')) {
        $path = Join-Path $goRoot $name
        if (Test-Path -LiteralPath $path) {
            [void]$notice.AppendLine("`n## Go runtime / $name`n")
            [void]$notice.AppendLine([IO.File]::ReadAllText($path, $utf8))
        }
    }
    foreach ($dependency in $metadata.Deps) {
        $module = "$($dependency.Path)@$($dependency.Version)"
        $moduleJSON = & go mod download -json $module
        if ($LASTEXITCODE -ne 0) { throw "Reading module metadata failed: $module" }
        $info = ($moduleJSON -join "`n") | ConvertFrom-Json
        $licenses = @(Get-ChildItem -LiteralPath $info.Dir -File | Where-Object { $_.Name -match '^(LICENSE|LICENCE|COPYING|NOTICE|PATENTS)([.-].*)?$' })
        if ($dependency.Path -eq 'github.com/wailsapp/go-webview2') {
            $licenses += Get-Item -LiteralPath (Join-Path $info.Dir 'webviewloader/LICENSE')
        }
        if ($licenses.Count -eq 0) { throw "License requires manual review: $module" }
        [void]$notice.AppendLine("`n## $module`n")
        foreach ($license in $licenses) {
            [void]$notice.AppendLine("### $($license.Name)`n")
            [void]$notice.AppendLine([IO.File]::ReadAllText($license.FullName, $utf8))
        }
    }

    New-Item -ItemType Directory -Path $destination -Force | Out-Null
    Copy-Item -LiteralPath $binary -Destination (Join-Path $destination 'QueueKeeper.exe') -Force
    Copy-Item -LiteralPath 'README.md' -Destination (Join-Path $destination 'README.md') -Force
    Copy-Item -LiteralPath '../../LICENSE' -Destination (Join-Path $destination 'LICENSE') -Force
    [IO.File]::WriteAllText((Join-Path $destination 'THIRD-PARTY-NOTICES.txt'), $notice.ToString(), $utf8)
    $hash = (Get-FileHash -LiteralPath (Join-Path $destination 'QueueKeeper.exe') -Algorithm SHA256).Hash.ToLowerInvariant()
    [IO.File]::WriteAllText((Join-Path $destination 'SHA256SUMS.txt'), "$hash  QueueKeeper.exe`n", $utf8)
    Write-Output "Built: $(Join-Path $destination 'QueueKeeper.exe')"
    Write-Output "SHA256: $hash"
} finally {
    Pop-Location
}
