//! Duplicate launch identity and location without sharing a live session.

use std::path::PathBuf;

use gpui::{Context, Window};

use super::{NebulaWorkspace, WorkspaceTab, new_tab_insert_index};
use crate::session::{LaunchSession, TabSession};

pub(super) fn inherit_guest_directory(launch: &mut LaunchSession, cwd: &str) -> bool {
    let literal = matches!(launch, LaunchSession::Command { .. });
    update_wsl_args(launch, |program, args| {
        if literal && cwd.starts_with('/') {
            crate::shell_detect::wsl_literal_args_in_directory(program, args, cwd)
        } else {
            crate::shell_detect::wsl_args_at(program, args, cwd)
        }
    })
}

/// Pin the spawn-time distribution so a bare `wsl` copy cannot follow a later
/// default change into another guest.
fn pin_distribution(launch: &mut LaunchSession, distro: &str) {
    update_wsl_args(launch, |program, args| {
        crate::shell_detect::wsl_args_pinned(program, args, distro)
    });
}

fn update_wsl_args(
    launch: &mut LaunchSession,
    update: impl FnOnce(&str, &[String]) -> Option<Vec<String>>,
) -> bool {
    let (program, args) = match launch {
        LaunchSession::Shell { program, args, .. } => (program, args),
        LaunchSession::Command { program, args, .. }
            if crate::platform::launch_directory::is_wsl_program(program) =>
        {
            (program, args)
        },
        LaunchSession::Profile { command, args, .. } => (command, args),
        _ => return false,
    };
    let Some(updated) = update(program, args) else {
        return false;
    };
    *args = updated;
    true
}

fn wsl_program_args(launch: &LaunchSession) -> Option<(&str, &[String])> {
    match launch {
        LaunchSession::Command { program, args, .. }
            if crate::platform::launch_directory::is_wsl_program(program) =>
        {
            Some((program, args))
        },
        LaunchSession::Shell { program, args, .. }
        | LaunchSession::Profile { command: program, args, .. }
            if crate::shell_detect::is_wsl_launcher(program) =>
        {
            Some((program, args))
        },
        _ => None,
    }
}

/// How a copy relates to the pane it starts from.
#[derive(Clone, Copy, Debug)]
pub(super) enum CopyKind {
    /// A WSL pane is duplicated into its own guest, even without a reported guest
    /// cwd (fish, or before the first prompt); other panes open the current
    /// default shell in the host cwd.
    Split,
    /// A duplicate (or fork) of a tab's identity, which may differ from the
    /// pane's. A bare WSL identity is pinned to the pane's spawn-time distribution.
    Duplicate,
    /// A new default-shell tab; a target that chooses its own directory keeps it,
    /// as a profile `cwd` does for host shells.
    NewTab,
}

/// The guest a WSL pane runs in: its spawn-time distribution and explicit user.
#[derive(Clone, Copy, Debug)]
pub(super) struct FocusedGuest<'a> {
    pub distro: &'a str,
    pub user: Option<&'a str>,
}

/// The pane a copy starts from.
pub(super) struct PaneOrigin<'a> {
    pub guest: Option<FocusedGuest<'a>>,
    pub cwd: &'a str,
    /// The pane's directory as a host launch may use it.
    pub host_cwd: Option<PathBuf>,
}

impl<'a> PaneOrigin<'a> {
    /// A WSL guest path maps to the host only from `/mnt/<drive>` (Windows
    /// resolves `/` against the current drive, and a UNC probe would block the
    /// UI thread).
    pub(super) fn of(view: &'a crate::gpui_shell::terminal::view::TerminalView) -> Self {
        let context = view.exec_context.as_ref();
        let is_wsl = context.is_some_and(|context| context.wsl_distribution().is_some());
        let host_cwd = match crate::shell_detect::wsl_guest_cwd(&view.cwd).filter(|_| is_wsl) {
            Some(guest) => {
                crate::shell_detect::wsl_mounted_host_cwd(&crate::shell_detect::WslCwd {
                    distro: String::new(),
                    guest: guest.to_owned(),
                })
            },
            None => view.local_cwd(),
        };
        let guest = context.and_then(|context| {
            Some(FocusedGuest { distro: context.wsl_distribution()??, user: context.wsl_user() })
        });
        Self { guest, cwd: &view.cwd, host_cwd }
    }
}

