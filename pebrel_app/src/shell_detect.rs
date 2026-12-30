//! Installed-shell detection for the new-tab dropdown's profile menu.
//!
//! Third-party provenance for this module and its icon assets is recorded
//! in THIRD-PARTY-NOTICES at the repository root. The menu lists what's
//! actually installed, in a stable, familiar order:
//! PowerShell 7 → Windows PowerShell → CMD → Git Bash → Zsh → Nushell → WSL distros.
//!
//! Detection touches the filesystem and the registry, so [`detect_shells`]
//! keeps one process-wide snapshot: repeated callers (startup, session
//! restore, every new pane) reuse it. Shell pickers call
//! [`refresh_detection`] when they open, which is also when a shell installed
//! while Pebrel is running becomes visible.
//!
//! Every entry also carries a stable `id` for the "default shell" setting
//! (`shell=<id>` in nebula_settings.txt): ids re-resolve to fresh paths on
//! each boot, so an updated Git or a moved WSL distro never strands the
//! setting. `powershell` and `bash` keep their historic meaning (the PTY layer
//! attaches its prompt/OSC bootstrap to those two), which is why detection
//! reuses their ids instead of minting path-based ones.

use std::path::PathBuf;

mod wsl_cd;
pub(crate) use wsl_cd::wsl1_host_cd_path;

/// One launchable shell for the dropdown / default-shell setting.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DetectedShell {
    /// Menu label, e.g. "PowerShell 7", "WSL · Ubuntu".
    pub name: String,
    /// Stable settings id, e.g. "pwsh", "cmd", "wsl:Ubuntu".
    pub id: String,
    /// Program to spawn (absolute where detection knows it).
    pub program: String,
    /// Arguments passed to the program.
    pub args: Vec<String>,
}

/// 检测到的 shell 如何提供 tab 图标、转圈和命令完成状态所依赖的语义生命周期。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ShellIntegration {
    PowerShell,
    Bash,
    /// Nushell 原生发 OSC 133；不能替换 config，否则会连带覆盖内置/外部
    /// completer、menus 与 keybindings。
    NativeOsc133,
    /// WSL 必须让 `wsl.exe` 按来宾 `/etc/passwd` 启动默认 shell。不能为了
    /// 注入 Bash rcfile 使用 `--exec bash`，否则会覆盖用户的 zsh/fish。
    WslDefault,
    Unsupported,
}

impl DetectedShell {
    pub fn shell(&self) -> pebrel_terminal::tty::Shell {
        #[cfg(windows)]
        match self.integration() {
            ShellIntegration::PowerShell => {
                return pebrel_terminal::tty::powershell_with_nebula_integration(
                    self.program.clone(),
                    self.args.clone(),
                );
            },
            ShellIntegration::Bash => {
                return pebrel_terminal::tty::bash_with_nebula_integration(
                    self.program.clone(),
                    self.args.clone(),
                );
            },
            ShellIntegration::WslDefault
            | ShellIntegration::NativeOsc133
            | ShellIntegration::Unsupported => {},
        }

        pebrel_terminal::tty::Shell::new(self.program.clone(), self.args.clone())
    }

    fn integration(&self) -> ShellIntegration {
        let id = self.id.trim().to_ascii_lowercase();
        if id == "wsl" || id.starts_with("wsl:") {
            return ShellIntegration::WslDefault;
        }
        match id.as_str() {
            "powershell" | "pwsh" => ShellIntegration::PowerShell,
            "bash" | "git-bash" | "gitbash" => ShellIntegration::Bash,
            "nu" => ShellIntegration::NativeOsc133,
            // CMD 没有可靠的原生 pre-exec hook。
            _ => ShellIntegration::Unsupported,
        }
    }

    /// A Nerd Font glyph for the menu/tab row, keyed off the stable id. All
    /// code points live in the Maple Mono NF bundle (same set the prompt and
    /// chrome already draw), so none render as tofu.
    pub fn icon(&self) -> &'static str {
        icon_for_id(&self.id)
    }
}

/// Nerd Font glyph for a shell id — shared by detected shells and the settings
/// row so a saved `shell=<id>` always draws the same mark. WSL distro ids carry
/// a `wsl:` prefix; everything else matches whole.
///
/// Shells without brand artwork (zsh, sh, dash, csh, ksh, tcsh…) all share the
/// one `cod-terminal` codepoint. Different Nerd Font glyphs carry very
/// different ink for the same em (dev-terminal is ~0.7 em, codicon ~0.9), so
/// mixing them in one dropdown renders at visibly different sizes; a single
/// codepoint is what makes "every icon the same size" true by construction.
pub fn icon_for_id(id: &str) -> &'static str {
    let id = profile_shell_id(id).unwrap_or(id).to_ascii_lowercase();
    if id.starts_with("wsl") {
        return "\u{f17c}"; // Linux/Tux (WSL distros)
    }
    match id.as_str() {
        "pwsh" | "powershell" => "\u{ebc7}", // codicon terminal-powershell
        "cmd" => "\u{ebc4}",                 // codicon terminal-cmd
        _ => "\u{ea85}",                     // codicon terminal (every other shell)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ShellArtwork {
    Color(&'static [u8]),
    Monochrome(&'static [u8]),
}

impl ShellArtwork {
    pub(crate) fn svg(self) -> &'static [u8] {
        match self {
            Self::Color(svg) | Self::Monochrome(svg) => svg,
        }
    }
}

/// WSL registry names often contain the distribution's release or vendor name.
/// The same marks are used for an SSH host's canonical distribution id.
const LINUX_ARTWORK: &[(&str, &[u8])] = &[
    ("ubuntu", include_bytes!("../../extra/shell-icons/ubuntu.svgz")),
    ("debian", include_bytes!("../../extra/shell-icons/debian.svgz")),
    ("kali", include_bytes!("../../extra/shell-icons/kali.svgz")),
    ("alpine", include_bytes!("../../extra/shell-icons/alpine.svgz")),
    ("suse", include_bytes!("../../extra/shell-icons/suse.svgz")),
    ("alma", include_bytes!("../../extra/shell-icons/alma.svgz")),
    ("oracle", include_bytes!("../../extra/shell-icons/oracle-linux.svgz")),
    ("euler", include_bytes!("../../extra/shell-icons/open-euler.svgz")),
    ("arch", include_bytes!("../../extra/shell-icons/arch.svgz")),
    ("centos", include_bytes!("../../extra/shell-icons/centos.svgz")),
    ("rhel", include_bytes!("../../extra/shell-icons/rhel.svgz")),
    ("fedora", include_bytes!("../../extra/shell-icons/fedora.svgz")),
    ("rocky", include_bytes!("../../extra/shell-icons/rocky.svgz")),
    ("nixos", include_bytes!("../../extra/shell-icons/nixos.svgz")),
    ("linux", ICON_LINUX),
];

pub(crate) fn linux_artwork(id: &str) -> Option<ShellArtwork> {
    LINUX_ARTWORK
        .iter()
        .find(|(family, _)| *family == id)
        .map(|(_, svg)| ShellArtwork::Monochrome(svg))
}

/// Windows shells, including Git for Windows, retain their source colors.
pub(crate) fn shell_artwork(id: &str) -> Option<ShellArtwork> {
    use ShellArtwork::{Color, Monochrome};

    let lower = profile_shell_id(id).unwrap_or(id).to_ascii_lowercase();
    if let Some(distro) = lower.strip_prefix("wsl:") {
        let svg = LINUX_ARTWORK
            .iter()
            .find(|(family, _)| distro.contains(family))
            .map_or(ICON_LINUX, |(_, svg)| *svg);
        return Some(Monochrome(svg));
    }
    Some(match lower.as_str() {
        "pwsh" => Color(include_bytes!("../../extra/shell-icons/powershell-core.svgz")),
        "powershell" | "ps" => Color(include_bytes!("../../extra/shell-icons/powershell.svgz")),
        "cmd" => Color(include_bytes!("../../extra/shell-icons/cmd.svgz")),
        // The historic "bash" id is Git Bash only on Windows.
        "bash" if !crate::platform::shell::bash_is_git_bash() => {
            Monochrome(include_bytes!("../../extra/shell-icons/bash.svgz"))
        },
        "bash" | "git-bash" | "gitbash" => {
            Color(include_bytes!("../../extra/shell-icons/git-bash.svgz"))
        },
        "fish" => Monochrome(include_bytes!("../../extra/shell-icons/fish.svgz")),
        "zsh" => Monochrome(include_bytes!("../../extra/shell-icons/zsh.svgz")),
        "nu" | "nushell" => Monochrome(include_bytes!("../../extra/shell-icons/nushell.svgz")),
        "wsl" => Monochrome(ICON_LINUX),
        _ => return None,
    })
}

/// Imported profiles persist their shell family and store id together as
/// `profile:<shell-id>|<profile-id>`. Rendering only needs the family; keeping
/// this parser here makes every icon consumer agree on that representation.
fn profile_shell_id(id: &str) -> Option<&str> {
    id.strip_prefix("profile:")
        .or_else(|| id.strip_prefix("PROFILE:"))
        .and_then(|value| value.split_once('|').map(|(shell, _)| shell))
}

const ICON_LINUX: &[u8] = include_bytes!("../../extra/shell-icons/linux.svgz");

/// Full-color brand icon (embedded PNG, rasterized from vector artwork with
/// a 12% safe margin; see THIRD-PARTY-NOTICES) for a shell id — the terminal picker draws this textured
/// quad instead of the flat Nerd Font glyph. WSL distro ids map by distro
/// name (`wsl:Ubuntu` → the Ubuntu roundel), falling back to the generic
/// Tux for unknown distros. `None` = no brand asset; caller keeps the glyph.
#[cfg(feature = "legacy-shell")]
pub fn color_icon_png(id: &str) -> Option<&'static [u8]> {
    const ICON_PWSH: &[u8] = include_bytes!("../../extra/shell-icons/powershell-core.png");
    const ICON_POWERSHELL: &[u8] = include_bytes!("../../extra/shell-icons/powershell.png");
    const ICON_CMD: &[u8] = include_bytes!("../../extra/shell-icons/cmd.png");
    const ICON_GIT_BASH: &[u8] = include_bytes!("../../extra/shell-icons/git-bash.png");
    const ICON_NUSHELL: &[u8] = include_bytes!("../../extra/shell-icons/nushell.png");
    const ICON_LINUX: &[u8] = include_bytes!("../../extra/shell-icons/linux.png");
    const ICON_UBUNTU: &[u8] = include_bytes!("../../extra/shell-icons/ubuntu.png");
    const ICON_DEBIAN: &[u8] = include_bytes!("../../extra/shell-icons/debian.png");
    const ICON_KALI: &[u8] = include_bytes!("../../extra/shell-icons/kali.png");
    const ICON_ALPINE: &[u8] = include_bytes!("../../extra/shell-icons/alpine.png");
    const ICON_SUSE: &[u8] = include_bytes!("../../extra/shell-icons/suse.png");
    const ICON_ALMA: &[u8] = include_bytes!("../../extra/shell-icons/alma.png");
    const ICON_ORACLE: &[u8] = include_bytes!("../../extra/shell-icons/oracle-linux.png");
    const ICON_EULER: &[u8] = include_bytes!("../../extra/shell-icons/open-euler.png");

    let lower = profile_shell_id(id).unwrap_or(id).to_ascii_lowercase();
    if let Some(distro) = lower.strip_prefix("wsl:") {
        // Match the distro family in its name (registry names vary:
        // "Ubuntu-22.04", "kali-linux", "openSUSE-Tumbleweed").
        let asset = if distro.contains("ubuntu") {
            ICON_UBUNTU
        } else if distro.contains("debian") {
            ICON_DEBIAN
        } else if distro.contains("kali") {
            ICON_KALI
        } else if distro.contains("alpine") {
            ICON_ALPINE
        } else if distro.contains("suse") {
            ICON_SUSE
        } else if distro.contains("alma") {
            ICON_ALMA
        } else if distro.contains("oracle") {
            ICON_ORACLE
        } else if distro.contains("euler") {
            ICON_EULER
        } else {
            ICON_LINUX
        };
        return Some(asset);
    }
    Some(match lower.as_str() {
        "pwsh" => ICON_PWSH,
        "powershell" => ICON_POWERSHELL,
        "cmd" => ICON_CMD,
        "bash" | "git-bash" | "gitbash" => ICON_GIT_BASH,
        "nu" => ICON_NUSHELL,
        "wsl" => ICON_LINUX, // legacy id (no distro name)
        _ => return None,
    })
}

