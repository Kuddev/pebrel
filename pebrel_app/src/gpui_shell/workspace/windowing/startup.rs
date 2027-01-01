//! First-window launch intent, session selection, and visibility.

use super::super::live_recovery;
use super::*;

pub(crate) fn initialize_for_launch(
    cx: &mut App,
    runtime_hub: crate::runtime_api::RuntimeHub,
    owns_workspace: bool,
) {
    super::initialize(cx, runtime_hub);
    cx.global_mut::<WindowRegistry>().session_persistence.bind_owner(owns_workspace);
}

pub(crate) fn open_initial_window(
    cx: &mut App,
    ai_events: std::sync::mpsc::Receiver<crate::ai_hook::AiHookEvent>,
    shell_events: std::sync::mpsc::Receiver<GpuiShellEvent>,
    initial_cwd: Option<PathBuf>,
    initial_command: Option<crate::config::ui_config::Program>,
    shell_id: Option<String>,
    launched_at_login: bool,
    hold: bool,
    desktop_folders: Vec<PathBuf>,
) {
    let mut folders = desktop_folders.into_iter();
    // Ticket consumption increments the recovery attempt count. Never even
    // request one when another process owns the shared PTYs and autosave.
    let restore = !hold && cx.global::<WindowRegistry>().session_persistence.owns_workspace();
    if restore && let Some(mut sessions) = crate::update_download::handoff::restore_ticket() {
        live_recovery::reconcile(&mut sessions, cx);
        if let Err(error) = open_update_windows(sessions, Some(ai_events), Some(shell_events), cx) {
            log::error!("Could not reopen updated workspace: {}", error.message);
            assert!(
                !cx.global::<WindowRegistry>().entries.is_empty(),
                "failed to reopen updated workspace"
            );
        }
    } else {
        let initial_cwd = initial_cwd.or_else(|| folders.next());
        let startup = if shell_id.is_some() {
            match runtime_window_startup(initial_cwd, shell_id.as_deref()) {
                Ok(startup) => startup,
                Err(error) => {
                    log::error!("Could not resolve requested shell: {error:?}");
                    return;
                },
            }
        } else {
            initial_startup(initial_cwd, initial_command, !restore)
        };
        let startup = startup.with_hold(hold, cx);
        let settings = pebrel_settings::RuntimeSettings::load();
        let start_hidden = initial_window_hidden(&startup, &settings, launched_at_login);
        let mut ai_events = Some(ai_events);
        let mut shell_events = Some(shell_events);
        // A directory, shell or explicit command still gets its own new pane.
        // If this launch became the primary owner after a crash, open surviving
        // panes first, otherwise the first autosave would overwrite their layout.
        let mut starts = if live_recovery::recovering(cx)
            && !matches!(startup, WorkspaceStartup::RestoreOrDefault)
        {
            live_recovery::startups(
                WorkspaceStartup::RestoreOrDefault,
                settings.restore_session,
                cx,
            )
        } else {
            Vec::new()
        };
        starts.extend(live_recovery::startups(startup, settings.restore_session, cx));
        for startup in starts {
            open_workspace_window_with_visibility(
                cx,
                startup,
                ai_events.take(),
                shell_events.take(),
                true,
                WindowRole::Regular,
                start_hidden,
            )
            .expect("failed to open Pebrel GPUI window");
        }
    }

    // An update ticket already supplied its windows. In that case all requested
    // folders remain; otherwise the first folder replaced RestoreOrDefault.
    for folder in folders {
        if let Err(error) = open_new_window(cx, Some(folder)) {
            log::warn!("Could not open a desktop folder: {error}");
        }
    }

    // The Runtime can accept subscriptions during boot. Publish once after
    // all initial windows are registered, including when startup stays quiet.
    publish_runtime_snapshot(cx);
    if restore {
        open_updated_release_notes(cx);
    }
}

