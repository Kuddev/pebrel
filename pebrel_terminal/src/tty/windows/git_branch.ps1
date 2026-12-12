# Windows PowerShell 5.1 decodes native command stdout using
# [Console]::OutputEncoding (OEM CP936/GBK on Chinese Windows), while git.exe
# emits branch names in UTF-8. Read native git.exe directly with UTF-8
# StandardOutputEncoding without mutating the console codepage.
function global:Get-PebrelGitBranch {
    param([string]$Directory)

    $gitCmds = @(Get-Command git -ErrorAction SilentlyContinue)
    if ($gitCmds.Count -eq 0) { return '' }
    $gitCmd = $gitCmds[0]
    while ($gitCmd -and $gitCmd.CommandType -eq 'Alias') {
        $gitCmd = $gitCmd.ResolvedCommand
    }
    if (-not $gitCmd) { return '' }
    if ($gitCmd.CommandType -ne 'Application') {
        $b = & $gitCmd rev-parse --abbrev-ref HEAD 2>$null
        $code = $ExecutionContext.SessionState.PSVariable.GetValue('global:LASTEXITCODE')
        if ($code -eq 0 -and $b) { return [string]$b }
        return ''
    }
    if (-not $Directory -or -not [System.IO.Directory]::Exists($Directory)) { return '' }
    $proc = $null
    try {
        $psi = New-Object System.Diagnostics.ProcessStartInfo
        $psi.FileName = $gitCmd.Source
        $psi.Arguments = 'rev-parse --abbrev-ref HEAD'
        $psi.WorkingDirectory = $Directory
        $psi.UseShellExecute = $false
        $psi.CreateNoWindow = $true
        $psi.RedirectStandardOutput = $true
        $psi.RedirectStandardError = $true
        $psi.StandardOutputEncoding = New-Object System.Text.UTF8Encoding($false)
        $proc = [System.Diagnostics.Process]::Start($psi)
        if (-not $proc) { return '' }
        $proc.BeginErrorReadLine()
        $out = $proc.StandardOutput.ReadToEnd()
        $proc.WaitForExit()
        if ($proc.ExitCode -eq 0 -and $out) {
            return $out.Trim()
        }
    } catch {
    } finally {
        if ($proc) { $proc.Dispose() }
    }
    ''
}
