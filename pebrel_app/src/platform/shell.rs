//! Platform-owned shell defaults and legacy integration boundaries.
//!
//! Shell discovery stays in `crate::shell_detect`; this module only answers
//! questions whose result depends on the host OS. Keeping those branches here
//! prevents tab labels and saved shell ids from drifting away from the PTY
//! backend's actual default.

#[cfg(unix)]
use std::path::Path;

/// Locate the host's WSL launcher; unsupported hosts never synthesize a WSL launch.
pub(crate) fn wsl_executable() -> Option<String> {
    #[cfg(windows)]
    {
        let path =
            std::path::PathBuf::from(std::env::var_os("SystemRoot")?).join(r"System32\wsl.exe");
        path.is_file().then(|| path.to_string_lossy().into_owned())
    }
    #[cfg(not(windows))]
    {
        None
    }
}

/// Query running distributions without selecting or launching a guest.
pub(crate) fn running_wsl_distros(
    timeout: std::time::Duration,
    cancelled: &dyn Fn() -> bool,
) -> std::io::Result<Vec<String>> {
    let program = wsl_executable().ok_or(std::io::ErrorKind::Unsupported)?;
    let mut command = std::process::Command::new(program);
    // WSL 管理命令默认输出 UTF-16；覆盖继承的 WSL_UTF8，旧 inbox 版本也沿用默认编码。
    command.args(["--list", "--running", "--quiet"]).env("WSL_UTF8", "0");
    let output = super::process_output::read_cancellable(command, timeout, 64 * 1024, cancelled)?;
    wsl_running_names(&output)
}

fn wsl_running_names(bytes: &[u8]) -> std::io::Result<Vec<String>> {
    let invalid =
        || std::io::Error::new(std::io::ErrorKind::InvalidData, "Invalid WSL distribution list");
    if bytes.len() % 2 != 0 {
        return Err(invalid());
    }
    let units: Vec<_> = bytes.chunks_exact(2).map(|b| u16::from_le_bytes([b[0], b[1]])).collect();
    let text = String::from_utf16(&units).map_err(|_| invalid())?;
    let mut names = Vec::new();
    for name in text.trim_start_matches('\u{feff}').lines().filter(|line| !line.is_empty()) {
        if names.len() >= 256 || name.len() > 256 || name.chars().any(char::is_control) {
            return Err(invalid());
        }
        names.push(name.to_owned());
    }
    Ok(names)
}

/// Stable id for the shell the PTY backend starts when no override is set.
pub fn default_shell_id() -> String {
    #[cfg(windows)]
    {
        "powershell".to_owned()
    }
    #[cfg(unix)]
    {
        let shell = pebrel_terminal::tty::default_shell_program().unwrap_or_default();
        Path::new(&shell)
            .file_name()
            .and_then(|name| name.to_str())
            .filter(|name| !name.is_empty())
            .unwrap_or(default_unix_shell_id())
            .to_owned()
    }
}

/// The shell id a picker or label should treat as current: the configured
/// value when it names anything, otherwise the host's own default. An empty or
/// whitespace-only value is "unset", not a shell named `""`.
///
/// Every GPUI surface that shows a "default shell" must go through this —
/// falling back to a hard-coded `powershell` made a Mac with no saved `shell=`
/// display and recommend PowerShell instead of its login shell.
pub fn effective_shell_id(configured: Option<&str>) -> String {
    configured
        .map(str::trim)
        .filter(|id| !id.is_empty())
        .map(str::to_owned)
        .unwrap_or_else(default_shell_id)
}

pub fn interactive_args(id: &str) -> Vec<String> {
    if cfg!(target_os = "macos") && matches!(id, "zsh" | "bash" | "fish") {
        vec!["-l".to_owned()]
    } else {
        Vec::new()
    }
}

