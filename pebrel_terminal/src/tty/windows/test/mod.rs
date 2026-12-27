mod bash_input;
mod git_branch_encoding;
mod provider_listing;
use std::io::Write;
use std::process::{Command, Stdio};

use crate::tty::windows::{
    NEBULA_BASH_RC, NEBULA_PROMPT_PS1, NebulaRuntimeSettings, NebulaShellExecutor,
    explicit_bash_integration_args, nebula_default_shell, nebula_find_bash,
    powershell_integration_args,
};
use crate::tty::{Options, Shell};

#[test]
fn powershell_cat_defaults_to_utf8() {
    assert!(NEBULA_PROMPT_PS1.contains("PSDefaultParameterValues['Get-Content:Encoding']"));
}

#[test]
fn powershell_startup_uses_the_rust_http_proxy_marker() {
    assert!(NEBULA_PROMPT_PS1.contains("$env:PEBREL_HTTP_PROXY"));
    assert!(NEBULA_PROMPT_PS1.contains("$PSVersionTable.PSEdition"));
    assert!(NEBULA_PROMPT_PS1.contains("[System.Net.WebRequest]::DefaultWebProxy"));
    assert!(NEBULA_PROMPT_PS1.contains("Invoke-WebRequest"));
    assert!(NEBULA_PROMPT_PS1.contains("${command}:Proxy"));
    assert!(!NEBULA_PROMPT_PS1.contains("ssh_proxy_mode"));
    assert!(!NEBULA_PROMPT_PS1.contains("ssh_proxy_url"));
}

/// gpui keymap 在传统 VT 路径把 Ctrl+Backspace 编成 \x17（Ctrl+W）；
/// 托管 PowerShell 必须把它绑到 BackwardKillWord，否则仍是单字符退格。
#[test]
fn powershell_ctrl_backspace_binds_backward_kill_word_in_the_managed_prompt() {
    assert!(
        NEBULA_PROMPT_PS1
            .contains("Set-PSReadLineKeyHandler -Key Ctrl+w -Function BackwardKillWord")
    );
}

#[test]
fn powershell_prompt_preserves_previous_hooks_and_both_status_channels() {
    assert!(NEBULA_PROMPT_PS1.contains("NebulaPreviousPrompt"));
    assert!(NEBULA_PROMPT_PS1.contains("NebulaPreviousPSConsoleHostReadLine"));
    assert!(NEBULA_PROMPT_PS1.contains("$originalDollarQuestion = $global:?"));
    assert!(NEBULA_PROMPT_PS1.contains("$global:LASTEXITCODE = $originalLastExitCode"));
    assert!(NEBULA_PROMPT_PS1.contains("Write-Error '' -ErrorAction Ignore"));
    assert!(
        !NEBULA_PROMPT_PS1.contains("return $output"),
        "an early return would skip common $? restoration"
    );
}

#[test]
fn disabling_powerline_restores_the_shell_prompt_and_keeps_command_boundaries() {
    let prelude = format!("{PS_PRELUDE}\n$expected = (prompt) -join ''");
    for shell in ["powershell", "pwsh"] {
        run_powershell_case(shell, &prelude, include_str!("native_prompt.ps1"));
    }
}

#[test]
fn powershell_prompt_detects_a_user_prompt_by_its_body() {
    assert!(NEBULA_PROMPT_PS1.contains("function global:Test-NebulaUserPrompt"));
    assert!(
        NEBULA_PROMPT_PS1
            .contains("$body.Contains('$executionContext.SessionState.Path.CurrentLocation')"),
        "内置提示符的判据只能是函数体"
    );
    assert!(NEBULA_PROMPT_PS1.contains("$global:NebulaUserOwnsPrompt"));
    assert!(
        NEBULA_PROMPT_PS1.contains("Set-Item -Path function:global:prompt"),
        "prompt 被会话中途替换后必须能重新包回来"
    );
}

#[test]
fn powershell_reports_absolute_cwd_while_displaying_home_as_tilde() {
    assert!(NEBULA_PROMPT_PS1.contains("$cwd = (Get-Location).Path"));
    assert!(NEBULA_PROMPT_PS1.contains("$loc = $cwd"));
    assert!(NEBULA_PROMPT_PS1.contains("$loc = '~' + $loc.Substring($hp.Length)"));
    assert!(NEBULA_PROMPT_PS1.contains("NEBULA|$cwd|$branch"));
    assert!(
        !NEBULA_PROMPT_PS1.contains("NEBULA|$loc|$branch"),
        "the display-only tilde path must not leak into cwd consumers"
    );
}

#[test]
fn disabling_powerline_keeps_the_complete_osc_lifecycle() {
    let toggle = NEBULA_PROMPT_PS1
        .find("Get-NebulaBoolSetting 'powerline'")
        .expect("powerline visual branch");
    let done = NEBULA_PROMPT_PS1.find("]133;D;").expect("OSC command done");
    let prompt = NEBULA_PROMPT_PS1.find("]133;A").expect("prompt boundary");
    let start = NEBULA_PROMPT_PS1[toggle..].find("]133;C").expect("OSC command start");

    assert!(done < toggle, "command completion must not depend on the visual branch");
    assert!(
        prompt < toggle + start,
        "the powerline-off prompt and ReadLine wrapper must both stay"
    );
}