fn open_updated_release_notes(cx: &mut App) {
    let Some(entry) = cx
        .global::<WindowRegistry>()
        .entries
        .iter()
        .find(|entry| entry.role == WindowRole::Regular)
    else {
        return;
    };
    let handle = entry.handle;
    let workspace = entry.workspace.clone();
    let updated = crate::update_download::handoff::restored_upgrade();
    let prepare = cx
        .background_executor()
        .spawn(async move { crate::update_check::release_notes::prepare(updated) });
    cx.spawn(async move |cx| {
        let pending = match prepare.await {
            Ok(Some(pending)) => pending,
            Ok(None) => return,
            Err(error) => {
                log::warn!("Could not prepare update release notes: {error}");
                return;
            },
        };
        let opened = cx
            .update_window(handle, |_, window, cx| {
                workspace.update(cx, |workspace, cx| {
                    workspace.open_document_at_startup(pending.path.clone(), window, cx);
                })
            })
            .is_ok_and(|result| result.is_ok());
        if opened {
            if let Err(error) =
                cx.background_executor().spawn(async move { pending.acknowledge() }).await
            {
                log::warn!("Could not acknowledge update release notes: {error}");
            }
        }
    })
    .detach();
}

fn initial_window_hidden(
    startup: &WorkspaceStartup,
    settings: &pebrel_settings::RuntimeSettings,
    launched_at_login: bool,
) -> bool {
    matches!(startup, WorkspaceStartup::RestoreOrDefault)
        && crate::platform::startup::start_hidden(settings, launched_at_login)
}

/// Resolve explicit shell identity before any window or terminal is created.
pub(super) fn runtime_window_startup(
    cwd: Option<PathBuf>,
    shell_id: Option<&str>,
) -> Result<WorkspaceStartup, ApiError> {
    match shell_id {
        Some(id) => super::super::shell_launch::resolve_shell_at(id, cwd.as_deref())
            .map(|launch| WorkspaceStartup::LaunchTerminal { cwd, launch, hold: false })
            .map_err(|error| ApiError::new("invalid_shell", error)),
        None => Ok(WorkspaceStartup::NewTerminal { cwd }),
    }
}

pub(super) fn initial_startup(
    cwd: Option<PathBuf>,
    command: Option<crate::config::ui_config::Program>,
    fresh_window: bool,
) -> WorkspaceStartup {
    if let Some(command) = command {
        let launch = super::super::shell_launch::command_launch(&command, cwd.as_deref());
        return WorkspaceStartup::LaunchTerminal { cwd, launch, hold: false };
    }
    if cwd.is_some() || fresh_window {
        WorkspaceStartup::NewTerminal { cwd }
    } else {
        WorkspaceStartup::RestoreOrDefault
    }
}

impl WorkspaceStartup {
    /// A CLI hold request belongs to its new pane, never to the resident window.
    pub(super) fn with_hold(self, hold: bool, cx: &App) -> Self {
        if !hold {
            return self;
        }
        match self {
            Self::LaunchTerminal { cwd, launch, .. } => Self::LaunchTerminal { cwd, launch, hold },
            Self::NewTerminal { cwd } => {
                // --hold 只改变退出行为，首个终端仍遵循配置的启动目录。
                let cwd = cwd.or_else(NebulaWorkspace::cold_start_cwd);
                Self::LaunchTerminal {
                    launch: super::super::shell_launch::configured_at(cx, cwd.as_deref()),
                    cwd,
                    hold,
                }
            },
            other => other,
        }
    }
}

#[cfg(test)]
#[path = "new_instance_tests.rs"]
mod new_instance_tests;

#[cfg(test)]
mod startup_tests {
    use super::*;

    #[cfg(feature = "gpui-test-support")]
    #[gpui::test]
    fn isolated_startup_directory_reaches_first_terminal(cx: &mut gpui::TestAppContext) {
        let filter = "gpui_shell::workspace::windowing::startup::startup_tests::isolated_startup_directory_reaches_first_terminal";
        if crate::platform::profile_test_isolation::run_exact_child(filter, None) {
            return;
        }
        let configured = tempfile::tempdir().unwrap();
        let explicit = tempfile::tempdir().unwrap();
        // Keep the real launch path, but fail process creation before a native PTY reader starts.
        let profile =
            super::super::tab_launch_tests::imported_profile(configured.path(), "startup.exe");
        let mut store = crate::terminal_profiles::TerminalProfiles::default();
        store.upsert(profile.clone()).unwrap();
        store.save().unwrap();
        pebrel_settings::persist_keys(&[
            ("startup_directory", configured.path().to_string_lossy().into_owned()),
            ("shell", format!("profile:custom|{}", profile.id)),
        ])
        .unwrap();
        cx.update(|cx| {
            gpui_component::init(cx);
            crate::gpui_shell::math_view::register(cx);
            crate::gpui_shell::file_editor::init(cx);
            super::super::super::init(cx);
            cx.set_global(crate::gpui_shell::config::Settings::load(
                pebrel_settings::ThemeName::Nord,
            ));
            initialize(cx, crate::runtime_api::RuntimeHub::new());
        });
        for (requested, expected) in
            [(None, configured.path()), (Some(explicit.path().to_path_buf()), explicit.path())]
        {
            let (_, workspace) = cx.update(|cx| {
                open_workspace_window_with_visibility(
                    cx,
                    initial_startup(requested, None, true),
                    None,
                    None,
                    true,
                    WindowRole::Regular,
                    false,
                )
                .unwrap()
            });
            let actual = workspace.read_with(cx, |workspace, cx| {
                let view = workspace.tabs[0].focused_view().unwrap().read(cx);
                assert_eq!(view.runtime_task_state(), crate::runtime_api::RuntimeTaskState::Failed);
                view.cwd.clone()
            });
            assert_eq!(std::path::Path::new(&actual), expected);
        }
    }