fn ssh_split_launch(
    destination: &str,
    remote_cwd: Option<String>,
    remote_browser_path: Option<&str>,
) -> crate::gpui_shell::terminal::view::TerminalLaunch {
    let cwd = remote_cwd
        .filter(|dir| !dir.trim().is_empty())
        .or_else(|| remote_browser_path.filter(|dir| !dir.trim().is_empty()).map(str::to_owned));
    crate::gpui_shell::terminal::view::TerminalLaunch::Ssh {
        destination: destination.to_owned(),
        cwd,
        resume_target: None,
    }
}

pub(super) fn split_launch(
    view: &crate::gpui_shell::terminal::view::TerminalView,
    remote_browser: &super::remote_files::RemoteBrowser,
    pane_id: u64,
    cx: &gpui::App,
) -> crate::gpui_shell::terminal::view::TerminalLaunch {
    if let Some(destination) = &view.ssh_destination {
        return ssh_split_launch(
            destination,
            view.remote_cwd(),
            remote_browser.path_for(pane_id, destination),
        );
    }
    let (launch, cwd) =
        copy_launch(view.session_launch.clone(), CopyKind::Split, PaneOrigin::of(view));
    let launch = match launch {
        LaunchSession::Default => super::shell_launch::configured_at(cx, cwd.as_deref()),
        launch => launch,
    };
    NebulaWorkspace::terminal_launch_from_session(&launch, cwd)
}

/// The guest cwd travels through `--cd` only when the copy enters the origin
/// pane's guest as the same user; otherwise the copy gets the host directory.
pub(super) fn copy_launch(
    mut launch: LaunchSession,
    kind: CopyKind,
    origin: PaneOrigin<'_>,
) -> (LaunchSession, Option<PathBuf>) {
    let mut focused = origin.guest;
    match kind {
        CopyKind::Split
            if wsl_program_args(&launch).is_none()
                && !matches!(launch, LaunchSession::Profile { .. }) =>
        {
            return (LaunchSession::Default, origin.host_cwd);
        },
        CopyKind::Split | CopyKind::Duplicate => {
            if let Some(focused) = focused {
                pin_distribution(&mut launch, focused.distro);
            }
        },
        CopyKind::NewTab => {
            let own_directory = matches!(&launch, LaunchSession::Profile { cwd: Some(_), .. })
                || wsl_program_args(&launch)
                    .and_then(|(program, args)| crate::shell_detect::wsl_launch(program, args))
                    .is_some_and(|options| options.chooses_directory);
            focused = focused.filter(|_| !own_directory);
        },
    }
    if matches!(kind, CopyKind::Split) && wsl_program_args(&launch).is_none() {
        // A running local profile splits in its current pane directory, while
        // retaining its launch-time environment and stable profile identity.
        if let LaunchSession::Profile { cwd, .. } = &mut launch {
            *cwd = None;
        }
    }
    let same_guest =
        wsl_program_args(&launch).zip(focused).is_some_and(|((program, args), focused)| {
            crate::shell_detect::wsl_spawn_distro(program, args)
                .is_some_and(|distro| distro.eq_ignore_ascii_case(focused.distro))
                && crate::shell_detect::wsl_launch_user(program, args) == focused.user
        });
    if same_guest && inherit_guest_directory(&mut launch, origin.cwd) {
        return (launch, None);
    }
    (launch, origin.host_cwd)
}

impl NebulaWorkspace {
    /// New-tab identity from the focused pane; see [`PaneOrigin::of`].
    pub(super) fn new_tab_from_focused(&self, cx: &gpui::App) -> (LaunchSession, Option<PathBuf>) {
        let launch = super::shell_launch::configured_local_launch(cx);
        let Some(view) = self.tabs.get(self.active).and_then(super::WorkspaceTab::focused_view)
        else {
            return (launch, None);
        };
        copy_launch(launch, CopyKind::NewTab, PaneOrigin::of(view.read(cx)))
    }