#[test]
fn shell_integrations_share_the_portable_settings_override() {
    for script in [NEBULA_PROMPT_PS1, NEBULA_BASH_RC] {
        assert!(script.contains("PEBREL_CONFIG_DIR"));
        assert!(script.contains("NEBULA_CONFIG_DIR"));
        assert!(script.contains("pebrel_settings.txt"));
        assert!(script.find("PEBREL_CONFIG_DIR") < script.find("NEBULA_CONFIG_DIR"));
    }
}

#[test]
fn shell_integrations_clear_stale_mouse_reporting_after_abnormal_exit() {
    assert!(NEBULA_PROMPT_PS1.contains("$e[?1000l$e[?1002l$e[?1003l$e[?1006l"));
    assert!(NEBULA_BASH_RC.contains(r"\033[?1000l\033[?1002l\033[?1003l\033[?1006l"));
}

#[test]
fn powershell_reclaims_mouse_reporting_when_the_command_returns_to_the_editor() {
    let prelude = format!(
        "{PS_PRELUDE}\nfunction global:Clear-Host {{ }}\n\
         function global:prompt {{ [Console]::Write(\"$([char]27)[?1003h$([char]27)[?1006h\"); 'PROFILE> ' }}"
    );
    for executable in ["powershell", "pwsh"] {
        run_powershell_case(executable, &prelude, include_str!("mouse_return.ps1"));
    }
}

#[test]
fn explicit_powershell_keeps_existing_args_and_adds_only_integration() {
    let script = std::path::Path::new(r"C:\Temp Folder\nebula_prompt.ps1");
    let args = powershell_integration_args(vec!["-NoLogo".to_owned()], script);

    assert_eq!(args.first().map(String::as_str), Some("-NoLogo"));
    assert!(!args.iter().any(|arg| arg.eq_ignore_ascii_case("-NoProfile")));
    assert_eq!(args[args.len() - 2], "-Command");
    assert_eq!(args.last().map(String::as_str), Some(". 'C:\\Temp Folder\\nebula_prompt.ps1'"));
}

/// `-NoProfile` on the default-shell path silently skipped the user's
/// `$PROFILE`, so functions added there never loaded in a new tab.
/// The explicit-shell path had its own
/// guard already; this covers the path that actually regressed.
#[test]
fn default_powershell_loads_the_user_profile_and_ends_with_the_integration() {
    let shell =
        nebula_default_shell(NebulaRuntimeSettings { shell: NebulaShellExecutor::PowerShell });
    let args = shell.args();

    assert_eq!(shell.program(), "powershell");
    assert!(
        !args.iter().any(|arg| arg.eq_ignore_ascii_case("-NoProfile")),
        "the default shell must not skip the user's $PROFILE: {args:?}"
    );
    // The remaining shape only exists when the prompt script was written;
    // the no-`-NoProfile` contract above holds on both branches.
    let Some(command) = args.iter().position(|arg| arg == "-Command") else {
        return;
    };
    assert_eq!(args.first().map(String::as_str), Some("-NoLogo"));
    assert_eq!(command, args.len() - 2, "the dot-source must be the trailing argument");
    assert!(
        args.last().is_some_and(|arg| arg.starts_with(". '")),
        "the trailing argument must dot-source the prompt script: {args:?}"
    );
}

#[test]
fn legacy_wsl_setting_preserves_the_guest_default_shell() {
    let shell = nebula_default_shell(NebulaRuntimeSettings { shell: NebulaShellExecutor::Wsl });
    assert_eq!(shell.program(), "wsl.exe");
    assert!(shell.args().is_empty(), "WSL must choose the guest account's default shell");
}