    #[cfg(feature = "gpui-test-support")]
    #[gpui::test]
    fn cli_hold_reaches_the_initial_pane_after_successful_exit(cx: &mut gpui::TestAppContext) {
        use crate::gpui_shell::settings_fixture::{SettingsBytesGuard, lock_theme_studio};
        use clap::Parser as _;
        use pebrel_terminal::event::Event;

        let _lock = lock_theme_studio();
        let _settings = SettingsBytesGuard::capture();
        let options = crate::cli::Options::try_parse_from([
            "pebrel",
            "--hold",
            "-e",
            "pebrel-test-missing-shell-executable",
            "literal argument",
        ])
        .unwrap();
        let terminal_options = options.window_options.terminal_options;
        let (_, ai_events) = std::sync::mpsc::channel();
        let (_, shell_events) = std::sync::mpsc::channel();
        transfer_tests::initialize_test(cx);
        let (workspace, terminal, _receiver) = cx.update(|cx| {
            open_initial_window(
                cx,
                ai_events,
                shell_events,
                None,
                terminal_options.command(),
                None,
                false,
                terminal_options.hold,
                vec![],
            );
            let workspace = cx.global::<WindowRegistry>().entries[0].workspace.upgrade().unwrap();
            let terminal = workspace.read(cx).tabs[0].focused_view().unwrap().clone();
            let receiver = terminal.update(cx, |view, cx| {
                let receiver = view.install_completion_test_session();
                assert!(view.retain_on_exit(), "CLI --hold must reach the first pane");
                view.remote_files_test_event(
                    Event::ChildExit(crate::platform::process::test_exit_status(0)),
                    cx,
                );
                view.remote_files_test_event(Event::Exit, cx);
                receiver
            });
            (workspace, terminal, receiver)
        });
        cx.run_until_parked();
        cx.update(|cx| {
            assert_eq!(workspace.read(cx).tabs.len(), 1);
            assert!(!terminal.read(cx).local_session_failed());
            let saved = workspace.read(cx).snapshot_session(cx);
            assert!(
                !serde_json::to_value(saved).unwrap().to_string().contains("hold"),
                "--hold is a launch option, not a saved-session setting"
            );
        });
    }

    #[cfg(feature = "gpui-test-support")]
    #[gpui::test]
    fn launch_visibility_reaches_the_actual_workspace(cx: &mut gpui::TestAppContext) {
        use crate::gpui_shell::settings_fixture::{SettingsBytesGuard, lock_theme_studio};
        use pebrel_settings::{RawSettings, RuntimeSettings};

        let _lock = lock_theme_studio();
        let _settings_guard = SettingsBytesGuard::capture();
        pebrel_settings::persist_keys(&[("silent_start", "1".into()), ("tray", "1".into())])
            .expect("persist the launch settings consumed by the workspace");
        cx.update(|cx| {
            gpui_component::init(cx);
            crate::gpui_shell::math_view::register(cx);
            crate::gpui_shell::file_editor::init(cx);
            super::super::super::init(cx);
            initialize(cx, crate::runtime_api::RuntimeHub::new());
        });
        let settings = RuntimeSettings::from_raw(&RawSettings::from_text("silent_start=1\ntray=1"));
        for launched_at_login in [false, true] {
            let hidden = initial_window_hidden(
                &WorkspaceStartup::RestoreOrDefault,
                &settings,
                launched_at_login,
            );
            let (_, workspace) = cx.update(|cx| {
                // An empty workspace avoids starting a real user's shell/session;
                // visibility uses the same constructor as the first process window.
                open_workspace_window_with_visibility(
                    cx,
                    WorkspaceStartup::Empty,
                    None,
                    None,
                    true,
                    WindowRole::Regular,
                    hidden,
                )
                .unwrap()
            });
            assert_eq!(workspace.read_with(cx, |workspace, _| workspace.window_hidden), hidden);
            workspace.update(cx, |workspace, cx| workspace.apply_runtime_settings(cx));
            assert_eq!(workspace.read_with(cx, |workspace, _| workspace.window_hidden), hidden);
        }
    }