/// Preserve the actual Windows PTY default in a pane's durable launch snapshot.
/// Unix keeps an unspecified shell unspecified so the login-shell policy applies.
pub(crate) fn snapshot_shell(
    configured: Option<pebrel_terminal::tty::Shell>,
) -> Option<pebrel_terminal::tty::Shell> {
    #[cfg(windows)]
    {
        configured.or_else(|| Some(pebrel_terminal::tty::resolved_default_shell()))
    }
    #[cfg(not(windows))]
    configured
}

/// Freeze the Unix login shell when hibernating an otherwise unspecified launch.
/// Windows snapshots capture an explicit shell at startup.
pub(crate) fn hibernation_default_shell() -> Option<(String, pebrel_terminal::tty::Shell)> {
    #[cfg(unix)]
    {
        let program = pebrel_terminal::tty::default_shell_program().ok()?;
        let name = program.rsplit('/').next()?.to_owned();
        let shell = pebrel_terminal::tty::Shell::new(program, interactive_args(&name));
        Some((name, shell))
    }
    #[cfg(windows)]
    {
        None
    }
}

/// The Windows bootstrap reports PowerShell jobs that have no child process.
pub(crate) const POWERSHELL_SLEEP_READINESS: bool = cfg!(windows);

pub(crate) fn requires_sleep_readiness_report(program: &str) -> bool {
    POWERSHELL_SLEEP_READINESS
        && matches!(
            crate::process_tree::display_name(program).to_ascii_lowercase().as_str(),
            "powershell" | "pwsh"
        )
}

#[cfg(windows)]
pub(super) fn prepare_startup_directory(options: &mut pebrel_terminal::tty::Options) {
    use std::path::{Component, Prefix};

    let Some(Component::Prefix(prefix)) =
        options.working_directory.as_ref().and_then(|path| path.components().next())
    else {
        return;
    };
    let server = match prefix.kind() {
        Prefix::UNC(server, _) | Prefix::VerbatimUNC(server, _) => server,
        _ => return,
    };
    if !server.to_str().is_some_and(|server| {
        server.eq_ignore_ascii_case("wsl.localhost") || server.eq_ignore_ascii_case("wsl$")
    }) {
        return;
    }
    let shell = options.shell.clone().unwrap_or_else(pebrel_terminal::tty::resolved_default_shell);
    let name = shell.program().rsplit(['/', '\\']).next().unwrap_or_default();
    if matches!(
        name.to_ascii_lowercase().as_str(),
        "powershell" | "powershell.exe" | "pwsh" | "pwsh.exe"
    ) {
        // CMD launchers cannot inherit a WSL UNC cwd and otherwise fall back to Windows.
        if let Some(home) = super::dirs::home_dir() {
            options.working_directory = Some(home);
        }
    }
}

#[cfg(target_os = "macos")]
const fn default_unix_shell_id() -> &'static str {
    "zsh"
}

#[cfg(all(unix, not(target_os = "macos")))]
const fn default_unix_shell_id() -> &'static str {
    "sh"
}

/// The historic `bash` id means Git Bash on Windows and system Bash on Unix.
pub const fn bash_is_git_bash() -> bool {
    cfg!(windows)
}

pub const fn bash_display_name() -> &'static str {
    if bash_is_git_bash() { "Git Bash" } else { "Bash" }
}

/// Whether an id must fall through to the Windows PTY bootstrap.
///
/// Unix shells are launched directly. Treating `bash` as integrated there
/// makes an explicit `shell=bash` silently fall back to the user's login shell.
pub fn uses_legacy_pty_bootstrap(id: &str) -> bool {
    #[cfg(windows)]
    {
        matches!(
            id.trim().to_ascii_lowercase().as_str(),
            "powershell" | "ps" | "bash" | "git-bash" | "gitbash"
        )
    }
    #[cfg(unix)]
    {
        let _ = id;
        false
    }
}

