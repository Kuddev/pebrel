use std::process::Command;

use super::{NEBULA_PROMPT_PS1, PS_PRELUDE, run_powershell_case};

fn git(dir: &std::path::Path, args: &[&str]) {
    let output = Command::new("git")
        .current_dir(dir)
        .args(args)
        .output()
        .expect("git must be installed on Windows CI");
    assert!(
        output.status.success(),
        "git {args:?} failed:\nstdout: {}\nstderr: {}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr),
    );
}

#[test]
fn powershell_git_branch_helper_uses_utf8_process_stdout() {
    assert!(NEBULA_PROMPT_PS1.contains("function global:Get-PebrelGitBranch"));
    assert!(
        NEBULA_PROMPT_PS1
            .contains("StandardOutputEncoding = New-Object System.Text.UTF8Encoding($false)")
    );
}

#[test]
fn powershell_prompt_preserves_utf8_chinese_git_branch_under_gbk_codepage() {
    let root = std::env::temp_dir().join(format!(
        "pebrel-ps-git-utf8-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| d.as_nanos()),
    ));
    let repo = root.join("repo");
    let non_repo = root.join("plain");
    std::fs::create_dir_all(&repo).expect("create repo dir");
    std::fs::create_dir_all(&non_repo).expect("create non-repo dir");

    git(&repo, &["init", "-q"]);
    git(&repo, &["checkout", "-q", "-b", "feature/20261130-反向流程"]);
    git(
        &repo,
        &[
            "-c",
            "user.name=Pebrel Test",
            "-c",
            "user.email=test@pebrel.invalid",
            "-c",
            "commit.gpgsign=false",
            "commit",
            "-q",
            "--allow-empty",
            "-m",
            "init",
        ],
    );

    let repo_str = repo.display().to_string().replace('\'', "''");
    let non_repo_str = non_repo.display().to_string().replace('\'', "''");
    let checks = format!(
        r#"
$ErrorActionPreference = 'Stop'
Set-StrictMode -Version Latest
if ($PSVersionTable.PSEdition -eq 'Core') {{
    [System.Text.Encoding]::RegisterProvider([System.Text.CodePagesEncodingProvider]::Instance)
}}
$gbk = [System.Text.Encoding]::GetEncoding(936)
$savedEnc = [Console]::OutputEncoding
$changedEnc = $false
try {{
    [Console]::OutputEncoding = $gbk
    $changedEnc = $true
}} catch {{
    # Headless Windows PowerShell 5.1 hosts without an attached console throw
    # IOException ("The handle is invalid") from SetConsoleOutputCP.
    if ($PSVersionTable.PSEdition -eq 'Core') {{ throw }}
}}
$expectedCp = [Console]::OutputEncoding.CodePage
try {{
    Push-Location -LiteralPath '{repo_str}'
    try {{
        $rendered = prompt
        if (-not $rendered.Contains('feature/20261130-反向流程')) {{
            throw "Expected UTF-8 Chinese branch in prompt, got: $rendered"
        }}
        if ($rendered.Contains('鍙嶅悜娴佺▼')) {{
            throw "Mojibake branch leaked into prompt: $rendered"
        }}
        if ([Console]::OutputEncoding.CodePage -ne $expectedCp) {{
            throw "Console OutputEncoding was mutated from $expectedCp to $([Console]::OutputEncoding.CodePage)"
        }}
    }} finally {{ Pop-Location }}

    if ((Get-PebrelGitBranch '{non_repo_str}') -ne '') {{
        throw 'Non-git directory must return empty branch'
    }}

    # Strict-mode regression: missing git command or mock function without LASTEXITCODE must not throw.
    $savedPath = $env:PATH
    try {{
        $env:PATH = ''
        if ((Get-PebrelGitBranch '{repo_str}') -ne '') {{
            throw 'Missing git must return empty branch'
        }}
    }} finally {{
        $env:PATH = $savedPath
    }}
}} finally {{
    if ($changedEnc) {{
        [Console]::OutputEncoding = $savedEnc
    }}
}}
"#
    );

    for executable in ["powershell", "pwsh"] {
        run_powershell_case(executable, PS_PRELUDE, &checks);
    }

    let _ = std::fs::remove_dir_all(&root);
}