/// Human label for a saved shell id, without touching the filesystem — the
/// settings row redraws every frame, so it can't afford `detect_shells`.
/// Mirrors the names detection produces; unknown ids show verbatim.
pub fn display_name_for_id(id: &str) -> String {
    let trimmed = id.trim();
    if let Some(distro) = trimmed.strip_prefix("wsl:") {
        return format!("WSL · {distro}");
    }
    match trimmed.to_ascii_lowercase().as_str() {
        "pwsh" => "PowerShell 7".into(),
        "powershell" | "ps" => "PowerShell".into(),
        "cmd" => "CMD".into(),
        // Windows 上 `bash` id 只可能是 Git Bash；Unix 上就是系统 Bash。
        "bash" => crate::platform::shell::bash_display_name().into(),
        "git-bash" | "gitbash" => "Git Bash".into(),
        "zsh" => "Zsh".into(),
        "fish" => "Fish".into(),
        "zellij" => "Zellij".into(),
        "nu" => "Nushell".into(),
        "niu" => "Niu".into(),
        _ => trimmed.to_owned(),
    }
}

fn existing(path: PathBuf) -> Option<String> {
    path.is_file().then(|| path.display().to_string())
}

fn env_path(var: &str) -> Option<PathBuf> {
    std::env::var_os(var).map(PathBuf::from)
}

/// Process-wide detection snapshot. The registry and PATH only change when the
/// user installs or removes a shell, so a reader that finds the snapshot skips
/// the filesystem walk entirely; [`refresh_detection`] is the explicit boundary
/// where discovery may run again.
struct ShellDetection {
    shells: std::sync::RwLock<Option<Vec<DetectedShell>>>,
}

impl ShellDetection {
    const fn new() -> Self {
        Self { shells: std::sync::RwLock::new(None) }
    }

    fn snapshot(&self) -> Vec<DetectedShell> {
        if let Some(shells) = self.read() {
            return shells;
        }
        // Holding the write lock across detection also keeps concurrent first
        // calls from running the whole scan twice.
        let mut slot = self.shells.write().unwrap_or_else(|poisoned| poisoned.into_inner());
        slot.get_or_insert_with(detect_uncached).clone()
    }

    fn replace(&self, shells: Vec<DetectedShell>) {
        *self.shells.write().unwrap_or_else(|poisoned| poisoned.into_inner()) = Some(shells);
    }

    fn read(&self) -> Option<Vec<DetectedShell>> {
        self.shells.read().unwrap_or_else(|poisoned| poisoned.into_inner()).clone()
    }
}

static SHELL_DETECTION: std::sync::OnceLock<ShellDetection> = std::sync::OnceLock::new();

fn detection_cache() -> &'static ShellDetection {
    SHELL_DETECTION.get_or_init(ShellDetection::new)
}

/// Detect every installed shell, menu order.
///
/// The result is a process-wide snapshot; repeated calls do not touch the
/// registry or PATH again. Call [`refresh_detection`] at an explicit boundary:
/// a picker opening, or a shell-id lookup that missed the snapshot.
pub fn detect_shells() -> Vec<DetectedShell> {
    detection_cache().snapshot()
}

/// Re-run discovery, replace the process-wide snapshot and return it, so a
/// shell installed after startup shows up in the next picker that opens. Only
/// explicit boundaries call this: a picker opening, or a shell-id lookup that
/// missed the snapshot.
pub fn refresh_detection() -> Vec<DetectedShell> {
    let shells = detect_uncached();
    detection_cache().replace(shells.clone());
    shells
}

fn detect_uncached() -> Vec<DetectedShell> {
    #[cfg(test)]
    detection_probe::record();
    #[cfg(windows)]
    {
        detect_windows()
    }
    #[cfg(not(windows))]
    {
        detect_unix()
    }
}

#[cfg(test)]
pub(crate) mod detection_probe {
    use std::cell::Cell;

    // Per-thread so parallel tests and their unrelated detection cannot skew
    // the count. Only [`start`] enables counting, and only on this thread.
    thread_local! {
        static DETECTIONS: Cell<Option<usize>> = const { Cell::new(None) };
    }

    pub(crate) fn start() {
        DETECTIONS.with(|count| count.set(Some(0)));
    }

    pub(crate) fn record() {
        DETECTIONS.with(|count| {
            if let Some(value) = count.get() {
                count.set(Some(value + 1));
            }
        });
    }

    pub(crate) fn stop() -> usize {
        DETECTIONS.with(|count| count.replace(None).unwrap_or(0))
    }
}

/// Unix：`$SHELL` 排第一（它就是用户的登录 shell，也是没选择时的默认），
/// 其余按 `/etc/shells` 的顺序去重列出。id 取可执行文件名（`zsh`、`bash`、
/// `fish`），与 Windows 侧的 `bash` id 同名以便设置文件跨平台复用。
/// 这里只负责「有什么」，不注入 rcfile——Unix 的 OSC 133 集成另行实现。
#[cfg(not(windows))]
fn detect_unix() -> Vec<DetectedShell> {
    let mut shells: Vec<DetectedShell> = Vec::new();
    let mut push = |program: PathBuf| {
        let Some(id) = program.file_name().and_then(|name| name.to_str()) else { return };
        if !program.is_file() || shells.iter().any(|known| known.id == id) {
            return;
        }
        shells.push(DetectedShell {
            name: unix_shell_label(id),
            id: id.to_owned(),
            program: program.display().to_string(),
            args: crate::platform::shell::interactive_args(id),
        });
    };
    if let Ok(login) = pebrel_terminal::tty::default_shell_program() {
        push(PathBuf::from(login));
    }
    if let Ok(list) = std::fs::read_to_string("/etc/shells") {
        for line in list.lines() {
            let line = line.trim();
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            push(PathBuf::from(line));
        }
    }
    // Zellij 不是登录 shell，不会出现在 /etc/shells；复用现有启动身份，
    // 只列出真实可执行文件，不通过运行 shell 或安装软件来探测。
    let mut directories: Vec<PathBuf> = std::env::var_os("PATH")
        .map(|path| std::env::split_paths(&path).collect())
        .unwrap_or_default();
    if cfg!(target_os = "macos") {
        directories.extend([PathBuf::from("/opt/homebrew/bin"), PathBuf::from("/usr/local/bin")]);
    }
    if let Some(program) = find_zellij(directories) {
        push(program);
    }
    shells
}

#[cfg(any(unix, test))]
fn find_zellij(directories: impl IntoIterator<Item = PathBuf>) -> Option<PathBuf> {
    directories.into_iter().filter(|dir| dir.is_absolute()).find_map(|dir| {
        let program = dir.join("zellij");
        let metadata = program.metadata().ok()?;
        if !metadata.is_file() {
            return None;
        }
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt as _;
            if metadata.permissions().mode() & 0o111 == 0 {
                return None;
            }
        }
        Some(program)
    })
}

#[cfg(not(windows))]
fn unix_shell_label(id: &str) -> String {
    match id {
        "zsh" => "Zsh".to_owned(),
        "bash" => "Bash".to_owned(),
        "fish" => "Fish".to_owned(),
        "zellij" => "Zellij".to_owned(),
        "nu" => "Nushell".to_owned(),
        "sh" => "sh".to_owned(),
        "dash" => "Dash".to_owned(),
        "tcsh" | "csh" => id.to_owned(),
        "pwsh" => "PowerShell 7".to_owned(),
        other => other.to_owned(),
    }
}

/// Resolve a settings id (`shell=<id>`) back to a launchable shell. Ids that
/// name the two PTY-integrated executors (`powershell`/`bash` families) return
/// `None` — the PTY layer owns those spawns and their prompt bootstrap.
pub fn resolve_id(id: &str) -> Option<DetectedShell> {
    let id = id.trim();
    if id.is_empty() {
        return None;
    }
    let lower = id.to_ascii_lowercase();
    if crate::platform::shell::uses_legacy_pty_bootstrap(&lower) {
        return None;
    }
    detected_id_in_snapshot(id).or_else(|| find_id(refresh_detection(), id))
}

pub(crate) fn detected_id_in_snapshot(id: &str) -> Option<DetectedShell> {
    find_id(detect_shells(), id)
}

fn find_id(shells: Vec<DetectedShell>, id: &str) -> Option<DetectedShell> {
    shells.into_iter().find(|shell| {
        let executable = std::path::Path::new(&shell.program);
        shell.id.eq_ignore_ascii_case(id) && (!executable.is_absolute() || executable.is_file())
    })
}

pub fn is_pty_integrated_id(id: &str) -> bool {
    crate::platform::shell::uses_legacy_pty_bootstrap(id)
}

#[cfg(windows)]
fn detect_windows() -> Vec<DetectedShell> {
    let mut shells = Vec::new();

    // PowerShell 7+ (pwsh). App Paths registration first (the authoritative
    // source), then the well-known installs. `-NoLogo` is the usual default.
    if let Some(program) = find_pwsh() {
        shells.push(DetectedShell {
            name: "PowerShell 7".into(),
            id: "pwsh".into(),
            program,
            args: vec!["-NoLogo".into()],
        });
    }

    // Windows PowerShell 5.1 — always present on Windows. Kept under the
    // historic `powershell` id so the PTY layer's prompt bootstrap applies.
    if let Some(program) = env_path("SystemRoot")
        .and_then(|root| existing(root.join(r"System32\WindowsPowerShell\v1.0\powershell.exe")))
    {
        shells.push(DetectedShell {
            name: "Windows PowerShell".into(),
            id: "powershell".into(),
            program,
            args: vec!["-NoLogo".into()],
        });
    }

    // CMD. Absolute path (not bare "cmd.exe") so the row shows where it lives.
    if let Some(program) =
        env_path("SystemRoot").and_then(|root| existing(root.join(r"System32\cmd.exe")))
    {
        shells.push(DetectedShell {
            name: "命令提示符 CMD".into(),
            id: "cmd".into(),
            program,
            args: Vec::new(),
        });
    }

    // Git Bash — registry install path first, then well-known dirs.
    // Kept under the historic `bash` id: the PTY layer injects the Nebula
    // rcfile (OSC 7 cwd / prompt contract) on this id.
    if let Some(program) = find_git_bash() {
        shells.push(DetectedShell {
            name: "Git Bash".into(),
            id: "bash".into(),
            program,
            args: vec!["--login".into(), "-i".into()],
        });
    }

    // Prefer PATH, then the standard MSYS2 installs. Other locations can be
    // imported explicitly; discovery never executes a shell to identify it.
    let directories: Vec<PathBuf> = std::env::var_os("PATH")
        .map(|path| std::env::split_paths(&path).collect())
        .unwrap_or_default();
    shells.extend(find_windows_zsh(
        directories.into_iter().chain([PathBuf::from(r"C:\msys64"), PathBuf::from(r"C:\msys32")]),
    ));

    // Nushell — installed per-user; only ever listed via fragment files.
    if let Some(program) = find_nushell() {
        shells.push(DetectedShell {
            name: "Nushell".into(),
            id: "nu".into(),
            program,
            args: Vec::new(),
        });
    }

    // WSL distributions, one entry each (enumerated from Lxss). Hidden
    // plumbing distros (docker-desktop*) are skipped — they aren't shells.
    shells.extend(find_wsl_distros());

    shells
}