/// Resolve the same default distro that wsl.exe launches, without starting a
/// subprocess on the pane-spawn path.
pub(crate) fn default_wsl_distro() -> Option<String> {
    #[cfg(windows)]
    {
        use winreg::{RegKey, enums::HKEY_CURRENT_USER};
        let lxss = RegKey::predef(HKEY_CURRENT_USER)
            .open_subkey(r"Software\Microsoft\Windows\CurrentVersion\Lxss")
            .ok()?;
        let guid: String = lxss.get_value("DefaultDistribution").ok()?;
        let distro: String = lxss.open_subkey(guid).ok()?.get_value("DistributionName").ok()?;
        (!distro.is_empty()).then_some(distro)
    }
    #[cfg(not(windows))]
    {
        None
    }
}

/// Whether Lxss registry `Flags` identify a WSL 1 distribution with Windows drive
/// mounting enabled (`ENABLE_DRIVE_MOUNTING` set, `VM_MODE` unset).
#[cfg(any(windows, test))]
fn wsl_flags_indicate_wsl1(flags: u32) -> bool {
    const LXSS_DISTRO_FLAGS_ENABLE_DRIVE_MOUNTING: u32 = 0x4;
    const LXSS_DISTRO_FLAGS_VM_MODE: u32 = 0x8;
    (flags & LXSS_DISTRO_FLAGS_VM_MODE) == 0
        && (flags & LXSS_DISTRO_FLAGS_ENABLE_DRIVE_MOUNTING) != 0
}

/// Whether `distro` (distribution name or Lxss GUID) is a registered WSL 1 distribution
/// with Windows drive mounting enabled, read from the registry without spawning a subprocess.
pub(crate) fn is_wsl1_distro(distro: &str) -> bool {
    #[cfg(windows)]
    {
        use winreg::{RegKey, enums::HKEY_CURRENT_USER};
        let target = distro.trim();
        if target.is_empty() {
            return false;
        }
        let Ok(lxss) = RegKey::predef(HKEY_CURRENT_USER)
            .open_subkey(r"Software\Microsoft\Windows\CurrentVersion\Lxss")
        else {
            return false;
        };
        let target_bare = target.trim_matches(|ch| matches!(ch, '{' | '}'));
        for guid in lxss.enum_keys().take(256).flatten() {
            let Ok(sub) = lxss.open_subkey(&guid) else { continue };
            let guid_bare = guid.trim_matches(|ch| matches!(ch, '{' | '}'));
            let matches_guid =
                !target_bare.is_empty() && guid_bare.eq_ignore_ascii_case(target_bare);
            let matches_name = sub
                .get_value::<String, _>("DistributionName")
                .is_ok_and(|name| name.eq_ignore_ascii_case(target));
            if matches_name || matches_guid {
                return sub.get_value::<u32, _>("Flags").is_ok_and(wsl_flags_indicate_wsl1);
            }
        }
        false
    }
    #[cfg(not(windows))]
    {
        let _ = distro;
        false
    }
}

/// Completion includes every registered distro; picker-specific filtering belongs to its caller.
pub(crate) fn registered_wsl_distros(cancelled: &dyn Fn() -> bool) -> Vec<String> {
    let mut names = Vec::new();
    #[cfg(windows)]
    {
        use winreg::{RegKey, enums::HKEY_CURRENT_USER};
        let Ok(lxss) = RegKey::predef(HKEY_CURRENT_USER)
            .open_subkey(r"Software\Microsoft\Windows\CurrentVersion\Lxss")
        else {
            return names;
        };
        for guid in lxss.enum_keys().take(256).flatten() {
            if cancelled() {
                return Vec::new();
            }
            let Ok(sub) = lxss.open_subkey(guid) else { continue };
            let Ok(name) = sub.get_value::<String, _>("DistributionName") else { continue };
            if !name.is_empty() && !name.starts_with('-') && !name.chars().any(char::is_control) {
                names.push(name);
            }
        }
    }
    names.sort();
    names.dedup();
    if cancelled() { Vec::new() } else { names }
}

/// Produce UTF-8 evidence with the native QA shell on each host.
#[cfg(test)]
pub(crate) fn completion_qa_redirect(suffix: &str) -> String {
    // PowerShell 5 的默认重定向为 UTF-16；验收产物使用显式 UTF-8。
    if cfg!(windows) {
        suffix.replace(" > ", " | Out-File -Encoding utf8 ")
    } else {
        suffix.to_owned()
    }
}