    #[test]
    fn only_login_session_restore_can_start_hidden() {
        use pebrel_settings::{RawSettings, RuntimeSettings};

        let settings = RuntimeSettings::from_raw(&RawSettings::from_text("silent_start=1\ntray=1"));
        let restored = initial_startup(None, None, false);
        assert!(!initial_window_hidden(&restored, &settings, false));
        assert_eq!(
            initial_window_hidden(&restored, &settings, true),
            crate::platform::CAPABILITIES.hide_window_on_close
        );
        for startup in [
            initial_startup(Some(PathBuf::from("project")), None, false),
            initial_startup(
                None,
                Some(crate::config::ui_config::Program::Just("sh".into())),
                false,
            ),
            initial_startup(None, None, true),
            WorkspaceStartup::RestoreUpdate(crate::session::Session::new(0, vec![])),
            WorkspaceStartup::Empty,
        ] {
            assert!(!initial_window_hidden(&startup, &settings, true));
        }
    }

    #[cfg(feature = "gpui-test-support")]
    #[gpui::test]
    fn finder_launch_opens_only_the_requested_folders(cx: &mut gpui::TestAppContext) {
        let filter = "gpui_shell::workspace::windowing::startup::startup_tests::finder_launch_opens_only_the_requested_folders";
        if crate::platform::profile_test_isolation::run_exact_child(filter, None) {
            return;
        }
        let first = tempfile::tempdir().unwrap();
        let second = tempfile::tempdir().unwrap();
        let profile = super::super::tab_launch_tests::imported_profile(first.path(), "missing.exe");
        let mut store = crate::terminal_profiles::TerminalProfiles::default();
        store.upsert(profile.clone()).unwrap();
        store.save().unwrap();
        pebrel_settings::persist_keys(&[("shell", format!("profile:custom|{}", profile.id))])
            .unwrap();
        transfer_tests::initialize_test(cx);
        let (_ai, ai_events) = std::sync::mpsc::channel();
        let (_shell, shell_events) = std::sync::mpsc::channel();
        cx.update(|cx| {
            cx.set_global(crate::gpui_shell::config::Settings::load(
                pebrel_settings::ThemeName::Nord,
            ));
            let requested = vec![first.path().to_path_buf(), second.path().to_path_buf()];
            open_initial_window(
                cx,
                ai_events,
                shell_events,
                None,
                None,
                None,
                false,
                false,
                requested.clone(),
            );
            let entries = &cx.global::<WindowRegistry>().entries;
            assert_eq!(entries.len(), requested.len());
            let mut actual = Vec::new();
            for entry in entries {
                let workspace = entry.workspace.upgrade().unwrap();
                let tab = &workspace.read(cx).tabs[0];
                actual.push(PathBuf::from(&tab.focused_view().unwrap().read(cx).cwd));
            }
            assert!(requested.iter().all(|path| actual.contains(path)), "{actual:?}");
        });
    }