/// Reuse directory import's executable validation, shell identity and arguments.
fn find_windows_zsh(directories: impl IntoIterator<Item = PathBuf>) -> Option<DetectedShell> {
    directories.into_iter().filter(|directory| directory.is_absolute()).find_map(|directory| {
        let profile = crate::terminal_profiles::scan_directory(&directory)
            .ok()?
            .into_iter()
            .find(|profile| profile.shell_id.as_deref() == Some("zsh"))?;
        Some(DetectedShell {
            name: profile.name,
            id: profile.shell_id?,
            program: profile.command.to_string_lossy().into_owned(),
            args: profile.args,
        })
    })
}

#[cfg(windows)]
pub(crate) fn find_pwsh() -> Option<String> {
    use winreg::RegKey;
    use winreg::enums::HKEY_LOCAL_MACHINE;

    // 便携安装只登记 PATH；尊重用户选择的顺序，并跳过隐式当前目录。
    if let Some(path) = std::env::var_os("PATH").and_then(|paths| {
        std::env::split_paths(&paths)
            .filter(|directory| directory.is_absolute())
            .find_map(|directory| existing(directory.join("pwsh.exe")))
    }) {
        return Some(path);
    }

    let app_paths = RegKey::predef(HKEY_LOCAL_MACHINE)
        .open_subkey(r"SOFTWARE\Microsoft\Windows\CurrentVersion\App Paths\pwsh.exe")
        .and_then(|key| key.get_value::<String, _>(""))
        .ok()
        .map(PathBuf::from)
        .and_then(existing);
    if app_paths.is_some() {
        return app_paths;
    }

    if let Some(path) =
        env_path("ProgramFiles").and_then(|root| existing(root.join(r"PowerShell\7\pwsh.exe")))
    {
        return Some(path);
    }
    // Store install exposes an execution alias under WindowsApps.
    env_path("LOCALAPPDATA").and_then(|root| existing(root.join(r"Microsoft\WindowsApps\pwsh.exe")))
}

#[cfg(windows)]
fn find_git_bash() -> Option<String> {
    use winreg::RegKey;
    use winreg::enums::{HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE};

    // HKLM then HKCU InstallPath, in that order.
    for hive in [HKEY_LOCAL_MACHINE, HKEY_CURRENT_USER] {
        if let Some(path) = RegKey::predef(hive)
            .open_subkey(r"Software\GitForWindows")
            .and_then(|key| key.get_value::<String, _>("InstallPath"))
            .ok()
            .map(|install| PathBuf::from(install).join(r"bin\bash.exe"))
            .and_then(existing)
        {
            return Some(path);
        }
    }

    // Well-known directories (mirrors the PTY layer's own bash lookup).
    for candidate in
        [r"C:\Program Files\Git\bin\bash.exe", r"C:\Program Files (x86)\Git\bin\bash.exe"]
    {
        if let Some(path) = existing(PathBuf::from(candidate)) {
            return Some(path);
        }
    }
    for root in ["LOCALAPPDATA", "USERPROFILE"].into_iter().filter_map(env_path) {
        for candidate in [
            root.join(r"Programs\Git\bin\bash.exe"),
            root.join(r"scoop\apps\git\current\bin\bash.exe"),
        ] {
            if let Some(path) = existing(candidate) {
                return Some(path);
            }
        }
    }
    None
}

#[cfg(windows)]
fn find_nushell() -> Option<String> {
    for root in ["ProgramFiles", "LOCALAPPDATA", "USERPROFILE"].into_iter().filter_map(env_path) {
        for candidate in [
            root.join(r"nu\bin\nu.exe"),
            root.join(r"Programs\nu\bin\nu.exe"),
            root.join(r"scoop\apps\nu\current\nu.exe"),
        ] {
            if let Some(path) = existing(candidate) {
                return Some(path);
            }
        }
    }
    std::env::var_os("PATH").and_then(|path| {
        std::env::split_paths(&path).map(|dir| dir.join("nu.exe")).find_map(existing)
    })
}

/// 静默 tab 行右侧的 shell 短标：`wsl:Ubuntu` /「WSL · Ubuntu」→ `ubuntu`、
/// 「PowerShell 7」/ `pwsh` → `pwsh`……口径按人叫得出的短名，不按 exe 名。
/// 吃 shell 的 settings id 或菜单显示名都行——两条管道喂进来的是哪种取决
/// 于 tab 的启动方式，短标必须两头一致。
pub fn shell_short_tag(name_or_id: &str) -> String {
    let raw = name_or_id.trim();
    if let Some(distro) = raw.strip_prefix("wsl:") {
        return distro.to_ascii_lowercase();
    }
    // 菜单显示名「WSL · Ubuntu」：发行版名就是短标。
    if let Some((_, distro)) = raw.split_once('·') {
        return distro.trim().to_ascii_lowercase();
    }
    let lower = raw.to_ascii_lowercase();
    // 两个 PowerShell 各有稳定 id，先精确匹配 id 再看显示名：同一台 shell
    // 经 `TabLaunch::Default`（喂 id）和 `TabLaunch::Shell`（喂菜单名）两条
    // 管道进来，必须标成同一个词，否则「新建的 tab」和「恢复出来的 tab」
    // 明明是同一个 shell 却挂着两个短标。
    match lower.as_str() {
        "pwsh" => return "pwsh".into(),
        "powershell" | "ps" => return "ps".into(),
        _ => {},
    }
    if lower.contains("powershell") {
        // 用户口头就用 pwsh 指 7、ps 指系统自带的 5.1；两者都是缩写，且
        // 同时装着两版时在侧栏一眼分得开。
        return if lower.contains("windows") { "ps".into() } else { "pwsh".into() };
    }
    if lower.contains("bash") {
        return "bash".into();
    }
    if lower.contains("nushell") {
        return "nu".into();
    }
    if lower.contains("cmd") || lower.contains("命令提示符") {
        return "cmd".into();
    }
    // 未知的取首词小写、封顶 10 字符——这是注脚，不是第二个标签名。
    lower.split_whitespace().next().unwrap_or("").chars().take(10).collect()
}

/// 一次 WSL 启动用的发行版名：只认选项区里 `-d` / `--distribution` 显式给出的那个。
///
/// 裸 `wsl` 启动跑的是系统默认发行版，名字我们无从得知——宁可返回 `None`
/// 让调用方保持现状，也不猜一个可能错的发行版去拼路径。非 WSL 程序同样
/// 返回 `None`（按 `file_stem` 判断，`wsl.exe` / 全路径都认）。
///
/// 旧壳 `window_context::focused_wsl_cwd` 的判定原样固化在这里，两壳共用。
/// 需要「这个 pane 实际进了哪个发行版」时用 [`wsl_spawn_distro`]。
pub fn wsl_launch_distro<'a>(program: &str, args: &'a [String]) -> Option<&'a str> {
    match wsl_launch(program, args)?.distribution {
        WslDistribution::Name(name) => Some(name),
        _ => None,
    }
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub(crate) enum WslDistribution<'a> {
    #[default]
    Default,
    Name(&'a str),
    Id(&'a str),
    System,
}

/// The parts of `wsl.exe`'s own option region that decide the guest identity.
#[derive(Default)]
pub(crate) struct WslOptions<'a> {
    pub(crate) distribution: WslDistribution<'a>,
    pub(crate) user: Option<&'a str>,
    /// The launch picks its own start directory: a leading `~`, `--cd` or `--cd=`.
    pub(crate) chooses_directory: bool,
    /// The guest program, or `None` for the guest's default shell.
    pub(crate) command: Option<&'a str>,
    pub(crate) directory: Option<&'a str>,
}

impl WslOptions<'_> {
    /// Resolve names only. An explicit ID or the system guest never uses the default.
    pub(crate) fn spawn_distro(&self, default: impl FnOnce() -> Option<String>) -> Option<String> {
        match self.distribution {
            WslDistribution::Default => default(),
            WslDistribution::Name(name) => Some(name.to_owned()),
            WslDistribution::Id(_) | WslDistribution::System => None,
        }
    }
}

/// A guest launch; host management commands and malformed options have no guest.
pub(crate) fn wsl_launch<'a>(program: &str, args: &'a [String]) -> Option<WslOptions<'a>> {
    if is_wsl_launcher(program) { wsl_options(args, |_| {}) } else { None }
}

/// Before ordinary options, WSL also accepts a distribution GUID, then `~`.
fn legacy_wsl_id(value: &str) -> bool {
    let value = value.strip_prefix('{').and_then(|s| s.strip_suffix('}')).unwrap_or(value);
    value.len() == 36
        && value.bytes().enumerate().all(|(i, b)| {
            if matches!(i, 8 | 13 | 18 | 23) { b == b'-' } else { b.is_ascii_hexdigit() }
        })
}

/// Report the exact spans owned by WSL's directory options so a copied pane can
/// replace them without examining the guest command or another option's value.
fn wsl_options(
    args: &[String],
    mut directory: impl FnMut(std::ops::Range<usize>),
) -> Option<WslOptions<'_>> {
    let mut arguments = args.iter().map(String::as_str).peekable();
    let mut options = WslOptions::default();
    if let Some(id) = arguments.next_if(|arg| legacy_wsl_id(arg)) {
        options.distribution = WslDistribution::Id(id);
    }
    if arguments.next_if_eq(&"~").is_some() {
        options.chooses_directory = true;
        options.directory = Some("~");
        let end = args.len() - arguments.len();
        directory(end - 1..end);
    }
    let mut system = false;
    while let Some(arg) = arguments.next() {
        match arg {
            "--system" => system = true,
            "--" => {
                options.command = arguments.next();
                break;
            },
            "-e" | "--exec" => {
                options.command = Some(arguments.next().filter(|arg| !arg.is_empty())?);
                break;
            },
            _ if arg.starts_with('-') => {
                let start = args.len() - arguments.len() - 1;
                let (flag, inline) = if arg.starts_with("--") {
                    arg.split_once('=').map_or((arg, None), |(key, value)| (key, Some(value)))
                } else {
                    (arg, None)
                };
                let mut value = || inline.or_else(|| arguments.next()).filter(|s| !s.is_empty());
                match flag {
                    "-d" | "--distribution" if options.distribution == WslDistribution::Default => {
                        options.distribution = WslDistribution::Name(value()?);
                    },
                    "--distribution-id" => options.distribution = WslDistribution::Id(value()?),
                    "-u" | "--user" => options.user = Some(value()?),
                    "--cd" => {
                        let dir = value()?;
                        options.chooses_directory = true;
                        options.directory = Some(dir);
                        directory(start..args.len() - arguments.len());
                    },
                    "--shell-type" | "--parent-console" => {
                        value()?;
                    },
                    // Management actions and unrecognized switches never start a guest command.
                    _ => return None,
                }
            },
            command => {
                options.command = Some(command);
                break;
            },
        }
    }
    if system {
        options.distribution = WslDistribution::System;
    }
    Some(options)
}