/// Keep the isolated Include fixture acceptable to native OpenSSH permission checks.
#[cfg(test)]
pub(crate) fn completion_qa_ssh_config_permissions(path: &std::path::Path) {
    #[cfg(windows)]
    {
        // 临时目录可继承 OWNER RIGHTS；OpenSSH 拒绝它，夹具应只授权当前所有者。
        let script = r#"$ErrorActionPreference='Stop'; $owner=[System.Security.Principal.WindowsIdentity]::GetCurrent().User; $acl=[System.Security.AccessControl.FileSecurity]::new(); $acl.SetOwner($owner); $acl.SetAccessRuleProtection($true,$false); $acl.AddAccessRule([System.Security.AccessControl.FileSystemAccessRule]::new($owner,[System.Security.AccessControl.FileSystemRights]::FullControl,[System.Security.AccessControl.AccessControlType]::Allow)); $bytes=[System.IO.File]::ReadAllBytes($env:PEBREL_QA_SSH_CONFIG); [System.IO.File]::Delete($env:PEBREL_QA_SSH_CONFIG); $file=[System.IO.FileStream]::new($env:PEBREL_QA_SSH_CONFIG,[System.IO.FileMode]::CreateNew,[System.Security.AccessControl.FileSystemRights]::FullControl,[System.IO.FileShare]::Read,4096,[System.IO.FileOptions]::None,$acl); try { $file.Write($bytes,0,$bytes.Length) } finally { $file.Dispose() }"#;
        let mut command = std::process::Command::new("powershell.exe");
        command.args(["-NoProfile", "-Command", script]).env("PEBREL_QA_SSH_CONFIG", path);
        assert!(super::process::hidden_command(&mut command).status().unwrap().success());
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o600)).unwrap();
    }
}

/// Windows invokes the native npm launcher instead of depending on PowerShell script policy.
#[cfg(test)]
pub(crate) fn completion_qa_package_manager() -> &'static str {
    if cfg!(windows) { "npm.cmd" } else { "npm" }
}

/// Isolated native-shell fixture for completion acceptance on every desktop host.
#[cfg(test)]
pub(crate) fn completion_qa_shell(_output: &std::path::Path) -> pebrel_terminal::tty::Shell {
    #[cfg(windows)]
    {
        let integrated = pebrel_terminal::tty::powershell_with_nebula_integration(
            std::env::var("PEBREL_COMPLETION_QA_PWSH").unwrap_or_else(|_| "powershell.exe".into()),
            vec!["-NoLogo".into(), "-NoProfile".into()],
        );
        let mut args = integrated.args().to_vec();
        args.last_mut().unwrap().push_str("; Set-PSReadLineOption -HistorySaveStyle SaveNothing; if ((Get-Command Set-PSReadLineOption).Parameters.ContainsKey('PredictionSource')) { Set-PSReadLineOption -PredictionSource None }");
        let diagnostic = _output.join("editor-shell.json").to_string_lossy().replace('\'', "''");
        args.last_mut().unwrap().push_str(&format!("; @{{ready=$global:PebrelCompletionInputReady; version=(Get-Module PSReadLine).Version.ToString(); chordParameter=(Get-Command Get-PSReadLineKeyHandler).Parameters.ContainsKey('Chord'); binding=@(Get-PSReadLineKeyHandler | Where-Object {{ $_.Key -like '*F12*' }} | Select-Object Key,Function)}} | ConvertTo-Json -Depth 3 | Set-Content -LiteralPath '{diagnostic}'"));
        if std::env::var("PEBREL_COMPLETION_QA_PREDICTION").as_deref() == Ok("1") {
            args.last_mut().unwrap().push_str("; Set-PSReadLineOption -PredictionSource History -PredictionViewStyle InlineView; (Get-PSReadLineOption).PredictionSource.ToString() | Set-Content -LiteralPath (Join-Path $env:PEBREL_COMPLETION_QA_DIR 'prediction-source.txt')");
        }
        // 原生验收中编码命令的启动曾静默停住；文件入口保留同一初始化内容，
        // 避免把启动器故障误判为补全失败。BOM 让 PowerShell 5.1 也按 UTF-8 读取。
        let startup = args.pop().unwrap();
        let startup_path = _output.join("editor-startup.ps1");
        std::fs::write(&startup_path, format!("\u{feff}{startup}\n")).unwrap();
        *args.last_mut().unwrap() = "-File".into();
        // PTY 接收的参数已经是 Windows 命令行文本，路径中的空格需要保留引号。
        args.push(format!("\"{}\"", startup_path.display()));
        pebrel_terminal::tty::Shell::new(integrated.program().to_owned(), args)
    }
    #[cfg(unix)]
    {
        let rcfile = _output.join("bashrc");
        std::fs::write(
            &rcfile,
            "PS1='\\[\\e]133;A\\a\\]QA> \\[\\e]133;B\\a\\]'\nunset HISTFILE PROMPT_COMMAND\n",
        )
        .unwrap();
        pebrel_terminal::tty::Shell::new(
            "bash".into(),
            vec![
                "--noprofile".into(),
                "--rcfile".into(),
                rcfile.to_string_lossy().into_owned(),
                "-i".into(),
            ],
        )
    }
}