    #[cfg(feature = "gpui-test-support")]
    #[gpui::test]
    fn initial_window_reaches_a_subscriber_without_a_snapshot_request(
        cx: &mut gpui::TestAppContext,
    ) {
        let hub = crate::runtime_api::RuntimeHub::new();
        let subscriber = hub.test_snapshot_receiver();
        let (_ai_sender, ai_events) = std::sync::mpsc::channel();
        let (_shell_sender, shell_events) = std::sync::mpsc::channel();
        let pane = cx.update(|cx| {
            gpui_component::init(cx);
            crate::gpui_shell::math_view::register(cx);
            crate::gpui_shell::file_editor::init(cx);
            super::super::super::init(cx);
            initialize(cx, hub);
            open_initial_window(
                cx,
                ai_events,
                shell_events,
                None,
                Some(crate::config::ui_config::Program::Just(
                    "pebrel-test-missing-shell-executable".into(),
                )),
                None,
                false,
                false,
                vec![],
            );
            let workspace = cx.global::<WindowRegistry>().entries[0].workspace.upgrade().unwrap();
            workspace.read(cx).active_terminal_pane_id().unwrap()
        });
        let first = subscriber.try_recv().expect("initial window should publish its session");
        assert_eq!(first.windows.len(), 1);
        assert_eq!(first.windows[0].focused_pane_id, Some(pane));
        assert_eq!(first.windows[0].tabs[0].panes[0].id, pane);
    }

    #[cfg(feature = "gpui-test-support")]
    #[gpui::test]
    fn invalid_explicit_shell_cannot_create_a_runtime_window(cx: &mut gpui::TestAppContext) {
        let error = cx
            .update(|cx| open_runtime_window(cx, None, Some("pebrel-missing-shell-id".into())))
            .unwrap_err();
        assert_eq!(error.code, "invalid_shell");
        assert!(cx.update(|cx| cx.windows().is_empty()));
    }

    #[test]
    fn default_runtime_startup_keeps_the_requested_directory() {
        let cwd = Some(PathBuf::from("project"));
        assert!(
            matches!(runtime_window_startup(cwd.clone(), None).unwrap(), WorkspaceStartup::NewTerminal { cwd: actual } if actual == cwd)
        );
    }

    #[test]
    fn explicit_program_is_kept_with_its_arguments_and_directory() {
        let command = crate::config::ui_config::Program::WithArgs {
            program: "shell.exe".into(),
            args: vec!["--literal=two words".into()],
        };
        let cwd = Some(PathBuf::from("C:/work area"));
        let WorkspaceStartup::LaunchTerminal { launch, cwd: actual_cwd, .. } =
            initial_startup(cwd.clone(), Some(command), true)
        else {
            panic!("explicit launch was discarded");
        };
        assert_eq!(actual_cwd, cwd);
        assert_eq!(
            launch,
            crate::session::LaunchSession::Command {
                name: "shell.exe".into(),
                program: "shell.exe".into(),
                args: vec!["--literal=two words".into()]
            }
        );
    }

    #[test]
    fn explicit_wsl_command_encodes_the_requested_directory_before_pty_defaults() {
        let host = tempfile::tempdir().unwrap();
        for cwd in [host.path(), std::path::Path::new("/home/pebrel-fixture/project space")] {
            let command = crate::config::ui_config::Program::WithArgs {
                program: "wsl.exe".into(),
                args: vec!["-d".into(), "Ubuntu".into(), "--exec".into(), "pwd".into()],
            };
            let WorkspaceStartup::LaunchTerminal { launch, cwd: actual_cwd, .. } =
                initial_startup(Some(cwd.into()), Some(command), false)
            else {
                panic!("explicit WSL launch was discarded");
            };
            let crate::session::LaunchSession::Command { program, args, .. } = launch else {
                panic!("expected command shell");
            };
            let mut options = pebrel_terminal::tty::Options {
                shell: Some(pebrel_terminal::tty::Shell::new(program, args)),
                working_directory: actual_cwd,
                ..Default::default()
            };
            crate::platform::environment::prepare_literal_command(&mut options);
            if crate::platform::Platform::current() == crate::platform::Platform::Windows {
                assert_eq!(
                    options.shell.unwrap().args(),
                    &["--cd", cwd.to_str().unwrap(), "-d", "Ubuntu", "--exec", "pwd"]
                );
            } else {
                assert_eq!(options.shell.unwrap().args(), &["-d", "Ubuntu", "--exec", "pwd"]);
            }
        }
    }

    #[test]
    fn explicit_startup_skips_restore_and_plain_startup_uses_its_scoped_store() {
        assert!(matches!(initial_startup(None, None, false), WorkspaceStartup::RestoreOrDefault));
        assert!(matches!(
            initial_startup(None, None, true),
            WorkspaceStartup::NewTerminal { cwd: None }
        ));
    }
}