/// [`WslOptions::spawn_distro`] with the registry default. Call it only at spawn
/// and snapshot it: read later, the default may have changed, which is the guess
/// [`wsl_launch_distro`] refuses.
pub fn wsl_spawn_distro(program: &str, args: &[String]) -> Option<String> {
    wsl_launch(program, args)?.spawn_distro(crate::platform::shell::default_wsl_distro)
}

/// Accepts `wsl`, `wsl.exe` and full paths, comparing `file_stem` without case;
/// the one WSL check for launches.
pub(crate) fn is_wsl_launcher(program: &str) -> bool {
    let filename = program.rsplit(['/', '\\']).next().unwrap_or(program);
    std::path::Path::new(filename)
        .file_stem()
        .and_then(|stem| stem.to_str())
        .is_some_and(|stem| stem.eq_ignore_ascii_case("wsl"))
}

/// 一次 WSL 启动用的来宾用户：只认显式 `-u` / `--user`。探测来宾进程时必须
/// 使用同一个用户，否则 `wsl.exe` 可能启动另一份默认用户环境，看不到目标
/// Codex 的 `/proc`。
pub fn wsl_launch_user<'a>(program: &str, args: &'a [String]) -> Option<&'a str> {
    wsl_launch(program, args)?.user
}

/// 终端报的 cwd 是来宾侧的绝对路径吗（`/home/x`）。宿主路径（`D:\…`）不需要
/// 映射，交给普通路径分支即可。
pub fn wsl_guest_cwd(cwd: &str) -> Option<&str> {
    let trimmed = cwd.trim();
    trimmed.starts_with('/').then_some(trimmed)
}

/// Set the WSL guest cwd without changing its distribution, user or command.
/// A path `wsl.exe` cannot receive as one argument (see [`wsl_raw_arg`]) is refused.
pub fn wsl_args_at(program: &str, args: &[String], cwd: &str) -> Option<Vec<String>> {
    if !cwd.starts_with('/') || cwd.chars().any(char::is_control) {
        return None;
    }
    let target = wsl_cd::effective_wsl_cd(program, args, cwd);
    wsl_args_with_directory(program, args, Some(&wsl_raw_arg(&target)?))
}

/// An explicit startup directory may be a guest path, guest home or an already
/// validated absolute host path. Keep WSL's raw argument quoting in one place.
pub(crate) fn wsl_args_in_directory(
    program: &str,
    args: &[String],
    cwd: &str,
) -> Option<Vec<String>> {
    if cwd.is_empty() || cwd.chars().any(char::is_control) {
        return None;
    }
    let target = wsl_cd::effective_wsl_cd(program, args, cwd);
    wsl_args_with_directory(program, args, Some(&wsl_raw_arg(&target)?))
}

/// Direct-command argv is escaped once by the native PTY encoder.
pub(crate) fn wsl_literal_args_in_directory(
    program: &str,
    args: &[String],
    cwd: &str,
) -> Option<Vec<String>> {
    if cwd.is_empty() || cwd.chars().any(char::is_control) || !wsl_accepts_startup_arg(cwd) {
        return None;
    }
    let target = wsl_cd::effective_wsl_cd(program, args, cwd);
    wsl_args_with_directory(program, args, Some(&target))
}

/// A value as one raw argument of the command line `wsl.exe` splits itself: a
/// value with whitespace is quoted whole (see [`wsl_accepts_startup_arg`]).
fn wsl_raw_arg(value: &str) -> Option<String> {
    if !wsl_accepts_startup_arg(value) {
        return None;
    }
    Some(if value.contains([' ', '\t']) { format!("\"{value}\"") } else { value.to_owned() })
}

/// Raw WSL startup options use a different parser from the argv after `--exec`.
/// Keep the verified quote boundary for injected `--cd` values only; direct-exec
/// arguments retain `Command`'s native quoting.
pub(crate) fn wsl_accepts_startup_arg(value: &str) -> bool {
    !value.contains('"')
}

/// Pin the spawn-time distribution into a WSL launch that follows the default;
/// one that selects its own is returned unchanged, non-WSL programs `None`.
pub fn wsl_args_pinned(program: &str, args: &[String], distro: &str) -> Option<Vec<String>> {
    if !is_wsl_launcher(program) {
        return None;
    }
    if distro.is_empty()
        || !wsl_options(args, |_| {})
            .is_some_and(|options| options.distribution == WslDistribution::Default)
    {
        return Some(args.to_vec());
    }
    // `~` is only valid first, so the distribution goes after it.
    let at = usize::from(args.first().is_some_and(|arg| arg == "~"));
    let mut pinned = args.to_vec();
    pinned.splice(at..at, ["-d".to_owned(), distro.to_owned()]);
    Some(pinned)
}

/// Carry a raw own directory only when both launches explicitly identify the same guest.
pub(crate) fn wsl_args_with_restored_directory(
    previous_program: &str,
    previous_args: &[String],
    program: &str,
    args: &[String],
) -> Option<Vec<String>> {
    let previous = wsl_launch(previous_program, previous_args)?;
    let current = wsl_launch(program, args)?;
    let (WslDistribution::Name(old), WslDistribution::Name(new)) =
        (previous.distribution, current.distribution)
    else {
        return None;
    };
    if old != new || previous.user.zip(current.user).is_none_or(|(old, new)| old != new) {
        return None;
    }
    let restored = previous.directory?;
    let unquoted =
        restored.strip_prefix('"').and_then(|value| value.strip_suffix('"')).unwrap_or(restored);
    let target = match wsl_cd::effective_wsl_cd(program, args, unquoted) {
        std::borrow::Cow::Borrowed(_) => std::borrow::Cow::Borrowed(restored),
        std::borrow::Cow::Owned(host) => std::borrow::Cow::Owned(wsl_raw_arg(&host)?),
    };
    wsl_args_with_directory(program, args, Some(&target))
}

/// Let WSL inherit an explicit host cwd, removing only its own --cd options.
pub fn wsl_args_in_host_directory(program: &str, args: &[String]) -> Option<Vec<String>> {
    wsl_args_with_directory(program, args, None)
}

fn wsl_args_with_directory(
    program: &str,
    args: &[String],
    cwd: Option<&str>,
) -> Option<Vec<String>> {
    if !is_wsl_launcher(program) {
        return None;
    }
    // WSL consumes a legacy GUID before any options. Keep it before the new cwd.
    let mut copied = usize::from(args.first().is_some_and(|arg| legacy_wsl_id(arg)));
    let mut result = args[..copied].to_vec();
    if let Some(cwd) = cwd {
        result.extend(["--cd".into(), cwd.to_owned()]);
    }
    wsl_options(args, |directory| {
        result.extend_from_slice(&args[copied..directory.start]);
        copied = directory.end;
    })?;
    result.extend_from_slice(&args[copied..]);
    Some(result)
}

/// 来宾绝对路径 → `\\wsl.localhost\<发行版>\…` 形式的宿主 UNC 路径（纯拼接，
/// 不碰文件系统，便于单测）。
///
/// 用 `\\wsl.localhost\` 而非旧壳的 `\\wsl$\`：后者是 WSL 早期形式，新版
/// Windows 只保留 `wsl.localhost` 作为正式名（`wsl_distro_names` 的注释里
/// 早就写明目录选择器钉的是 `\\wsl.localhost\<名>`）。两种形式在不支持
/// 9P 重定向的机器上都不可达，见 [`wsl_unc_cwd`]。
pub fn wsl_unc_path(distro: &str, guest_path: &str) -> std::path::PathBuf {
    std::path::PathBuf::from(format!(
        "\\\\wsl.localhost\\{distro}{}",
        guest_path.replace('/', "\\")
    ))
}

/// 一个 WSL 终端的位置：发行版名 + 来宾绝对路径。
///
/// 即使宿主看不见来宾文件系统（9P 重定向不可用，见 [`wsl_unc_cwd`]）这个位置
/// 依然成立——拿着它可以用 [`wsl_exec_command`] 直接在来宾里干活。
/// Git 视图识别 WSL 仓库靠的就是它，不依赖任何 UNC 映射。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WslCwd {
    pub distro: String,
    pub guest: String,
}

/// `wsl.exe -d <distro> [-u <user>] --exec` for host-side guest helpers (git,
/// find, cat, the shell probe): `--` would let the guest's login shell expand a
/// reported cwd. Append arguments through `Command::arg`/`args`; never join them
/// into shell text.
pub(crate) fn wsl_exec_command(distro: &str, user: Option<&str>) -> std::process::Command {
    let mut command = std::process::Command::new("wsl.exe");
    command.args(["-d", distro]);
    if let Some(user) = user {
        command.args(["-u", user]);
    }
    command.arg("--exec");
    command
}

/// 认出「聚焦终端属于某个 WSL 发行版、且正停在来宾的某个目录」。
///
/// 刻意**不**验证目录存在：宿主无法可靠地看到来宾文件系统，能验证的地方只有
/// 来宾里——而那正是调用方紧接着要跑的那条命令本身。
///
/// 只剩旧壳按 launch 参数识别；新壳 pane 用 spawn 时的 [`wsl_spawn_distro`] 快照。
#[cfg_attr(not(feature = "legacy-shell"), allow(dead_code))]
pub fn wsl_cwd(cwd: &str, program: &str, args: &[String]) -> Option<WslCwd> {
    let guest = wsl_guest_cwd(cwd)?;
    let distro = wsl_launch_distro(program, args)?;
    Some(WslCwd { distro: distro.to_owned(), guest: guest.to_owned() })
}

/// [`WslCwd`] → 宿主可见的 UNC 路径，**且确认它真的可达**。两壳的抽屉都经这
/// 一个入口，`is_dir` 把关只写一遍。
///
/// # 为什么必须 `is_dir()` 把关
///
/// `\\wsl.localhost\…` 依赖 WSL 的 9P 文件重定向（P9NP 网络提供程序）。
/// 发行版没启动、或这台机器的 9P 重定向根本不工作时，UNC 路径不可达——
/// 2026-08-20 实测：WSL 2.7.8 + Windows 22631 上 `\\wsl$\` 与
/// `\\wsl.localhost\` 两种形式经 cmd / PowerShell / .NET 三条路都是"系统
/// 找不到指定的路径"，而发行版 `wsl -l -v` 明确 Running、P9NP 也在
/// `ProviderOrder` 里、进程未提升（排除 UAC 会话隔离）。这种环境下本函数
/// 一律返回 `None`，调用方必须能接受「拿不到宿主路径」并另寻出路（拿
/// [`WslCwd`] 在来宾里直接跑命令），不能假定映射一定成功。
pub fn wsl_unc_cwd(located: &WslCwd) -> Option<std::path::PathBuf> {
    let path = wsl_unc_path(&located.distro, &located.guest);
    path.is_dir().then_some(path)
}