/// Windows bootstrap for the clipboard acceptance fixture; UI checks remain in the view.
#[cfg(test)]
pub(crate) fn native_clipboard_qa_shell(
    program: String,
    output: &std::path::Path,
) -> pebrel_terminal::tty::Shell {
    #[cfg(windows)]
    {
        let shell = pebrel_terminal::tty::powershell_with_nebula_integration(
            program,
            vec!["-NoLogo".into(), "-NoProfile".into()],
        );
        let mut args = shell.args().to_vec();
        let result_file = output.join("execution.txt").to_string_lossy().replace('\'', "''");
        args.last_mut().unwrap().push_str(&format!(r#";
Set-PSReadLineOption -HistorySaveStyle SaveNothing
if ((Get-Command Set-PSReadLineOption).Parameters.ContainsKey('PredictionSource')) {{ Set-PSReadLineOption -PredictionSource None }}
function global:PasteFixture {{ param($value); [IO.File]::AppendAllText('{result_file}', "$value`n") }}
@{{ powershell=$PSVersionTable.PSVersion.ToString(); psreadline=(Get-Module PSReadLine).Version.ToString(); editor=$global:PebrelCompletionInputReady; clipboard=(Get-PebrelClipboardCapability) }} | ConvertTo-Json | Set-Content -LiteralPath (Join-Path $env:PEBREL_NATIVE_CLIPBOARD_QA_DIR 'shell.json')
"#));
        // PTY arguments are Windows command-line text. A BOM-marked file keeps
        // quoting and Unicode intact for both Windows PowerShell and PowerShell 7.
        let startup = args.pop().unwrap();
        let startup_path = output.join("clipboard-startup.ps1");
        std::fs::write(&startup_path, format!("\u{feff}{startup}\n")).unwrap();
        *args.last_mut().unwrap() = "-File".into();
        args.push(format!("\"{}\"", startup_path.display()));
        pebrel_terminal::tty::Shell::new(shell.program().into(), args)
    }
    #[cfg(not(windows))]
    {
        let _ = (program, output);
        panic!("native clipboard acceptance requires Windows");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wsl_flags_distinguish_wsl1_drive_mounts_from_wsl2() {
        assert!(wsl_flags_indicate_wsl1(0x7));
        assert!(wsl_flags_indicate_wsl1(0x4));
        assert!(!wsl_flags_indicate_wsl1(0x3));
        assert!(!wsl_flags_indicate_wsl1(0xF));
        assert!(!wsl_flags_indicate_wsl1(0x8));
    }

    #[test]
    fn running_wsl_list_preserves_unicode_and_rejects_malformed_output() {
        let encode =
            |text: &str| text.encode_utf16().flat_map(u16::to_le_bytes).collect::<Vec<_>>();
        assert_eq!(
            wsl_running_names(&encode("\u{feff}Debian\r\n中文 测试\r\n")).unwrap(),
            ["Debian", "中文 测试"]
        );
        assert!(wsl_running_names(&[]).unwrap().is_empty());
        assert!(wsl_running_names(&[1]).is_err());
        assert!(wsl_running_names(&[0, 0xd8]).is_err());
        assert!(wsl_running_names(&encode("Debian\0\r\n")).is_err());
    }

    #[cfg(windows)]
    #[test]
    fn powershell_wsl_unc_startup_uses_home_without_changing_the_launch() {
        use pebrel_terminal::tty::{Options, Shell};

        let home = super::super::dirs::home_dir().unwrap();
        for program in ["powershell.exe", "C:/Program Files/PowerShell/7/pwsh.exe"] {
            for cwd in [
                r"\\wsl.localhost\Ubuntu\home\user",
                r"\\wsl$\Ubuntu\home\user",
                r"\\?\UNC\WSL.LOCALHOST\Ubuntu\home\user",
            ] {
                let shell = Shell::new(program.into(), vec!["-NoLogo".into()]);
                let mut options = Options {
                    shell: Some(shell.clone()),
                    working_directory: Some(cwd.into()),
                    ..Default::default()
                };
                prepare_startup_directory(&mut options);
                assert_eq!(options.working_directory, Some(home.clone()));
                assert_eq!(options.shell, Some(shell));
            }
        }
    }

    #[cfg(windows)]
    #[test]
    fn ordinary_network_directories_and_wsl_launches_keep_their_startup_cwd() {
        use pebrel_terminal::tty::{Options, Shell};

        for (program, cwd) in [
            ("pwsh.exe", r"C:\work"),
            ("powershell.exe", r"\\server\share\work"),
            ("wsl.exe", r"\\wsl.localhost\Ubuntu\home\user"),
            ("bash.exe", r"\\wsl$\Ubuntu\home\user"),
        ] {
            let mut options = Options {
                shell: Some(Shell::new(program.into(), vec![])),
                working_directory: Some(cwd.into()),
                ..Default::default()
            };
            let original = options.clone();
            prepare_startup_directory(&mut options);
            assert_eq!(options, original);
        }
    }

    #[cfg(windows)]
    #[test]
    fn powershell_cmd_launchers_inherit_the_prepared_windows_directory() {
        use pebrel_terminal::tty::{Options, Shell};

        let root = tempfile::tempdir().unwrap();
        let shim = root.path().join("cwd-probe.cmd");
        let result = root.path().join("cwd-result.txt");
        std::fs::write(&shim, b"@echo off\r\ncd\r\n").unwrap();
        let home = super::super::dirs::home_dir().unwrap();
        let system = std::env::var_os("SystemRoot").unwrap();
        let powershell =
            std::path::Path::new(&system).join("System32/WindowsPowerShell/v1.0/powershell.exe");
        for program in [powershell.to_string_lossy().into_owned(), "pwsh.exe".into()] {
            std::fs::write(&result, b"").unwrap();
            let mut options = Options {
                shell: Some(Shell::new(program.clone(), vec![])),
                working_directory: Some(r"\\wsl.localhost\Ubuntu\home\user".into()),
                ..Default::default()
            };
            super::super::environment::prepare_local_pty(&mut options);
            assert_eq!(options.working_directory.as_ref(), Some(&home));
            let output = std::process::Command::new(&program)
                .args([
                    "-NoProfile",
                    "-NonInteractive",
                    "-Command",
                    "$paths = @($PWD.ProviderPath; & $env:ComSpec /d /c cd; & $env:PEBREL_CWD_SHIM); [IO.File]::WriteAllLines($env:PEBREL_CWD_RESULT, [string[]]$paths, [Text.Encoding]::UTF8)",
                ])
                .current_dir(options.working_directory.unwrap())
                .env("PEBREL_CWD_SHIM", &shim)
                .env("PEBREL_CWD_RESULT", &result)
                .env_remove("PSModulePath")
                .output()
                .unwrap();
            assert!(output.status.success(), "{program}: {:?}", output);
            assert!(output.stderr.is_empty(), "{program}: {:?}", output);
            let paths = std::fs::read_to_string(&result).unwrap();
            assert_eq!(
                paths.trim_start_matches('\u{feff}').lines().collect::<Vec<_>>(),
                vec![home.to_str().unwrap(); 3],
                "{program}: {paths}"
            );
        }
    }

    #[cfg(windows)]
    #[test]
    #[ignore = "requires a registered, runnable WSL distribution"]
    fn common_completion_reads_and_executes_the_real_wsl_path() {
        use crate::completion::{Cancellation, Session};
        use crate::display::{CompletionStyle, SuggestEnv};
        let distro = crate::platform::shell::registered_wsl_distros(&|| false)
            .into_iter()
            .find(|name| !name.starts_with("docker-desktop"))
            .expect("registered WSL distro");
        let env = SuggestEnv::Wsl { distro: distro.clone() };
        let entries = crate::remote_dirs::fetch_wsl(&distro, "/etc").expect("guest directory");
        assert!(entries.iter().any(|entry| entry.name == "os-release"));
        crate::remote_dirs::finish_fetch(&env, "/etc", Some(entries));
        for style in [CompletionStyle::Inline, CompletionStyle::Popup, CompletionStyle::Hybrid] {
            let result = Session::default()
                .request("/".into(), env.clone(), "cat /etc/os-re".into(), style, None)
                .calculate(&Cancellation::default());
            let edit = if style == CompletionStyle::Popup {
                &result.completion_items[0]
            } else {
                result.suggestion_edit.as_ref().unwrap()
            };
            assert_eq!(edit.insert, "lease");
        }
        let mut command =
            std::process::Command::new(crate::platform::shell::wsl_executable().unwrap());
        crate::platform::process::hidden_command(&mut command);
        let output = command
            .args(["-d", &distro, "--exec", "/bin/cat", "/etc/os-release"])
            .output()
            .unwrap();
        assert!(output.status.success());
        assert!(String::from_utf8(output.stdout).unwrap().contains("NAME="));
    }

    #[cfg(all(not(windows), feature = "gpui-shell"))]
    #[test]
    fn unix_rejects_wsl_instead_of_selecting_another_shell() {
        assert!(wsl_executable().is_none());
        for id in ["wsl", "wsl:Ubuntu"] {
            assert!(crate::gpui_shell::workspace::shell_launch::resolve_shell_id(id).is_err());
        }
    }

    #[test]
    fn default_shell_id_is_never_empty() {
        assert!(!default_shell_id().is_empty());
    }

    /// 未保存 `shell=` 时必须落到宿主默认，而不是某个硬编码 id。回归锁：
    /// 设置页「默认 Shell」和新终端选择弹窗此前都硬编码回落到 `powershell`，
    /// 于是没存过 `shell=` 的 Mac 上显示并推荐的是 PowerShell 而不是登录 shell。
    #[test]
    fn effective_shell_id_falls_back_to_the_host_default() {
        let host = default_shell_id();
        for configured in [None, Some(""), Some("   ")] {
            assert_eq!(
                effective_shell_id(configured),
                host,
                "未设置的值必须解析成宿主默认，不能是硬编码 id"
            );
        }
        assert_eq!(effective_shell_id(Some(" bash ")), "bash");
        assert_eq!(effective_shell_id(Some("pwsh")), "pwsh");
    }

    #[test]
    fn bash_bootstrap_matches_the_host_contract() {
        assert_eq!(uses_legacy_pty_bootstrap("bash"), cfg!(windows));
    }

    #[test]
    fn mac_shell_picker_preserves_login_startup() {
        for shell in ["zsh", "bash", "fish"] {
            assert_eq!(interactive_args(shell) == ["-l"], cfg!(target_os = "macos"));
        }
        assert!(interactive_args("nu").is_empty());
    }
}