    pub(super) fn duplicate_tab(&mut self, ix: usize, window: &mut Window, cx: &mut Context<Self>) {
        let Some(WorkspaceTab::Terminal { panes, tree, focused, .. }) = self.tabs.get(ix) else {
            return;
        };
        let meta = self.meta(ix);
        let layout = crate::gpui_shell::session_restore::layout_from_tree(tree, &|id| {
            let pane = panes.iter().find(|pane| pane.id == id).expect("split leaf owns a pane");
            let view = pane.view.read(cx);
            let mut launch = view.session_launch.clone();
            // 完整布局逐 pane 固定已运行的发行版；目录转换仍由恢复入口负责。
            if let Some(distro) = view.wsl_distro() {
                pin_distribution(&mut launch, distro);
            }
            let cwd = if let Some(destination) = &view.ssh_destination {
                launch = LaunchSession::Ssh { host: destination.clone() };
                view.remote_cwd()
                    .or_else(|| {
                        self.remote_browser.path_for(id, destination).map(ToOwned::to_owned)
                    })
                    .unwrap_or_default()
            } else {
                // The current pane directory takes precedence over a profile's startup directory.
                if let LaunchSession::Profile { cwd, .. } = &mut launch {
                    *cwd = None;
                }
                view.cwd.clone()
            };
            crate::gpui_shell::session_restore::PaneSnapshot {
                cwd,
                agent: None,
                launch: Some(launch),
                custom_name: pane.custom_name.clone(),
                tmux: None,
                restored_label: None,
            }
        });
        let duplicate = TabSession {
            cwd: String::new(),
            custom_name: meta.custom_name,
            color: meta.color,
            launch: meta.launch,
            active_pane: tree.leaves().iter().position(|id| id == focused).unwrap_or(0),
            layout: Some(layout),
            sidebar_divider: false,
        };
        if self.settings_open {
            self.leave_settings(window, cx);
        }
        let position = pebrel_settings::RuntimeSettings::load().new_tab_position;
        let at = new_tab_insert_index(position, self.active, self.tabs.len());
        if self.restore_tab_at(&duplicate, false, at, window, cx) {
            self.active = at;
            self.reveal_active_tab(cx);
            self.focus_active(window, cx);
            self.sync_side_panel_to_active(true, cx);
        }
        cx.notify();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn explicit_command_kind_and_literal_arguments_survive_copy_and_restore() {
        let directory = tempfile::tempdir().unwrap();
        let original = LaunchSession::Command {
            name: "program".into(),
            program: "program.exe".into(),
            args: vec!["two words".into(), "".into(), "a\\\"b".into()],
        };
        let serialized = serde_json::to_vec(&original).unwrap();
        let decoded: LaunchSession = serde_json::from_slice(&serialized).unwrap();
        assert_eq!(decoded, original);
        let (copied, cwd) = copy_launch(
            decoded,
            CopyKind::Duplicate,
            PaneOrigin {
                guest: None,
                cwd: directory.path().to_str().unwrap(),
                host_cwd: Some(directory.path().into()),
            },
        );
        assert_eq!(copied, original);
        let crate::gpui_shell::terminal::view::TerminalLaunch::Command { shell, cwd, .. } =
            NebulaWorkspace::terminal_launch_from_session(&copied, cwd)
        else {
            panic!("literal command became a raw shell launch")
        };
        assert_eq!(shell.args(), &["two words", "", "a\\\"b"]);
        assert_eq!(cwd.as_deref(), Some(directory.path()));
        let old: LaunchSession = serde_json::from_str(
            r#"{"kind":"shell","name":"old","program":"shell","args":["raw fragment"]}"#,
        )
        .unwrap();
        assert!(matches!(old, LaunchSession::Shell { .. }));
    }

    #[test]
    fn literal_wsl_commands_keep_guest_directory_as_one_unquoted_argument() {
        let mut launch = LaunchSession::Command {
            name: "WSL".into(),
            program: "wsl.exe".into(),
            args: ["-d", "Team Linux", "--exec", "tool", "two words"].map(String::from).to_vec(),
        };
        if crate::platform::Platform::current() != crate::platform::Platform::Windows {
            let original = launch.clone();
            assert!(!inherit_guest_directory(&mut launch, "/guest directory"));
            assert_eq!(launch, original);
            return;
        }
        assert!(inherit_guest_directory(&mut launch, "/guest directory"));
        let LaunchSession::Command { args, .. } = launch else { unreachable!() };
        assert_eq!(
            args,
            ["--cd", "/guest directory", "-d", "Team Linux", "--exec", "tool", "two words"]
        );
    }

    #[test]
    fn serial_session_restore_and_duplicate_preserve_transport_and_options() {
        let original = LaunchSession::Serial { destination: "serial:COM3,9600,7E2".into() };
        let restored: LaunchSession =
            serde_json::from_str(&serde_json::to_string(&original).unwrap()).unwrap();
        let (copied, cwd) = copy_launch(
            restored,
            CopyKind::Duplicate,
            PaneOrigin { guest: None, cwd: "", host_cwd: None },
        );
        assert_eq!(copied, original);
        assert!(matches!(NebulaWorkspace::terminal_launch_from_session(&copied, cwd),
            crate::gpui_shell::terminal::view::TerminalLaunch::Serial { destination }
                if destination == "serial:COM3,9600,7E2"));
    }

    #[test]
    fn duplicate_wsl_shell_uses_guest_directory_even_when_it_is_not_on_the_host() {
        use crate::gpui_shell::terminal::view::TerminalLaunch;

        let mut launch = LaunchSession::Shell {
            name: "Debian".into(),
            program: "wsl.exe".into(),
            args: vec!["-d".into(), "Debian".into(), "--cd".into(), "/old".into()],
        };
        assert!(inherit_guest_directory(&mut launch, "/home/guest/new project"));
        let TerminalLaunch::Local { cwd, shell: Some(shell), .. } =
            NebulaWorkspace::terminal_launch_from_session(&launch, None)
        else {
            panic!("duplicate must use a new local WSL process");
        };
        assert!(cwd.is_none(), "the guest cwd must not be passed as a host directory");
        assert_eq!(shell.program(), "wsl.exe");
        // The raw command line keeps a spaced guest path as one `--cd` value.
        assert_eq!(shell.args(), ["--cd", "\"/home/guest/new project\"", "-d", "Debian"]);
        let LaunchSession::Shell { args, .. } = launch else { panic!("shell identity lost") };
        assert_eq!(args, ["--cd", "\"/home/guest/new project\"", "-d", "Debian"]);
    }

    #[test]
    fn imported_wsl_profile_keeps_its_user_and_shell() {
        let mut launch = LaunchSession::Profile {
            name: "Debian Zsh".into(),
            command: "wsl.exe".into(),
            args: ["-d", "Debian", "-u", "guest", "--exec", "zsh", "-l"].map(String::from).to_vec(),
            cwd: None,
            shell_id: None,
            profile_id: None,
            env_snapshot: None,
        };
        assert!(inherit_guest_directory(&mut launch, "/home/guest"));
        let LaunchSession::Profile { args, .. } = launch else { panic!("profile identity lost") };
        assert_eq!(
            args,
            ["--cd", "/home/guest", "-d", "Debian", "-u", "guest", "--exec", "zsh", "-l"]
        );
    }

    #[test]
    fn invalid_guest_directory_leaves_the_original_profile_untouched() {
        let original = LaunchSession::Shell {
            name: "Debian".into(),
            program: "wsl.exe".into(),
            args: ["-d", "Debian", "--cd", "/original"].map(String::from).to_vec(),
        };
        let mut launch = original.clone();
        assert!(!inherit_guest_directory(&mut launch, "/home/guest\r"));
        assert_eq!(launch, original);
    }

    fn shell(name: &str, program: &str, args: &[&str]) -> LaunchSession {
        LaunchSession::Shell {
            name: name.into(),
            program: program.into(),
            args: args.iter().map(|arg| (*arg).to_owned()).collect(),
        }
    }

    fn wsl(distro: &str) -> LaunchSession {
        shell(&format!("wsl:{distro}"), "wsl.exe", &["-d", distro])
    }

    fn guest(distro: &str) -> Option<FocusedGuest<'_>> {
        Some(FocusedGuest { distro, user: None })
    }