#[test]
fn explicit_bash_quotes_the_generated_rcfile_without_touching_user_config() {
    let rc = std::path::Path::new(r"C:\Temp Folder\nebula_bashrc");
    assert_eq!(
        explicit_bash_integration_args(rc),
        vec!["--rcfile", r#""C:\Temp Folder\nebula_bashrc""#, "-i"]
    );
    assert!(NEBULA_BASH_RC.contains(r#"[ -f "$HOME/.bashrc" ]"#));
}

#[test]
fn bash_prompt_script_contains_composition_and_status_contracts() {
    for required in [
        "NEBULA_CMD_STATUS=$? NEBULA_PIPE_STATUS=(\"${PIPESTATUS[@]}\")",
        "declare -a __nebula_saved_prompt_commands",
        "__nebula_run_saved_prompt_command \"$cmd_status\"",
        "return \"$cmd_status\"",
        "__nebula_saved_ps0=\"${PS0-}\"",
        "-v fallback=\"$default\"",
        // 视觉归属：用户设过 PS1 就不再覆盖（rc 阶段和 precmd 阶段各一处判据）。
        "__nebula_ps1_before=\"${PS1-}\"",
        "if [[ -z ${__nebula_user_ps1-} ]]; then",
    ] {
        assert!(NEBULA_BASH_RC.contains(required), "missing Bash lifecycle contract: {required}");
    }
}

/// 真跑一遍嵌入的 PowerShell 脚本。提示符归属的判据在 PowerShell 语义里，
/// 字符串断言证明不了"用户提示符还看得见"，所以这里和 Bash 侧一样起进程。
fn run_powershell_integration_case(prelude: &str, checks: &str) {
    run_powershell_case("powershell", prelude, checks);
}

fn run_powershell_case(executable: &str, prelude: &str, checks: &str) {
    static PS_TEST_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());
    let _guard = PS_TEST_LOCK.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    let path =
        std::env::temp_dir().join(format!("nebula-ps-integration-{}.ps1", std::process::id()));
    // Windows PowerShell 5.1 把无 BOM 的 UTF-8 当本地代码页；脚本里有中文
    // 注释和 ❯，必须带 BOM（与 nebula_prompt_script_path 同理）。
    let mut script = vec![0xEF, 0xBB, 0xBF];
    script.extend_from_slice(format!("{prelude}\n{NEBULA_PROMPT_PS1}\n{checks}\n").as_bytes());
    std::fs::write(&path, &script).expect("write the PowerShell integration script");
    let output = Command::new(executable)
        .args(["-NoLogo", "-NoProfile", "-NonInteractive", "-ExecutionPolicy", "Bypass", "-File"])
        .arg(&path)
        .output();
    let _ = std::fs::remove_file(&path);
    // 沙箱里可能起不了 powershell.exe；结构断言仍然覆盖脚本内容。
    let Ok(output) = output else { return };
    assert!(
        output.status.success(),
        "PowerShell integration failed ({}):\nstdout: {}\nstderr: {}",
        output.status,
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
}

/// 每个用例都指向一个不存在的配置目录，这样 powerline 等设置一律取默认值，
/// 不受开发机上真实 nebula_settings.txt 的影响。
///
/// 另外补一个占位的 `Set-PSReadLineOption`：脚本里的 ReadLine wrapper 由
/// `Get-Command Set-PSReadLineOption` 门控，而非交互的 powershell.exe 看不到
/// 真正的 PSReadLine —— 不占位，整段 wrapper 就不会安装，用例会静默跳过。
const PS_PRELUDE: &str = r#"
$env:PEBREL_CONFIG_DIR = Join-Path ([System.IO.Path]::GetTempPath()) 'pebrel-ps-test-no-config'
$env:NEBULA_CONFIG_DIR = $env:PEBREL_CONFIG_DIR
function global:Set-PSReadLineOption { }
"#;

#[test]
fn strict_profile_can_render_a_prompt_and_read_the_next_command() {
    // The subprocess captures stdout. Clear-Host needs a Windows console buffer.
    let prelude = format!(
        "{PS_PRELUDE}function global:Clear-Host {{ }}\nSet-StrictMode -Version Latest\n\
         $ErrorActionPreference = 'Stop'\nfunction global:prompt {{ 'STRICT-PROFILE> ' }}\n"
    );
    let checks = r#"
if (-not $global:PebrelShellToken) { throw 'Missing shell token' }
if ((prompt) -notmatch 'STRICT-PROFILE> ') { throw 'Lost profile prompt' }
$global:NebulaPreviousPSConsoleHostReadLine = { 'Get-Location' }
if ((PSConsoleHostReadLine) -ne 'Get-Location') { throw 'Lost native input' }
try { $null = $NeverDeclaredByThisProbe; throw 'Lost strict mode' } catch {
if ($_.FullyQualifiedErrorId -ne 'VariableIsUndefined') { throw }
}
"#;
    for executable in ["powershell", "pwsh"] {
        run_powershell_case(executable, &prelude, checks);
    }
}

#[test]
fn powershell_bare_env_assignment_preserves_commands_and_expressions() {
    let checks = r#"
$ErrorActionPreference = 'Stop'
foreach ($line in @(
'$env:PEBREL_INPUT_TEST = Read-Host ''workbench password'' -MaskInput',
'$env:PEBREL_INPUT_TEST = Get-Content input.txt',
'$env:PEBREL_INPUT_TEST = Get-Date',
'$env:PEBREL_INPUT_TEST = Read-Host',
'$env:PEBREL_INPUT_TEST = pwd',
'$env:PEBREL_INPUT_TEST = echo plain text',
'$env:PEBREL_INPUT_TEST = 1 + 2',
'$env:PEBREL_INPUT_TEST = 1+2',
'$env:PEBREL_INPUT_TEST = name$other',
'$env:PEBREL_INPUT_TEST = name$(Get-Date)',
'$env:PEBREL_INPUT_TEST = ''quoted value''',
'$env:PEBREL_INPUT_TEST = 1,2',
'$env:PEBREL_INPUT_TEST = token # comment'
)) {
if ($null -ne (Convert-NebulaBareEnvAssignment $line)) { throw "Native expression was rewritten: $line" }
}
foreach ($value in @('sk-example-token', 'https://example.invalid/v1', 'abc+123==', 'user@example.invalid')) {
$line = '  $env:PEBREL_INPUT_TEST = ' + $value + '  '
$expected = '  $env:PEBREL_INPUT_TEST=''' + $value + ''''
if ((Convert-NebulaBareEnvAssignment $line) -cne $expected) { throw 'Bare token was not quoted correctly' }
}
"#;
    for executable in ["powershell", "pwsh"] {
        run_powershell_case(executable, PS_PRELUDE, checks);
    }
}

#[test]
fn powershell_ls_retains_nonfilesystem_provider_objects() {
    let checks = r#"
$ErrorActionPreference = 'Stop'
$env:PEBREL_LIST_FIXTURE = 'provider-value'
if ((Get-Alias ls).Definition -ne 'Nebula-List') { throw 'ls integration not active' }
$entry = ls Env: | Where-Object Name -eq 'PEBREL_LIST_FIXTURE'
if ($entry.Value -ne 'provider-value') { throw 'Environment object lost' }
Push-Location Alias:
try {
if ((ls ls) -isnot [System.Management.Automation.AliasInfo]) { throw 'Alias object lost' }
} finally { Pop-Location }
if ((ls $PSCommandPath) -notmatch 'rw-r--r--') { throw 'File listing lost its formatting' }
"#;
    for executable in ["powershell", "pwsh"] {
        run_powershell_case(executable, PS_PRELUDE, checks);
    }
}

#[test]
fn powershell_reports_cwd_before_the_next_command_on_the_same_line() {
    let prelude = format!(
        "{PS_PRELUDE}{}",
        r#"
$global:LocationChanges = 0
$ExecutionContext.SessionState.InvokeCommand.LocationChangedAction = {
$global:LocationChanges++
}
"#,
    );
    run_powershell_case(
        "pwsh",
        &prelude,
        r#"
$before = (Get-Location).Path
$target = Join-Path ([IO.Path]::GetTempPath()) "pebrel cwd 测试 $([guid]::NewGuid())"
$null = [IO.Directory]::CreateDirectory($target)
$capture = [IO.StringWriter]::new()
$out = [Console]::Out
try {
[Console]::SetOut($capture)
Set-Location -LiteralPath $target; [Console]::Write('command started')
$expected = "$([char]27)]2;NEBULA|$((Get-Location).ProviderPath)|$([char]7)command started"
if ($capture.ToString() -cne $expected) { throw 'cwd not reported before command start' }
if ($global:LocationChanges -ne 1) { throw 'previous location handler did not run once' }
} finally {
try {
    Set-Location -LiteralPath $before
    [IO.Directory]::Delete($target)
} finally { [Console]::SetOut($out) }
}
"#,
    );
}

#[test]
fn powershell_prompt_uses_only_theme_ansi_slots() {
    run_powershell_integration_case(PS_PRELUDE, include_str!("powerline_colors.ps1"));
}

#[test]
fn powershell_integration_preserves_the_users_prediction_source() {
    run_powershell_integration_case(
        &format!(
            "{PS_PRELUDE}\n\
             $global:TestPredictionSource = 'HistoryAndPlugin'\n\
             function global:Set-PSReadLineOption {{\n\
                 param($PredictionSource)\n\
                 if ($PSBoundParameters.ContainsKey('PredictionSource')) {{\n\
                     $global:TestPredictionSource = $PredictionSource\n\
                 }}\n\
             }}"
        ),
        "if ($global:TestPredictionSource -ne 'HistoryAndPlugin') { exit 90 }",
    );
}

#[test]
fn powershell_reports_stable_shell_identity_and_accepted_alias_command() {
    run_powershell_integration_case(
        PS_PRELUDE,
        r#"
function global:ssh { }
Set-Alias -Name scope_ssh -Value ssh -Scope Global
$global:NebulaPreviousPSConsoleHostReadLine = { 'scope_ssh user@box' }
$capture = New-Object System.IO.StringWriter
$originalOutput = [Console]::Out
try {
[Console]::SetOut($capture)
$first = prompt
$accepted = PSConsoleHostReadLine
$second = prompt
} finally { [Console]::SetOut($originalOutput) }
if ($accepted -ne 'scope_ssh user@box') { exit 80 }
$events = [regex]::Matches($capture.ToString(), 'SetUserVar=pebrel_shell=([^\x07]+)')
if ($events.Count -ne 2) { exit 81 }
if ($events[0].Groups[1].Value -ne $events[1].Groups[1].Value) { exit 82 }
$identity = [Text.Encoding]::UTF8.GetString([Convert]::FromBase64String($events[0].Groups[1].Value))
if ($identity -notlike "pwsh:$PID`:*") { exit 83 }
$command = [regex]::Match($capture.ToString(), 'SetUserVar=pebrel_command=([^\x07]+)')
$decoded = [Text.Encoding]::UTF8.GetString([Convert]::FromBase64String($command.Groups[1].Value))
$parts = $decoded -split "`n", 2
if ($parts[0] -ne $identity -or $parts[1] -notmatch '^ssh\s+user@box$') { exit 84 }
exit 0
"#,
    );
}

#[test]
fn powershell_connection_preserves_arguments_exit_code_and_parent_report() {
    run_powershell_integration_case(
        PS_PRELUDE,
        r#"
$capture = New-Object System.IO.StringWriter
$originalOutput = [Console]::Out
$argument = "space ' quote; pipe | dollar `$"
$child = Join-Path $env:TEMP "pebrel-connection-argv-$PID.ps1"
Set-Content -LiteralPath $child -Value '[Console]::Write($args[0]); exit 7' -Encoding UTF8
try {
[Console]::SetOut($capture)
$output = Invoke-PebrelConnection 'powershell.exe' @('-NoProfile', '-NonInteractive', '-File', $child, $argument)
$code = $LASTEXITCODE
} finally {
[Console]::SetOut($originalOutput)
Remove-Item -LiteralPath $child
}
if ($code -ne 7 -or [string]$output -ne $argument) { exit 85 }
$events = [regex]::Matches($capture.ToString(), 'SetUserVar=(pebrel_shell|pebrel_connection)=([^\x07]+)')
if ($events.Count -ne 3) { exit 86 }
if ($events[0].Groups[1].Value -ne 'pebrel_shell' -or $events[2].Groups[1].Value -ne 'pebrel_shell') { exit 87 }
if ($events[0].Groups[2].Value -ne $events[2].Groups[2].Value) { exit 88 }
$decoded = [Text.Encoding]::UTF8.GetString([Convert]::FromBase64String($events[1].Groups[2].Value))
$words = ($decoded -split "`n", 2)[1] -split [char]0
if ($words.Count -ne 6 -or $words[-1] -ne $argument) { exit 89 }
exit 0
"#,
    );
}

#[test]
fn powershell_python_environment_conda_hook_preserves_active_prefix() {
    // Conda.psm1 prompt management: rename the old prompt, emit its
    // modifier through Write-Host, then call the saved prompt.
    let hook = r#"
$env:CONDA_PROMPT_MODIFIER = '(issue278-conda) '
Rename-Item Function:\prompt CondaPromptBackup
function global:prompt {
if ($env:CONDA_PROMPT_MODIFIER) {
    $env:CONDA_PROMPT_MODIFIER | Write-Host -NoNewline
}
CondaPromptBackup
}
"#;
    for before_startup in [true, false] {
        let prelude = format!("{PS_PRELUDE}{}", if before_startup { hook } else { "" });
        let checks = format!(
            r#"
{}
$global:NebulaPreviousPSConsoleHostReadLine = {{ '' }}
$initial = (@(prompt 6>&1) | ForEach-Object {{ [string]$_ }}) -join ''
if (-not $initial.Contains('(issue278-conda) ')) {{ throw 'Conda prefix missing before ReadLine' }}
$null = PSConsoleHostReadLine
foreach ($powerline in @($true, $false)) {{
$global:ProbePowerline = $powerline
function global:Get-NebulaBoolSetting {{ param($key, $default); if ($key -eq 'powerline') {{ $global:ProbePowerline }} else {{ $default }} }}
$capture = New-Object IO.StringWriter
$stdout = [Console]::Out
try {{
    [Console]::SetOut($capture)
    $rendered = (@(prompt 6>&1) | ForEach-Object {{ [string]$_ }}) -join ''
}} finally {{ [Console]::SetOut($stdout) }}
$rendered = $capture.ToString() + $rendered
if (-not $rendered.Contains('(issue278-conda) ')) {{ throw 'Conda prefix missing after ReadLine' }}
if (-not $rendered.Contains("$([char]27)]133;A")) {{ throw 'Prompt boundary missing' }}
}}
$env:CONDA_PROMPT_MODIFIER = ''
$rendered = (@(prompt 6>&1) | ForEach-Object {{ [string]$_ }}) -join ''
if ($rendered.Contains('(issue278-conda) ')) {{ throw 'Inactive Conda prefix remains' }}
"#,
            if before_startup { "" } else { hook },
        );
        run_powershell_integration_case(&prelude, &checks);
    }
}

#[test]
fn powershell_python_environment_real_venv_activate_and_deactivate() {
    for user_prompt in [false, true] {
        let prelude = format!(
            "{PS_PRELUDE}$global:ExpectedOriginalUser = ${user_prompt}\n$global:ProbeBootstrap = {{\n{NEBULA_PROMPT_PS1}\n}}\n{}",
            if user_prompt { "function global:prompt { 'ORIGINAL-USER-PROMPT> ' }\n" } else { "" },
        );
        run_powershell_integration_case(
            &prelude,
            r#"
$activate = $env:PEBREL_QA_VENV_ACTIVATE
$temporaryVenv = $null
if (-not $activate) {
$temporaryVenv = Join-Path $env:TEMP "pebrel-venv-test-$PID"
& python -m venv $temporaryVenv
if ($LASTEXITCODE -ne 0) { throw 'Could not create real Python venv' }
$activate = Join-Path $temporaryVenv 'Scripts\Activate.ps1'
}
try {
if (-not (Test-Path -LiteralPath $activate)) { throw 'Real venv activation script is required' }
$expected = if ($global:ExpectedOriginalUser) { 'ORIGINAL-USER-PROMPT> ' } else { '❯' }
$env:VIRTUAL_ENV_DISABLE_PROMPT = ''
. $activate -Prompt issue278-venv
$global:NebulaPreviousPSConsoleHostReadLine = { '' }
$initial = (@(prompt 6>&1) | ForEach-Object { [string]$_ }) -join ''
if (-not $initial.Contains('(issue278-venv) ')) { throw 'venv prefix missing before ReadLine' }
$null = PSConsoleHostReadLine
$rendered = (@(prompt 6>&1) | ForEach-Object { [string]$_ }) -join ''
if (-not $rendered.Contains('(issue278-venv) ')) { throw 'venv prefix missing after ReadLine' }
if (-not $rendered.Contains($expected)) { throw 'Original prompt lost during venv activation' }
$activeCapture = New-Object System.IO.StringWriter
$activeOutput = [Console]::Out
try {
    [Console]::SetOut($activeCapture)
    & $env:COMSPEC /d /c 'exit 7'
    $activePrompt = prompt 6>&1
    $activeSucceeded = $?
    $activeCode = $LASTEXITCODE
} finally { [Console]::SetOut($activeOutput) }
$completePrompt = $activeCapture.ToString() + ((@($activePrompt) | ForEach-Object { [string]$_ }) -join '')
$done = [regex]::Matches($completePrompt, '\x1b\]133;D;([^\x07]+)\x07')
if ($done.Count -ne 1 -or $done[0].Groups[1].Value -ne '7') { throw 'Nested prompt published an incorrect completion' }
if ([regex]::Matches($completePrompt, '\x1b\]133;A\x07').Count -ne 1) { throw 'Nested prompt published extra prompt boundaries' }
if ([regex]::Matches($completePrompt, 'SetUserVar=pebrel_shell=').Count -ne 1) { throw 'Nested prompt published extra shell identities' }
if ([regex]::Matches($completePrompt, '\x1b\]2;NEBULA\|').Count -ne 1) { throw 'Nested prompt published extra titles' }
if ($global:NebulaLastCommandSucceeded -or $global:NebulaLastCommandExitCode -ne 7) { throw 'Nested prompt overwrote completion snapshot' }
# Ordinary functions can restore $? internally while the caller resets it.
# Compare the same documented function-call semantics, without changing prompt ABI.
function Probe-CallerFailureStatus { Write-Error '' -ErrorAction Ignore }
$referenceOutput = Probe-CallerFailureStatus 6>&1
$referenceSucceeded = $?
if ($activeSucceeded -ne $referenceSucceeded -or $activeCode -ne 7) { throw 'Prompt changed caller status semantics or native exit code' }
if ($global:NebulaPromptRenderDepth -ne 0) { throw 'Prompt rendering depth leaked' }
if (-not $rendered.Contains("$([char]27)]133;A")) { throw 'Prompt boundary missing' }
deactivate
$null = PSConsoleHostReadLine
$rendered = (@(prompt 6>&1) | ForEach-Object { [string]$_ }) -join ''
if ($rendered.Contains('(issue278-venv) ') -or $rendered.Contains('() ')) { throw 'Inactive venv prefix remains' }
if (-not $rendered.Contains($expected)) { throw 'Original prompt not restored after deactivate' }
& $global:ProbeBootstrap
$rendered = (@(prompt 6>&1) | ForEach-Object { [string]$_ }) -join ''
if ($rendered.Contains('(issue278-venv) ') -or $rendered.Contains('() ')) { throw 'Re-source revived an inactive venv' }
if (-not $rendered.Contains($expected)) { throw 'Re-source replaced restored prompt owner' }
$env:VIRTUAL_ENV_DISABLE_PROMPT = '1'
. $activate -Prompt issue278-disabled
$null = PSConsoleHostReadLine
$rendered = (@(prompt 6>&1) | ForEach-Object { [string]$_ }) -join ''
if ($rendered.Contains('(issue278-disabled) ')) { throw 'Disabled venv prompt changed' }
if (-not $rendered.Contains($expected)) { throw 'Disabled venv replaced original prompt' }
$capture = New-Object System.IO.StringWriter
$originalOutput = [Console]::Out
try {
    [Console]::SetOut($capture)
    & $env:COMSPEC /d /c 'exit 7'
    $rendered = prompt
    $code = $LASTEXITCODE
} finally { [Console]::SetOut($originalOutput) }
if ($code -ne 7 -or -not $capture.ToString().Contains("$([char]27)]133;D;7")) { throw 'Native failure status changed by prompt' }
} finally {
if ($temporaryVenv) { Remove-Item -LiteralPath $temporaryVenv -Recurse -Force -ErrorAction SilentlyContinue }
}
"#,
        );
    }
}

/// #80 的第二半：用户 `$PROFILE` 里的提示符（oh-my-posh/starship/手写）会
/// 正常加载，但过去被 Nebula 的 powerline 盖掉，看起来就像 profile 没生效。
#[test]
fn powershell_keeps_a_user_prompt_visible_and_only_adds_the_markers() {
    run_powershell_integration_case(
        &format!("{PS_PRELUDE}function global:prompt {{ 'USER-PROMPT> ' }}\n"),
        r#"
if (-not $global:NebulaUserOwnsPrompt) { exit 30 }
$rendered = prompt
if ($rendered -notlike '*USER-PROMPT> *') { exit 31 }
if ($rendered -notlike "*$([char]27)]133;A*") { exit 32 }
if ($rendered -notlike '*NEBULA|*') { exit 33 }
if ($rendered -like '*❯*') { exit 34 }
exit 0
"#,
    );
}

/// 没有用户提示符时，Nebula 自己的 powerline 依旧是开箱观感。
#[test]
fn powershell_renders_its_own_prompt_when_the_shell_has_no_user_prompt() {
    run_powershell_integration_case(
        PS_PRELUDE,
        r#"
if ($global:NebulaUserOwnsPrompt) { exit 40 }
$rendered = prompt
if ($rendered -notlike '*❯*') { exit 41 }
if ($rendered -notlike "*$([char]27)]133;A*") { exit 42 }
if ($rendered -notlike '*NEBULA|*') { exit 43 }
exit 0
"#,
    );
}

/// 会话中途再 source 一次 `$PROFILE` 会用用户的 prompt 覆盖 Nebula 的
/// wrapper，OSC 133 从此静默失效。ReadLine wrapper 负责把它包回去。
#[test]
fn powershell_rewraps_a_prompt_replaced_mid_session() {
    run_powershell_integration_case(
        PS_PRELUDE,
        r#"
if (-not (Get-Command PSConsoleHostReadLine -CommandType Function -ErrorAction SilentlyContinue)) { exit 49 }
function global:prompt { 'LATE-PROMPT> ' }
$global:NebulaPreviousPSConsoleHostReadLine = { 'echo test' }
$line = PSConsoleHostReadLine
if ($line -ne 'echo test') { exit 50 }
$installed = (Get-Command prompt -CommandType Function).ScriptBlock.ToString()
if (-not $installed.Contains('NebulaPreviousPrompt')) { exit 51 }
if (-not $global:NebulaUserOwnsPrompt) { exit 52 }
$rendered = prompt
if ($rendered -notlike '*LATE-PROMPT> *') { exit 53 }
if ($rendered -notlike "*$([char]27)]133;A*") { exit 54 }
exit 0
"#,
    );
}

fn run_bash_integration_case(prelude: &str, checks: &str) {
    static BASH_TEST_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());
    let _guard = BASH_TEST_LOCK.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    let Some(program) = nebula_find_bash() else {
        // Git Bash is optional; structural assertions still run everywhere.
        return;
    };
    let child = Command::new(program)
        .args(["--noprofile", "--norc", "-s"])
        .env("PEBREL_CONFIG_DIR", "/__pebrel_test_missing_config__")
        .env("NEBULA_CONFIG_DIR", "/__pebrel_test_missing_config__")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn();
    let Ok(mut child) = child else {
        // Some Windows CI/sandbox tokens can locate Git Bash but cannot
        // create its MSYS login session (ERROR_NO_SUCH_LOGON_SESSION).
        return;
    };
    let script = format!("{prelude}\n{NEBULA_BASH_RC}\n{checks}\n");
    child.stdin.take().unwrap().write_all(script.as_bytes()).unwrap();
    let output = child.wait_with_output().expect("wait for Git Bash");
    assert!(
        output.status.success(),
        "Git Bash integration failed ({}):\n{}",
        output.status,
        String::from_utf8_lossy(&output.stderr)
    );
}

#[test]
fn bash_cwd_reports_agree_on_drive_paths_and_leave_guest_paths_alone() {
    run_bash_integration_case(
        r#"
NEBULA_BASHRC_SOURCED=1
HOME=/__nebula_test_missing_home__
APPDATA=
"#,
        r#"
git() { printf 'fixture\n'; }
check_cwd() {
local observed
observed="$(PWD="$1" __nebula_precmd)"
[[ $observed == *$'\033]7;file://'"${HOSTNAME:-localhost}$2"$'\007'* ]] || exit 51
[[ $observed == *$'\033]2;NEBULA|'"$3|fixture"$'\007'* ]] || exit 52
}
check_cwd '/d/work tree' '/D:/work tree' 'D:\work tree'
check_cwd '/c' '/C:/' 'C:\'
check_cwd '/mnt/e/src' '/E:/src' 'E:\src'
check_cwd '/cygdrive/f/dir' '/F:/dir' 'F:\dir'
check_cwd '/home/test' '/home/test' '/home/test'
"#,
    );
}

#[test]
fn bash_prompt_composes_string_hook_and_preserves_status_pipeline_and_ps0() {
    run_bash_integration_case(
        r#"
PATH=/usr/bin:/mingw64/bin:$PATH
export LC_ALL=C.UTF-8
NEBULA_BASHRC_SOURCED=1
HOME=/__nebula_test_missing_home__
APPDATA=
PROMPT_COMMAND='user_prompt_hook'
PS0='user-ps0'
hook_count=0
observed_status=99
user_prompt_hook() { observed_status=$?; hook_count=$((hook_count + 1)); }
"#,
        r#"
[[ "$(__nebula_setting powerline 1)" == 1 ]] || exit 10
NEBULA_COMMAND_START_MS=0
false
__nebula_precmd >/dev/null
restored=$?
[[ $restored -eq 1 ]] || exit 11
[[ $observed_status -eq 1 ]] || exit 12
[[ $hook_count -eq 1 ]] || exit 13
[[ $PS1 == *'❯ '* ]] || exit 14
[[ $PS0 == *'user-ps0' ]] || exit 15
[[ ${NEBULA_COMMAND_DURATION_MS-} =~ ^[0-9]+$ ]] || exit 16
false | true
__nebula_precmd >/dev/null
[[ ${NEBULA_PIPE_STATUS[0]} -eq 1 && ${NEBULA_PIPE_STATUS[1]} -eq 0 ]] || exit 17
"#,
    );
}

/// 用户自己的提示符（starship / oh-my-posh 那类在 PROMPT_COMMAND 里每轮
/// 重写 PS1 的，以及 `~/.bashrc` 里直接写死 PS1 的）必须继续可见：Nebula
/// 只补 OSC 标记和标题，不再覆盖 PS1。
#[test]
fn bash_prompt_leaves_a_user_supplied_ps1_visible() {
    run_bash_integration_case(
        r#"
PATH=/usr/bin:/mingw64/bin:$PATH
NEBULA_BASHRC_SOURCED=1
HOME=/__nebula_test_missing_home__
APPDATA=
PROMPT_COMMAND='fake_starship_precmd'
fake_starship_precmd() { PS1='starship-ps1'; }
"#,
        r#"
observed="$(__nebula_precmd)"
[[ $observed == *$'\033]133;A\a'* ]] || exit 31
[[ $observed == *'NEBULA|'* ]] || exit 32
__nebula_precmd >/dev/null
[[ $PS1 == 'starship-ps1' ]] || exit 33
[[ $PS1 != *'❯'* ]] || exit 34
"#,
    );
}

/// `~/.bashrc` 在 source 阶段就写死 PS1 的情形：判据来自 rc 加载前后的快照，
/// 顺带钉住"用户 bashrc 仍然会被 source"这个前提。
#[test]
fn bash_prompt_detects_a_ps1_set_by_the_user_bashrc() {
    run_bash_integration_case(
        r#"
PATH=/usr/bin:/mingw64/bin:$PATH
APPDATA=
HOME="$(mktemp -d)"
printf 'PS1="user-rc-ps1"\n' > "$HOME/.bashrc"
"#,
        r#"
[[ $PS1 == 'user-rc-ps1' ]] || exit 41
__nebula_precmd >/dev/null
[[ $PS1 == 'user-rc-ps1' ]] || exit 42
rm -rf "$HOME"
"#,
    );
}

#[test]
fn bash_prompt_composes_array_hooks_once_and_gives_each_original_status() {
    run_bash_integration_case(
        r#"
PATH=/usr/bin:/mingw64/bin:$PATH
NEBULA_BASHRC_SOURCED=1
HOME=/__nebula_test_missing_home__
APPDATA=
declare -a PROMPT_COMMAND=('hook_one' 'hook_two')
hook_one_count=0
hook_two_count=0
hook_one_status=99
hook_two_status=99
hook_one() { hook_one_status=$?; hook_one_count=$((hook_one_count + 1)); }
hook_two() { hook_two_status=$?; hook_two_count=$((hook_two_count + 1)); }
"#,
        r#"
false
__nebula_precmd >/dev/null
restored=$?
[[ $restored -eq 1 ]] || exit 21
[[ $hook_one_count -eq 1 && $hook_two_count -eq 1 ]] || exit 22
[[ $hook_one_status -eq 1 && $hook_two_status -eq 1 ]] || exit 23
[[ ${PROMPT_COMMAND-} == __nebula_precmd ]] || exit 24
"#,
    );
}