/// 让 WSL 来宾上报命令开始、完成、cwd 与新提示符边界所需的环境变量；
/// 非 WSL 启动返回空。
///
/// # 为什么只能走环境变量
///
/// `wsl.exe` 必须原样启动来宾的登录 shell（`chsh` 语义，见
/// [`ShellIntegration::WslDefault`]——追加 `--exec bash` 是 1.1.0 的实际回归），
/// 所以既不能改启动参数、也没有宿主侧的 rc 文件可注入。可行的只剩环境变量：
/// bash 每画一次提示符都会执行 `$PROMPT_COMMAND`，而 `WSLENV` 会把点名的宿主
/// 变量原样送进来宾。
///
/// OSC 133;D/A 与终端 shell 状态机同序：`D` 是命令完成的权威边沿，`A`
/// 标记接下来绘制的提示符；OSC 1337 CurrentDir 只负责 cwd，不承担 Agent 生命周期。
/// Debian/Ubuntu 的默认 `.bashrc` 只设 OSC 0 窗口标题，不发这些标记（实测
/// `PROMPT_COMMAND` 为空）。
///
/// 尽力而为、失败无害：fish（不认 `PROMPT_COMMAND`），或用户自己在 rc 里直接
/// 赋值把它覆盖掉，都只是回到"不上报"的现状，不会影响 shell 正常启动。zsh 用
/// `zsh_integration`：来宾确认过的 bootstrap 目录经 `WSLENV` `/p` 作为 `ZDOTDIR`
/// 送进来宾，见 `architecture/notes/pebrel_app/platform/`。它必须是
/// `wsl_guest_shell::takes_zsh_bootstrap` 的答案：宿主 `WSLENV` 已转发用户自己的
/// `ZDOTDIR` 时，那里已经拒绝接管。
pub fn wsl_cwd_report_env(
    program: &str,
    current_wslenv: Option<&str>,
    zsh_integration: Option<&str>,
) -> Vec<(String, String)> {
    if !is_wsl_launcher(program) {
        return Vec::new();
    }
    // 用 `$PWD` 而不是 `$(pwd)`；身份与命令开始钩子只在首个提示符安装一次。
    // 初始提示符多发的 D 无害，
    // Runtime submit barrier 会拒绝把它错配给尚未真正提交的新命令。
    // 首个提示符撤掉只给 zsh 的接管（验证后来宾又 `chsh` 的兜底），规则同
    // [`strip_wsl_zsh_takeover`]。
    const REPORT: &str = r#"__nebula_status=$?; if [ -z "${__pebrel_shell_token:-}" ]; then __pebrel_shell_token=$(printf '%s' "wsl|${WSL_DISTRO_NAME:-}|bash:${HOSTNAME:-wsl}:${BASHPID:-$$}:$RANDOM" | base64 | tr -d '\r\n');
if [ -n "${NEBULA_ZSH_INTEGRATION:-}" ]; then [ "${ZDOTDIR-}" = "$NEBULA_ZSH_INTEGRATION" ] && unset ZDOTDIR; unset NEBULA_ZSH_INTEGRATION; __nebula_keep=; for __nebula_entry in ${WSLENV//:/ }; do case ${__nebula_entry%%/*} in ZDOTDIR|NEBULA_ZSH_INTEGRATION) ;; *) __nebula_keep=${__nebula_keep:+$__nebula_keep:}$__nebula_entry ;; esac; done; WSLENV=$__nebula_keep; unset __nebula_keep __nebula_entry; fi
if (( BASH_VERSINFO[0] > 4 || BASH_VERSINFO[0] == 4 && BASH_VERSINFO[1] >= 4 )); then
    PS0=$'\033]133;C\007'"${PS0-}"
fi
__PEBREL_CONNECTION_HOOK__
fi; printf '\033]1337;SetUserVar=pebrel_shell=%s\007' "$__pebrel_shell_token"; if typeset -f __pebrel_editor_ready_report >/dev/null; then __pebrel_editor_ready_report; fi; printf '\033]133;D;%s\007\033]1337;CurrentDir=%s\007\033]133;A\007' "$__nebula_status" "$PWD""#;
    // 宿主侧可能已经有 WSLENV（别的工具设的），必须追加而不是覆盖。
    let mut wslenv = effective_wslenv(current_wslenv);
    let report =
        REPORT.replace("__PEBREL_CONNECTION_HOOK__", pebrel_terminal::tty::connection_shell());
    let mut additions = vec![("PROMPT_COMMAND".to_owned(), report)];
    append_wslenv(&mut wslenv, "PROMPT_COMMAND");
    if let Some(directory) = zsh_integration {
        // `/u` keeps them from Windows programs; the guest scripts drop them for nested guests.
        for name in WSL_ZSH_TAKEOVER {
            additions.push((name.to_owned(), directory.to_owned()));
            append_wslenv(&mut wslenv, &format!("{name}/pu"));
        }
    }
    additions.push(("WSLENV".to_owned(), wslenv));
    additions
}

/// The variables of [`wsl_cwd_report_env`]'s zsh takeover.
const WSL_ZSH_TAKEOVER: [&str; 2] = ["ZDOTDIR", "NEBULA_ZSH_INTEGRATION"];

/// Remove the zsh takeover from a pane environment for a `wsl.exe --exec`
/// helper (`pane.exec`, Runtime git): it never runs the bootstrap `.zshenv`
/// that undoes it, so an installer would overwrite the bootstrap and a nested
/// `wsl.exe` would carry it into another guest.
pub(crate) fn strip_wsl_zsh_takeover(env: &mut std::collections::HashMap<String, String>) {
    let Some(bootstrap) = env.remove("NEBULA_ZSH_INTEGRATION") else { return };
    if env.get("ZDOTDIR") == Some(&bootstrap) {
        env.remove("ZDOTDIR");
    }
    if let Some(wslenv) = env.get_mut("WSLENV") {
        *wslenv = wslenv
            .split(':')
            .filter(|entry| !WSL_ZSH_TAKEOVER.contains(&wslenv_name(entry)))
            .collect::<Vec<_>>()
            .join(":");
    }
}

/// Whether a guest program is zsh (`zsh`, `/usr/bin/zsh`, `zsh-5.9`); an empty
/// or unknown name is not.
pub(crate) fn is_zsh_program(command: &str) -> bool {
    let name = command.rsplit('/').next().unwrap_or(command);
    name == "zsh" || name.starts_with("zsh-")
}

/// The `WSLENV` a spawn starts from: the pane environment's value if it has one,
/// otherwise this process's.
pub(crate) fn effective_wslenv(current: Option<&str>) -> String {
    current.map(str::to_owned).or_else(|| std::env::var("WSLENV").ok()).unwrap_or_default()
}

/// Whether `WSLENV` already forwards `name`, with or without flags.
pub(crate) fn wslenv_forwards(wslenv: &str, name: &str) -> bool {
    wslenv.split(':').any(|entry| wslenv_name(entry) == name)
}

/// The shell a local pane spawns from the configured launch (`effective`) and
/// the snapshotted one (`effective`, or the PTY default). A PTY-default WSL spawns
/// the snapshot explicitly, other PTY defaults stay `None`; a WSL spawn is pinned
/// to `distro` while the caller persists the launch as configured.
pub(crate) fn spawn_shell(
    effective: Option<pebrel_terminal::tty::Shell>,
    snapshot: Option<&pebrel_terminal::tty::Shell>,
    distro: Option<&str>,
) -> Option<pebrel_terminal::tty::Shell> {
    let shell =
        effective.or_else(|| snapshot.filter(|shell| is_wsl_launcher(shell.program())).cloned())?;
    match distro.and_then(|distro| wsl_args_pinned(shell.program(), shell.args(), distro)) {
        Some(args) => Some(pebrel_terminal::tty::Shell::new(shell.program().to_owned(), args)),
        None => Some(shell),
    }
}

/// Append a `WSLENV` entry, deduplicated by variable name: an existing entry for
/// the same name (whatever its flags) is kept as is.
pub(crate) fn append_wslenv(wslenv: &mut String, entry: &str) {
    if wslenv_forwards(wslenv, wslenv_name(entry)) {
        return;
    }
    if !wslenv.is_empty() {
        wslenv.push(':');
    }
    wslenv.push_str(entry);
}

/// The variable name of a `WSLENV` entry (`NEBULA_CLI/p` → `NEBULA_CLI`).
pub(crate) fn wslenv_name(entry: &str) -> &str {
    entry.split('/').next().unwrap_or(entry)
}

/// WSL automount 路径（仅 `/mnt/<盘>`）→ 宿主可见且已确认存在的目录。
///
/// 先做严格形态门控很重要：Windows 会把 POSIX `/` 当成当前盘根目录；若先
/// 交给通用路径转换，WSL `/` 就会被误显示成 Nebula 当前所在的 `D:\`。
pub fn wsl_mounted_host_cwd(located: &WslCwd) -> Option<std::path::PathBuf> {
    let suffix = located.guest.trim().strip_prefix("/mnt/")?;
    let bytes = suffix.as_bytes();
    if bytes.len() > 1 && bytes[1] != b'/' || !bytes.first().is_some_and(u8::is_ascii_alphabetic) {
        return None;
    }

    #[cfg(windows)]
    {
        let path = crate::file_uri::file_uri_to_local_path(&format!("file://{}", located.guest))?;
        return path.is_dir().then_some(path);
    }
    #[cfg(not(windows))]
    None
}

/// [`WslCwd`] → 宿主可见且**已确认可达**的路径，按两条路依次尝试。
///
/// 1. `/mnt/<盘>/…`（automount——WSL 里访问宿主盘的常规形态，也是绝大多数人
///    实际工作的位置）本来就是宿主路径 `<盘>:\…`。这条不经任何网络重定向，
///    永远可达，所以目录树在 `/mnt/d/...` 下能真正跟随 WSL 终端。
/// 2. 来宾自有路径（`/home/…`）只能走 `\\wsl.localhost\…`，见 [`wsl_unc_cwd`]
///    ——9P 重定向不可用的机器上会失败并返回 `None`，调用方按既有语义保持
///    上一个已知目录。
///
/// 两条都失败也不影响 Git 视图：那条路走 [`WslCwd`] 在来宾里直接跑 git。
pub fn wsl_host_cwd(located: &WslCwd) -> Option<std::path::PathBuf> {
    wsl_mounted_host_cwd(located).or_else(|| wsl_unc_cwd(located))
}

/// 已注册 WSL 发行版的名字（注册表 `Lxss` 各子键的 `DistributionName`），
/// 字母序。目录选择器用它把 `\\wsl.localhost\<名>` 钉进侧栏——系统的
/// 「Linux」导航节点不是每台 Win11 都有（issue #12 的现场就没有），钉进
/// 去的入口才保证在。跳过 docker-desktop 等管道发行版，口径同 shell 菜单。
#[cfg(windows)]
pub fn wsl_distro_names() -> Vec<String> {
    crate::platform::shell::registered_wsl_distros(&|| false)
        .into_iter()
        .filter(|name| !name.starts_with("docker-desktop"))
        .collect()
}

#[cfg(windows)]
fn find_wsl_distros() -> Vec<DetectedShell> {
    use winreg::RegKey;
    use winreg::enums::HKEY_CURRENT_USER;

    let wsl_exe = match crate::platform::shell::wsl_executable() {
        Some(path) => path,
        None => return Vec::new(),
    };

    let lxss = match RegKey::predef(HKEY_CURRENT_USER)
        .open_subkey(r"Software\Microsoft\Windows\CurrentVersion\Lxss")
    {
        Ok(key) => key,
        // WSL installed but no registered distro: offer the default entry
        // only when the legacy bash.exe shim exists.
        Err(_) => {
            return env_path("SystemRoot")
                .and_then(|root| existing(root.join(r"System32\bash.exe")))
                .map(|_| {
                    vec![DetectedShell {
                        name: "WSL".into(),
                        id: "wsl".into(),
                        program: wsl_exe,
                        args: Vec::new(),
                    }]
                })
                .unwrap_or_default();
        },
    };

    let mut distros = Vec::new();
    for guid in lxss.enum_keys().flatten() {
        let Ok(sub) = lxss.open_subkey(&guid) else { continue };
        let Ok(name) = sub.get_value::<String, _>("DistributionName") else { continue };
        // Plumbing distros are not user shells.
        if name.starts_with("docker-desktop") {
            continue;
        }
        distros.push(DetectedShell {
            name: format!("WSL · {name}"),
            id: format!("wsl:{name}"),
            program: wsl_exe.clone(),
            args: vec!["-d".into(), name],
        });
    }
    distros.sort_by(|a, b| a.name.cmp(&b.name));
    distros
}

#[cfg(test)]
mod tests {
    #[test]
    fn windows_zsh_discovery_preserves_path_precedence_and_launch_arguments() {
        let temp = tempfile::tempdir().unwrap();
        let path_directory = temp.path().join("shells with spaces");
        let msys = temp.path().join("msys64");
        let msys_bin = msys.join("usr").join("bin");
        let missing = temp.path().join("missing");
        assert!(super::find_windows_zsh([missing.clone(), temp.path().to_path_buf()]).is_none());

        // A minimal x86 PE header is accepted on all supported Windows hosts.
        let mut executable = vec![0_u8; 0x86];
        executable[..2].copy_from_slice(b"MZ");
        executable[0x3c..0x40].copy_from_slice(&0x80_u32.to_le_bytes());
        executable[0x80..0x84].copy_from_slice(b"PE\0\0");
        executable[0x84..0x86].copy_from_slice(&0x014c_u16.to_le_bytes());
        for directory in [&path_directory, &msys_bin] {
            std::fs::create_dir_all(directory).unwrap();
            for name in ["bash.exe", "zsh.exe"] {
                std::fs::write(directory.join(name), &executable).unwrap();
            }
        }

        for (directories, expected) in [
            (
                vec![
                    missing.clone(),
                    path_directory.join("zsh.exe"),
                    path_directory.clone(),
                    msys.clone(),
                ],
                path_directory,
            ),
            (vec![missing, msys], msys_bin),
        ] {
            let detected = super::find_windows_zsh(directories).expect("installed Zsh");
            let command = expected.join("zsh.exe").canonicalize().unwrap();
            assert_eq!(detected.id, "zsh");
            assert_eq!(detected.name, "Zsh");
            assert_eq!(detected.integration(), super::ShellIntegration::Unsupported);
            assert_eq!(detected.shell().program(), command.to_str().unwrap());
            assert_eq!(detected.shell().args(), ["--login", "-i"]);
        }
    }

    #[test]
    fn zellij_discovery_requires_an_installed_program_and_preserves_argv() {
        let directory = tempfile::tempdir().unwrap();
        assert!(super::find_zellij([directory.path().to_path_buf()]).is_none());
        let program = directory.path().join("zellij");
        std::fs::write(&program, b"#!/bin/sh\n").unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt as _;
            std::fs::set_permissions(&program, std::fs::Permissions::from_mode(0o644)).unwrap();
            assert!(super::find_zellij([directory.path().to_path_buf()]).is_none());
            std::fs::set_permissions(&program, std::fs::Permissions::from_mode(0o755)).unwrap();
        }
        assert_eq!(super::find_zellij([directory.path().to_path_buf()]), Some(program.clone()));
        let detected = super::DetectedShell {
            id: "zellij".into(),
            name: super::display_name_for_id("zellij"),
            program: program.to_string_lossy().into_owned(),
            args: crate::platform::shell::interactive_args("zellij"),
        };
        assert_eq!(detected.name, "Zellij");
        assert_eq!(detected.shell().program(), program.to_str().unwrap());
        assert!(detected.shell().args().is_empty(), "Zellij must not receive shell login flags");
    }

    /// WSL 位置识别：发行版只认显式 `-d` / `--distribution`。裸 `wsl` 用的是
    /// 系统默认发行版，名字无从得知——必须放弃而不是猜，否则会拼出一条指向
    /// 错误发行版的路径。
    #[test]
    fn wsl_location_only_trusts_an_explicit_distribution() {
        let owned =
            |args: &[&str]| -> Vec<String> { args.iter().map(|arg| (*arg).to_owned()).collect() };

        for flag in ["-d", "--distribution"] {
            let args = owned(&[flag, "Debian"]);
            assert_eq!(super::wsl_launch_distro("wsl.exe", &args), Some("Debian"));
            let located = super::wsl_cwd("/home/hello", r"C:\Windows\System32\wsl.exe", &args)
                .expect("WSL 位置");
            assert_eq!(located.distro, "Debian");
            assert_eq!(located.guest, "/home/hello");
        }

        // 裸 `wsl`、缺发行版名、以及非 WSL 程序都不识别。
        assert_eq!(super::wsl_launch_distro("wsl.exe", &[]), None);
        assert_eq!(super::wsl_launch_distro("wsl.exe", &owned(&["-d"])), None);
        assert_eq!(super::wsl_launch_distro("wsl.exe", &owned(&["-d", ""])), None);
        assert_eq!(super::wsl_launch_distro("pwsh.exe", &owned(&["-d", "Debian"])), None);

        assert_eq!(super::wsl_launch_user("wsl.exe", &owned(&["--user", "hello"])), Some("hello"));
        assert_eq!(super::wsl_launch_user("wsl.exe", &owned(&["--user=hello"])), Some("hello"));
        assert_eq!(super::wsl_launch_user("wsl.exe", &owned(&["--user"])), None);
        assert_eq!(
            super::wsl_launch_user("wsl.exe", &owned(&["--exec", "tool", "--user", "remote"])),
            None
        );
        assert_eq!(super::wsl_launch_user("pwsh.exe", &owned(&["--user", "hello"])), None);
    }

    /// 只有来宾绝对路径需要映射；宿主路径与空 cwd 走普通分支。
    #[test]
    fn wsl_guest_cwd_accepts_only_absolute_guest_paths() {
        assert_eq!(super::wsl_guest_cwd("  /home/hello  "), Some("/home/hello"));
        assert_eq!(super::wsl_guest_cwd("/"), Some("/"));
        assert_eq!(super::wsl_guest_cwd(r"D:\temp_build"), None);
        assert_eq!(super::wsl_guest_cwd(""), None);
        assert_eq!(super::wsl_guest_cwd("home/hello"), None);
    }

    #[test]
    fn wsl_duplicate_directory_replaces_launch_options_and_preserves_identity() {
        let args =
            ["-d", "Team Linux", "--cd", "/old", "-u", "guest", "--cd=/older"].map(String::from);
        // The explicit-shell command line is joined raw and wsl.exe only pairs quotes:
        // backslashes stay literal, and a `"` cannot be carried at all.
        let cwd = r"/home/guest/Team's project\ ";
        assert_eq!(
            super::wsl_args_at(r"C:\Windows\System32\WSL.EXE", &args, cwd).unwrap(),
            ["--cd", r#""/home/guest/Team's project\ ""#, "-d", "Team Linux", "-u", "guest"]
        );
        assert!(super::wsl_args_at("wsl.exe", &args, "/tmp/i\" touch /tmp/x #").is_none());
        let id = ["--distribution-id", "{0000}", "--cd", "/old"].map(String::from);
        assert_eq!(
            super::wsl_args_at("wsl.exe", &id, "/new").unwrap(),
            ["--cd", "/new", "--distribution-id", "{0000}"]
        );
        assert_eq!(super::wsl_args_at("wsl", &[], "/home/guest").unwrap(), ["--cd", "/home/guest"]);
    }

    #[test]
    fn wsl_duplicate_directory_does_not_rewrite_guest_command_arguments() {
        for marker in [Some("--"), Some("--exec"), Some("-e"), None] {
            let mut args = vec!["--distribution=Debian".to_owned(), "--user=guest".to_owned()];
            if let Some(marker) = marker {
                args.push(marker.to_owned());
            }
            args.extend(
                ["zsh", "--cd", "/guest-argument", "--cd=/another", "-c", "printf '%s' x"]
                    .map(String::from),
            );
            let mut expected = vec!["--cd".to_owned(), "\"/new directory\"".to_owned()];
            expected.extend(args.clone());
            assert_eq!(super::wsl_args_at("wsl.exe", &args, "/new directory"), Some(expected));
        }
    }

    #[test]
    fn wsl_duplicate_directory_preserves_shell_type_and_option_values() {
        for shell_type in [vec!["--shell-type", "login"], vec!["--shell-type=login"]] {
            let args: Vec<_> = [vec!["--system"], shell_type, vec!["--cd", "/old"]]
                .concat()
                .into_iter()
                .map(String::from)
                .collect();
            let mut expected = vec!["--cd".to_owned(), "/new".to_owned()];
            expected.extend_from_slice(&args[..args.len() - 2]);
            assert_eq!(super::wsl_args_at("wsl.exe", &args, "/new"), Some(expected));
        }
        let args = ["--user", "--cd", "--exec", "zsh"].map(String::from);
        assert_eq!(
            super::wsl_args_at("wsl.exe", &args, "/new").unwrap(),
            ["--cd", "/new", "--user", "--cd", "--exec", "zsh"]
        );
    }

    #[test]
    fn wsl_duplicate_directory_rejects_invalid_inputs_without_changing_launch() {
        for cwd in ["relative", "", r"D:\project", "/tmp/\nproject", "/tmp/project\r", "\n/tmp"] {
            assert!(super::wsl_args_at("wsl.exe", &[], cwd).is_none(), "{cwd:?}");
        }
        for args in [["--cd"], ["-d"], ["--user"], ["--shell-type"]] {
            assert!(super::wsl_args_at("wsl.exe", &args.map(String::from), "/tmp").is_none());
        }
        assert!(super::wsl_args_at("bash.exe", &[], "/tmp").is_none());
    }

    #[test]
    fn wsl_home_marker_yields_to_an_injected_directory() {
        let args = owned(&["~", "-d", "Ubuntu"]);
        assert_eq!(
            super::wsl_args_at("wsl.exe", &args, "/srv").unwrap(),
            ["--cd", "/srv", "-d", "Ubuntu"]
        );
        // An inherited host directory replaces `~` too, and a `--cd` after it.
        assert_eq!(super::wsl_args_in_host_directory("wsl.exe", &args).unwrap(), ["-d", "Ubuntu"]);
        let later = owned(&["~", "-d", "Ubuntu", "--cd", "/x"]);
        assert_eq!(super::wsl_args_in_host_directory("wsl.exe", &later).unwrap(), ["-d", "Ubuntu"]);
    }

    #[test]
    fn spawn_shell_pins_wsl_and_keeps_other_pty_defaults_on_the_engine_path() {
        use pebrel_terminal::tty::Shell;
        let shell = |program: &str, args: &[&str]| Shell::new(program.to_owned(), owned(args));
        let spawned = |effective: Option<Shell>, snapshot: Option<Shell>| {
            super::spawn_shell(effective, snapshot.as_ref(), Some("Ubuntu"))
                .map(|shell| shell.args().to_vec())
        };
        // A configured bare `wsl` and a PTY-default `wsl` both spawn pinned.
        let bare = shell("wsl.exe", &[]);
        assert_eq!(spawned(Some(bare.clone()), None), Some(owned(&["-d", "Ubuntu"])));
        assert_eq!(spawned(None, Some(bare)), Some(owned(&["-d", "Ubuntu"])));
        // A PowerShell PTY default stays on the engine path; a configured one is kept.
        assert_eq!(spawned(None, Some(shell("pwsh.exe", &[]))), None);
        assert_eq!(spawned(Some(shell("pwsh.exe", &["-NoLogo"])), None), Some(owned(&["-NoLogo"])));
    }

    #[test]
    fn management_commands_keep_their_original_argv_and_never_select_a_guest() {
        for args in [
            &["--shutdown"][..],
            &["--list", "--verbose"],
            &["-d", "Dev", "-l"],
            &["--terminate", "Other"],
            &["--status"],
            &["--execute", "zsh", "--cd", "/guest-argument"],
        ] {
            let args = owned(args);
            assert!(super::wsl_launch("wsl.exe", &args).is_none(), "{args:?}");
            assert_eq!(super::wsl_args_pinned("wsl", &args, "Default").unwrap(), args);
            assert!(super::wsl_args_at("wsl", &args, "/work").is_none());
        }
        let guest = owned(&["--exec", "printf", "--shutdown"]);
        assert_eq!(
            super::wsl_args_pinned("wsl", &guest, "Default").unwrap(),
            ["-d", "Default", "--exec", "printf", "--shutdown"]
        );
    }

    #[test]
    fn legacy_distribution_guid_stays_first_when_a_guest_directory_is_set() {
        let id = "{e63d9aa1-1234-4fac-8cdb-0123456789ab}";
        for id in [id, &id[1..id.len() - 1]] {
            let args = owned(&[id, "~", "-u", "alice", "pwd"]);
            assert_eq!(super::wsl_args_pinned("wsl", &args, "Default").unwrap(), args);
            assert_eq!(
                super::wsl_args_at("wsl", &args, "/work").unwrap(),
                [id, "--cd", "/work", "-u", "alice", "pwd"]
            );
        }
    }

    #[test]
    fn spawn_snapshot_pins_bare_wsl_launches_only() {
        let pin =
            |args: &[&str]| super::wsl_args_pinned("wsl.exe", &owned(args), "Ubuntu").unwrap();
        let spawn = |args: &[&str]| {
            super::wsl_launch("wsl", &owned(args))
                .and_then(|options| options.spawn_distro(|| Some("Ubuntu".into())))
        };
        assert_eq!(pin(&[]), ["-d", "Ubuntu"]);
        assert_eq!(pin(&["~", "-u", "dev"]), ["~", "-d", "Ubuntu", "-u", "dev"]);
        assert_eq!(spawn(&[]).as_deref(), Some("Ubuntu"));
        assert_eq!(spawn(&["-e", "zsh"]).as_deref(), Some("Ubuntu"));
        // Every selector spelling is kept and enters its own distribution, or an unknown one.
        for (selected, distro) in [
            (&["-d", "Debian"][..], Some("Debian")),
            (&["--distribution=Debian"], Some("Debian")),
            (&["--distribution-id", "{0000}"], None),
            (&["--distribution-id={0000}"], None),
            (&["--system"], None),
            (&["-d", ""], None),
        ] {
            assert_eq!(pin(selected), selected);
            assert_eq!(spawn(selected).as_deref(), distro, "{selected:?}");
        }
        // A guest command's `-d` is not a WSL selection.
        assert_eq!(pin(&["-e", "tool", "-d", "x"]), ["-d", "Ubuntu", "-e", "tool", "-d", "x"]);
        assert!(super::wsl_args_pinned("pwsh.exe", &[], "Ubuntu").is_none());
    }

    /// Identity comes from WSL's own option region only, in every accepted spelling:
    /// (arguments, distribution, user, chooses a directory, guest command); which
    /// distribution each selector enters is `spawn_snapshot_pins_bare_wsl_launches_only`.
    #[test]
    fn wsl_identity_reads_only_the_option_region() {
        type Case<'a> = (&'a [&'a str], Option<&'a str>, Option<&'a str>, bool, Option<&'a str>);
        let cases: &[Case] = &[
            (&[], None, None, false, None),
            (&["--distribution=Debian"], Some("Debian"), None, false, None),
            (&["--parent-console", "42", "-d", "Dev"], Some("Dev"), None, false, None),
            (&["~", "-u", "dev", "-d", "Debian"], Some("Debian"), Some("dev"), true, None),
            (&["--cd", "/x", "--shell-type=login", "--user=dev"], None, Some("dev"), true, None),
            (&["--system"], None, None, false, None),
            (&["--distribution-id={0000}"], None, None, false, None),
            (&["-e", "zsh", "-l"], None, None, false, Some("zsh")),
            (
                &["--", "tool", "-d", "x", "-u", "root", "--cd", "/y"],
                None,
                None,
                false,
                Some("tool"),
            ),
            (&["--exec", "fish"], None, None, false, Some("fish")),
            (&["-d", "Ubuntu", "htop", "-d", "1"], Some("Ubuntu"), None, false, Some("htop")),
        ];
        for &(args, distro, user, directory, command) in cases {
            let args = owned(args);
            let options = super::wsl_launch("wsl", &args).unwrap();
            assert_eq!(
                (
                    super::wsl_launch_distro("wsl", &args),
                    options.user,
                    options.chooses_directory,
                    options.command
                ),
                (distro, user, directory, command),
                "{args:?}"
            );
        }
        for args in [&["--user"][..], &["-d", ""], &["--exec"]] {
            assert!(super::wsl_launch("wsl", &owned(args)).is_none(), "{args:?}");
        }
        // One detector: an unquoted path with spaces is WSL for every WSL rule.
        let spaced = r"C:\Program Files\WSL\wsl.exe";
        assert_eq!(
            super::wsl_spawn_distro(spaced, &owned(&["-d", "Debian"])).as_deref(),
            Some("Debian")
        );
        assert!(!wsl_cwd_report_env(spaced, None, None).is_empty());
        assert!(super::wsl_launch("pwsh.exe", &owned(&["-d", "Debian"])).is_none());
        assert!(wsl_cwd_report_env("pwsh.exe", None, Some(r"C:\x")).is_empty());
        assert!(is_zsh_program("/usr/bin/zsh") && is_zsh_program("zsh-5.9"));
        assert!(!is_zsh_program("") && !is_zsh_program("/usr/bin/fish"));
    }

    #[test]
    fn only_wsl_automount_paths_can_become_host_directories() {
        for guest in ["/", "/home", "/etc", "/mnt/double"] {
            let located = super::WslCwd { distro: "Debian".to_owned(), guest: guest.to_owned() };
            assert_eq!(
                super::wsl_mounted_host_cwd(&located),
                None,
                "{guest} 不能被解释为 Windows 当前盘"
            );
        }
    }

    /// UNC 形式必须是 `\\wsl.localhost\<发行版>\…`：旧壳原来拼的 `\\wsl$\` 是
    /// WSL 早期形式，新版 Windows 只保证 `wsl.localhost` 这个名字。
    #[test]
    fn wsl_unc_path_uses_the_localhost_form_with_backslashes() {
        assert_eq!(
            super::wsl_unc_path("Debian", "/home/hello/src"),
            std::path::PathBuf::from(r"\\wsl.localhost\Debian\home\hello\src")
        );
        assert_eq!(
            super::wsl_unc_path("Ubuntu-24.04", "/"),
            std::path::PathBuf::from(r"\\wsl.localhost\Ubuntu-24.04\")
        );
    }

    fn detected(id: &str, program: &str, args: &[&str]) -> super::DetectedShell {
        super::DetectedShell {
            name: id.to_owned(),
            id: id.to_owned(),
            program: program.to_owned(),
            args: args.iter().map(|arg| (*arg).to_owned()).collect(),
        }
    }

    #[test]
    fn shell_short_tags_read_like_what_people_call_them() {
        use super::shell_short_tag;
        // 两条管道各自的形态都要认：settings id 与菜单显示名。
        assert_eq!(shell_short_tag("wsl:Ubuntu-24.04"), "ubuntu-24.04");
        assert_eq!(shell_short_tag("WSL · Debian"), "debian");
        assert_eq!(shell_short_tag("PowerShell 7"), "pwsh");
        assert_eq!(shell_short_tag("pwsh"), "pwsh");
        assert_eq!(shell_short_tag("Windows PowerShell"), "ps");
        assert_eq!(shell_short_tag("Git Bash"), "bash");
        assert_eq!(shell_short_tag("Nushell"), "nu");
        assert_eq!(shell_short_tag("CMD"), "cmd");
    }

    /// 同一台 shell 的 settings id 与菜单显示名必须给出同一个短标。
    /// 回归锁：`powershell`(id) 曾标成 `pwsh` 而「Windows PowerShell」(名)
    /// 标成 `powershell`——同一台机器因为 tab 的启动方式不同挂了两个词，
    /// 而其中一个还不是缩写。
    #[test]
    fn shell_short_tags_agree_across_id_and_display_name() {
        use super::{display_name_for_id, shell_short_tag};
        for id in ["pwsh", "powershell", "cmd", "bash", "nu", "wsl:Ubuntu"] {
            assert_eq!(
                shell_short_tag(id),
                shell_short_tag(&display_name_for_id(id)),
                "id `{id}` 与它的显示名短标不一致"
            );
        }
        // 两个 PowerShell 仍然分得开。
        assert_ne!(shell_short_tag("powershell"), shell_short_tag("pwsh"));
    }

    use super::*;

    fn owned(args: &[&str]) -> Vec<String> {
        args.iter().map(|arg| (*arg).to_owned()).collect()
    }

    #[test]
    fn shell_integration_is_selected_by_stable_shell_id() {
        assert_eq!(
            detected("powershell", "powershell.exe", &[]).integration(),
            ShellIntegration::PowerShell
        );
        assert_eq!(detected("pwsh", "pwsh.exe", &[]).integration(), ShellIntegration::PowerShell);
        assert_eq!(detected("bash", "bash.exe", &[]).integration(), ShellIntegration::Bash);
        assert_eq!(detected("nu", "nu.exe", &[]).integration(), ShellIntegration::NativeOsc133);
        assert_eq!(detected("cmd", "cmd.exe", &[]).integration(), ShellIntegration::Unsupported);
        // WSL 交还给来宾默认 shell，不能按宿主侧偏好强制改成 Bash。
        assert_eq!(
            detected("wsl:Ubuntu", "wsl.exe", &[]).integration(),
            ShellIntegration::WslDefault
        );
        assert_eq!(detected("wsl", "wsl.exe", &[]).integration(), ShellIntegration::WslDefault);
    }

    /// `wsl.exe -d <发行版>` 自己读取来宾 `/etc/passwd`；追加 `--exec bash`
    /// 会让 `chsh` 失效，这是 1.1.0 的实际回归。
    #[cfg(windows)]
    #[test]
    fn wsl_shells_preserve_the_guest_default_shell() {
        let launched = detected("wsl:Ubuntu", "wsl.exe", &["-d", "Ubuntu"]).shell();
        assert_eq!(launched.program(), "wsl.exe");
        assert_eq!(launched.args(), &["-d".to_owned(), "Ubuntu".to_owned()]);
    }

    #[test]
    fn wsl_cwd_report_preserves_the_refreshed_wslenv() {
        let additions = wsl_cwd_report_env("wsl.exe", Some("FRESH_REGISTRY_VALUE/u"), None);
        let additions: std::collections::HashMap<_, _> = additions.into_iter().collect();

        assert_eq!(
            additions.get("WSLENV").map(String::as_str),
            Some("FRESH_REGISTRY_VALUE/u:PROMPT_COMMAND")
        );
        let prompt_command = additions.get("PROMPT_COMMAND").expect("WSL prompt integration");
        assert!(prompt_command.contains("]133;D;%s"));
        assert!(prompt_command.contains("]1337;CurrentDir=%s"));
        assert!(prompt_command.contains("]133;A"));
        assert!(!prompt_command.contains('\r'));
        assert!(!additions.contains_key("ZDOTDIR"), "zsh takeover is opt-in per spawn");
    }

    #[test]
    fn wsl_zsh_takeover_travels_through_wslenv_and_never_reaches_guest_helpers() {
        let dir = r"C:\Users\guest\AppData\Roaming\Pebrel\shell-integration\wsl-zsh";
        let additions: std::collections::HashMap<_, _> =
            wsl_cwd_report_env("wsl.exe", Some("KEEP/u"), Some(dir)).into_iter().collect();
        assert_eq!(additions.get("ZDOTDIR").map(String::as_str), Some(dir));
        assert_eq!(additions.get("NEBULA_ZSH_INTEGRATION").map(String::as_str), Some(dir));
        assert_eq!(
            additions.get("WSLENV").map(String::as_str),
            Some("KEEP/u:PROMPT_COMMAND:ZDOTDIR/pu:NEBULA_ZSH_INTEGRATION/pu")
        );
        // `wsl.exe --exec` helpers never run the bootstrap that undoes the takeover.
        let mut helper = additions.clone();
        strip_wsl_zsh_takeover(&mut helper);
        assert!(!helper.contains_key("ZDOTDIR") && !helper.contains_key("NEBULA_ZSH_INTEGRATION"));
        assert_eq!(helper.get("WSLENV").map(String::as_str), Some("KEEP/u:PROMPT_COMMAND"));
        // A ZDOTDIR the takeover did not set, and the user's forwarded one, stay.
        let mut own = std::collections::HashMap::from([
            ("ZDOTDIR".to_owned(), "/home/me/.config/zsh".to_owned()),
            ("WSLENV".to_owned(), "ZDOTDIR/p".to_owned()),
        ]);
        let untouched = own.clone();
        strip_wsl_zsh_takeover(&mut own);
        assert_eq!(own, untouched);
    }

    #[test]
    fn wsl_prompt_command_executes_repeatedly_without_checkout_carriage_returns() {
        use std::io::Write;
        use std::process::{Command, Stdio};

        let environment = wsl_cwd_report_env("wsl.exe", Some("PROMPT_COMMAND:KEEP/u"), None);
        assert_eq!(environment[1].1, "PROMPT_COMMAND:KEEP/u");
        let prompt = &environment[0].1;
        let bash = std::env::var_os("PEBREL_BASH").unwrap_or_else(|| {
            [r"C:\Program Files\Git\bin\bash.exe", r"C:\Program Files (x86)\Git\bin\bash.exe"]
                .into_iter()
                .find(|path| std::path::Path::new(path).is_file())
                .unwrap_or("bash")
                .into()
        });
        let run = |prompt: &str, user_function: &str| {
            let user_check =
                if user_function.is_empty() { "" } else { "ssh; test $? = 42 || exit 97" };
            let mut child = Command::new(&bash)
                .args(["--noprofile", "--norc", "-s"])
                .env("BASH_ENV", "/dev/null")
                .env("PROMPT_COMMAND", prompt)
                .env_remove("__pebrel_shell_token")
                // A bash guest must drop the zsh-only bootstrap variables.
                .env("ZDOTDIR", "/mnt/c/pebrel/wsl-zsh")
                .env("NEBULA_ZSH_INTEGRATION", "/mnt/c/pebrel/wsl-zsh")
                .env("WSLENV", "KEEP/u:ZDOTDIR/pu:NEBULA_ZSH_INTEGRATION/pu")
                .stdin(Stdio::piped())
                .stdout(Stdio::piped())
                .stderr(Stdio::piped())
                .spawn()
                .expect("Bash is required for the shell injection regression");
            let script = format!(
                r#"{user_function}
(exit 7); eval "$PROMPT_COMMAND" || exit 91
typeset -f __pebrel_connection >/dev/null || exit 92
test -z "${{ZDOTDIR+x}}${{NEBULA_ZSH_INTEGRATION+x}}" && test "$WSLENV" = KEEP/u || exit 98
typeset -f ssh >/dev/null || exit 93
token=$__pebrel_shell_token
test -n "$token" || exit 94
(exit 23); eval "$PROMPT_COMMAND" || exit 95
test "$token" = "$__pebrel_shell_token" || exit 96
{user_check}
"#
            );
            child.stdin.take().unwrap().write_all(script.as_bytes()).unwrap();
            child.wait_with_output().unwrap()
        };
        // Git Bash accepts CRLF in eval; Unix Bash (including WSL) rejects it.
        // Run the failing control on Unix and the fixed payload on every host.
        #[cfg(unix)]
        {
            let broken = prompt.replace(
                pebrel_terminal::tty::connection_shell(),
                &pebrel_terminal::tty::connection_shell().replace('\n', "\r\n"),
            );
            let output = run(&broken, "");
            assert!(!output.status.success(), "CRLF must reproduce the original parse failure");
            assert!(String::from_utf8_lossy(&output.stderr).contains("syntax error"));
        }

        for user_function in ["", "ssh() { return 42; }"] {
            let output = run(prompt, user_function);
            assert!(output.status.success(), "{}", String::from_utf8_lossy(&output.stderr));
            assert!(output.stderr.is_empty(), "{}", String::from_utf8_lossy(&output.stderr));
            let stdout = String::from_utf8(output.stdout).unwrap();
            for marker in
                ["\x1b]133;D;7\x07", "\x1b]133;D;23\x07", "\x1b]1337;CurrentDir=", "\x1b]133;A\x07"]
            {
                assert_eq!(
                    stdout.matches(marker).count(),
                    if marker.contains("D;") { 1 } else { 2 }
                );
            }
        }
    }

    #[test]
    fn native_and_unsupported_shells_keep_their_program_and_completion_args() {
        for source in [
            detected("nu", "nu.exe", &["--config", "custom.nu"]),
            detected("cmd", "cmd.exe", &["/Q"]),
            detected("other", "other.exe", &["--interactive"]),
        ] {
            let launched = source.shell();
            assert_eq!(launched.program(), source.program);
            assert_eq!(launched.args(), source.args);
        }
    }

    #[cfg(windows)]
    #[test]
    fn menu_powershell_loads_nebula_without_disabling_the_user_profile() {
        let launched = detected("pwsh", "pwsh.exe", &["-NoLogo"]).shell();

        assert_eq!(launched.program(), "pwsh.exe");
        assert_eq!(launched.args().first().map(String::as_str), Some("-NoLogo"));
        assert!(launched.args().iter().any(|arg| arg == "-Command"));
        assert!(!launched.args().iter().any(|arg| arg.eq_ignore_ascii_case("-NoProfile")));
    }

    /// The process snapshot is what production callers pay for: one scan until
    /// a picker explicitly asks for fresh results.
    #[test]
    fn detection_is_cached_until_an_explicit_refresh() {
        detection_probe::start();
        refresh_detection();
        let first = detect_shells();
        let second = detect_shells();
        assert_eq!(first, second);
        assert_eq!(
            detection_probe::stop(),
            1,
            "repeated detect_shells calls must reuse the process snapshot"
        );

        detection_probe::start();
        refresh_detection();
        assert_eq!(detect_shells(), first);
        assert_eq!(detection_probe::stop(), 1, "refresh must re-run discovery once");
    }

    #[test]
    fn shell_lookup_skips_stale_paths_and_refreshes_only_on_a_miss() {
        let executable = std::env::current_exe().unwrap();
        let missing = executable.join("removed-shell");
        let stale = detected("old", &missing.to_string_lossy(), &[]);
        let valid = detected("new", &executable.to_string_lossy(), &[]);
        assert!(find_id(vec![stale], "old").is_none());
        assert_eq!(find_id(vec![valid.clone()], "NEW"), Some(valid));
        assert!(find_id(vec![detected("cmd", "cmd.exe", &[])], "cmd").is_some());

        detect_shells();
        detection_probe::start();
        assert!(resolve_id("  ").is_none());
        assert!(resolve_id("no-such-shell-is-installed").is_none());
        assert_eq!(detection_probe::stop(), 1);
    }

    /// The cache must not turn an unknown explicit id into the default shell.
    #[test]
    fn resolve_id_keeps_unknown_ids_unresolved() {
        assert_eq!(resolve_id("no-such-shell-is-installed"), None);
        assert_eq!(resolve_id("  "), None);
        // An unregistered WSL distro is still unknown here; `resolve_shell_id`
        // may synthesize a `wsl.exe -d` launch, but `resolve_id` must not.
        assert_eq!(resolve_id("wsl:definitely-not-registered"), None);
    }

    #[test]
    fn resolve_rejects_pty_integrated_ids() {
        // Only Windows owns the legacy PowerShell/Git Bash bootstrap. Unix
        // must resolve an explicit `shell=bash` instead of silently launching
        // the login shell.
        if crate::platform::shell::uses_legacy_pty_bootstrap("bash") {
            assert_eq!(resolve_id("powershell"), None);
            assert_eq!(resolve_id("bash"), None);
        } else if std::path::Path::new("/bin/bash").is_file()
            || std::path::Path::new("/usr/bin/bash").is_file()
        {
            assert_eq!(resolve_id("bash").as_ref().map(|shell| shell.id.as_str()), Some("bash"));
        }
        assert_eq!(resolve_id(""), None);
    }

    #[test]
    fn powershell_seven_is_not_the_windows_powershell_integration() {
        let legacy = cfg!(windows);
        assert_eq!(is_pty_integrated_id("powershell"), legacy);
        assert_eq!(is_pty_integrated_id("bash"), legacy);
        assert!(!is_pty_integrated_id("pwsh"));
        assert!(!is_pty_integrated_id("cmd"));
        assert!(!is_pty_integrated_id("nu"));
        assert!(!is_pty_integrated_id("wsl:Ubuntu"));
    }

    #[test]
    fn imported_profile_shell_keys_reuse_brand_assets() {
        let profile_key = "profile:pwsh|pwsh-1234";
        assert_eq!(icon_for_id(profile_key), icon_for_id("pwsh"));
        assert_eq!(shell_artwork(profile_key), shell_artwork("pwsh"));
    }

    /// 回归锁：没有品牌贴图的 shell 必须共用同一个字形码位。下拉把它们排在同
    /// 一槽位、同一字号；混用不同 Nerd 码位时墨迹大小差很多（dev-terminal
    /// 约 0.7 em，codicon 约 0.9），看起来就是「有的图标大、有的小」。
    #[test]
    fn fallback_shell_marks_share_one_glyph_so_they_render_at_one_size() {
        let expected = icon_for_id("zsh");
        for id in ["zsh", "sh", "dash", "csh", "ksh", "tcsh", "fish", "nu", "unknown-shell"] {
            assert_eq!(icon_for_id(id), expected, "`{id}` 的回落字形必须与其它 shell 一致");
        }
        // 有品牌贴图的仍然保留各自的字形：贴图取不到时（导入的 profile 家族）
        // 也不该和 POSIX shell 混成同一个印记。
        assert_ne!(icon_for_id("pwsh"), expected);
        assert_ne!(icon_for_id("cmd"), expected);
    }

    #[cfg(windows)]
    #[test]
    fn windows_detection_finds_the_builtins() {
        let shells = detect_shells();
        // Every Windows box has Windows PowerShell and CMD.
        assert!(shells.iter().any(|s| s.id == "powershell"));
        assert!(shells.iter().any(|s| s.id == "cmd"));
        // Ids are unique — the settings roundtrip depends on it.
        let mut ids: Vec<_> = shells.iter().map(|s| s.id.clone()).collect();
        ids.sort();
        ids.dedup();
        assert_eq!(ids.len(), shells.len());
    }
}