    fn args(launch: &LaunchSession) -> &[String] {
        match launch {
            LaunchSession::Shell { args, .. } | LaunchSession::Profile { args, .. } => args,
            _ => &[],
        }
    }

    /// A copy never carries a guest path into another distribution, user or shell;
    /// a duplicate pins a bare identity, a new tab follows the default and keeps a
    /// directory the target chooses itself (a guest command's `--cd` is not one).
    #[test]
    fn copies_follow_the_guest_only_into_the_same_guest() {
        let host = std::path::PathBuf::from(r"D:\work");
        let root = Some(FocusedGuest { distro: "Ubuntu", user: Some("root") });
        let bare = shell("wsl", "wsl.exe", &[]);
        let pwsh = shell("pwsh", "pwsh.exe", &[]);
        let own = shell("work", "wsl.exe", &["-d", "Ubuntu", "--cd", "~/work"]);
        let tool = shell("tool", "wsl.exe", &["-d", "Ubuntu", "-e", "tool", "--cd", "/t"]);
        type Case<'a> = (LaunchSession, Option<FocusedGuest<'a>>, &'a [&'a str], bool);
        let duplicates: [Case; 5] = [
            (bare, guest("Ubuntu"), &["--cd", "/srv", "-d", "Ubuntu"], true),
            (wsl("Debian"), guest("Ubuntu"), &["-d", "Debian"], false),
            (wsl("Ubuntu"), root, &["-d", "Ubuntu"], false),
            (pwsh.clone(), guest("Ubuntu"), &[], false),
            (wsl("Ubuntu"), None, &["-d", "Ubuntu"], false),
        ];
        let new_tabs: [Case; 5] = [
            (wsl("Ubuntu"), guest("ubuntu"), &["--cd", "/srv", "-d", "Ubuntu"], true),
            (wsl("Debian"), guest("Ubuntu"), &["-d", "Debian"], false),
            (pwsh, guest("Ubuntu"), &[], false),
            (own, guest("Ubuntu"), &["-d", "Ubuntu", "--cd", "~/work"], false),
            (
                tool,
                guest("Ubuntu"),
                &["--cd", "/srv", "-d", "Ubuntu", "-e", "tool", "--cd", "/t"],
                true,
            ),
        ];
        for (kind, cases) in [(CopyKind::Duplicate, duplicates), (CopyKind::NewTab, new_tabs)] {
            for (target, guest, expected, inherits) in cases {
                let origin = PaneOrigin { guest, cwd: "/srv", host_cwd: Some(host.clone()) };
                let (launch, cwd) = copy_launch(target, kind, origin);
                assert_eq!(args(&launch), expected);
                assert_eq!(cwd.is_none(), inherits, "{expected:?}");
            }
        }
    }

    #[test]
    fn local_profile_split_follows_current_directory_and_retains_launch_overlay() {
        use crate::gpui_shell::terminal::view::TerminalLaunch;
        let initial = tempfile::tempdir().unwrap();
        let current = tempfile::tempdir().unwrap();
        let profile = crate::config::ui_config::Profile {
            name: "synthetic".into(),
            command: "/bin/sh".into(),
            args: vec![],
            cwd: Some(initial.path().into()),
            shell_id: Some("sh".into()),
            terminal_profile_id: Some("stable-synthetic".into()),
            env: crate::profile_environment::ProfileEnvironment::from_pairs([(
                "QA_VALUE".into(),
                "frozen".into(),
            )])
            .unwrap(),
        };
        let expected = profile.clone();
        let launch = crate::profile_launch::snapshot(profile);
        let (launch, cwd) = copy_launch(
            launch,
            CopyKind::Split,
            PaneOrigin {
                guest: None,
                cwd: current.path().to_str().unwrap(),
                host_cwd: Some(current.path().into()),
            },
        );
        let TerminalLaunch::Profile { profile, cwd } =
            NebulaWorkspace::terminal_launch_from_session(&launch, cwd)
        else {
            panic!("split lost profile identity")
        };
        assert_eq!(cwd.as_deref(), Some(current.path()));
        assert_eq!(profile.terminal_profile_id, expected.terminal_profile_id);
        assert_eq!(profile.env, expected.env);
        assert!(profile.cwd.is_none());
    }

    #[test]
    fn split_stays_in_the_guest_and_host_panes_keep_the_default_shell() {
        use crate::gpui_shell::terminal::view::TerminalLaunch;

        let host = std::path::PathBuf::from(r"C:\Users\dev\project");
        let split = |session, guest, cwd| {
            let origin = PaneOrigin { guest, cwd, host_cwd: Some(host.clone()) };
            let (launch, cwd) = copy_launch(session, CopyKind::Split, origin);
            match NebulaWorkspace::terminal_launch_from_session(&launch, cwd) {
                TerminalLaunch::Local { cwd, shell, .. } => (cwd, shell.map(|s| s.args().to_vec())),
                TerminalLaunch::Profile { cwd, profile } => {
                    (cwd, Some(crate::profile_launch::shell(&profile).args().to_vec()))
                },
                TerminalLaunch::Ssh { .. }
                | TerminalLaunch::Serial { .. }
                | TerminalLaunch::Command { .. } => {
                    panic!("a local split stays local")
                },
            }
        };
        let (cwd, args) = split(shell("wsl", "wsl.exe", &["~"]), guest("Ubuntu"), "/home/dev");
        assert_eq!(
            (cwd, args.unwrap()),
            (None, vec!["--cd".into(), "/home/dev".into(), "-d".into(), "Ubuntu".into()])
        );
        // fish or a split before the first prompt: the pane still reports a host cwd,
        // and the launch's own directory still wins, as at spawn.
        let (cwd, args) = split(wsl("Ubuntu"), guest("Ubuntu"), r"C:\Users\dev\project");
        assert_eq!((cwd, args.unwrap()), (Some(host.clone()), vec!["-d".into(), "Ubuntu".into()]));
        let own = shell("work", "wsl.exe", &["-d", "Ubuntu", "--cd", "~/work"]);
        assert_eq!(split(own, guest("Ubuntu"), "").1.unwrap(), ["-d", "Ubuntu", "--cd", "~/work"]);
        assert_eq!(split(shell("pwsh", "pwsh.exe", &[]), None, "/x"), (Some(host.clone()), None));
    }

    #[test]
    fn ssh_split_inherits_destination_and_remote_directory_precedence() {
        use crate::gpui_shell::terminal::view::TerminalLaunch;

        let TerminalLaunch::Ssh { destination, cwd, resume_target } =
            ssh_split_launch("ops@prod", Some("/srv/app".into()), Some("/home/ops"))
        else {
            panic!("expected SSH split launch");
        };
        assert_eq!(destination, "ops@prod");
        assert_eq!(cwd.as_deref(), Some("/srv/app"));
        assert!(resume_target.is_none());

        let TerminalLaunch::Ssh { cwd, .. } = ssh_split_launch("ops@prod", None, Some("/var/log"))
        else {
            panic!("expected SSH split launch");
        };
        assert_eq!(cwd.as_deref(), Some("/var/log"));

        let TerminalLaunch::Ssh { cwd, .. } =
            ssh_split_launch("ops@prod", Some(String::new()), Some("/var/log"))
        else {
            panic!("expected SSH split launch");
        };
        assert_eq!(cwd.as_deref(), Some("/var/log"));

        let TerminalLaunch::Ssh { cwd, .. } =
            ssh_split_launch("ops@prod", Some(String::new()), None)
        else {
            panic!("expected SSH split launch");
        };
        assert_eq!(cwd, None);
    }
}

#[cfg(all(test, feature = "gpui-test-support"))]
mod layout_tests;
