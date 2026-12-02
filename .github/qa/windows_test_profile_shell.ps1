param([Parameter(Mandatory = $true)][string]$OutputPath)
$ErrorActionPreference = 'Stop'
$names = @('Microsoft.Windows.ShellExperienceHost', 'Microsoft.Windows.StartMenuExperienceHost',
    'MicrosoftWindows.Client.Core', 'MicrosoftWindows.Client.CBS')
$records = @()
foreach ($directory in Get-ChildItem -Directory "$env:WINDIR/SystemApps") {
    $manifest = Join-Path $directory.FullName 'AppxManifest.xml'
    if (-not (Test-Path -LiteralPath $manifest)) { continue }
    $identity = ([xml](Get-Content -Raw -LiteralPath $manifest)).Package.Identity.Name
    if ($identity -notin $names) { continue }
    $before = @(Get-AppxPackage -Name $identity -ErrorAction SilentlyContinue)
    $failure = $null
    if ($before.Count -eq 0) {
        try {
            Add-AppxPackage -DisableDevelopmentMode -Register $manifest -ErrorAction Stop
        } catch {
            $failure = $_.Exception.Message
        }
    }
    $after = @(Get-AppxPackage -Name $identity -ErrorAction SilentlyContinue)
    $records += [pscustomobject]@{
        name = $identity
        installedBefore = $before.Count
        installedAfter = $after.Count
        status = @($after | ForEach-Object { [string]$_.Status })
        error = $failure
    }
}
ConvertTo-Json -Depth 4 -InputObject $records | Set-Content -Encoding UTF8 -LiteralPath $OutputPath
