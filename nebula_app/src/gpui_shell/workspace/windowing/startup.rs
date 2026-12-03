//! First-window launch intent, session selection, and visibility.

use super::*;

pub(crate) fn open_initial_window(
    cx: &mut App,
    ai_events: std::sync::mpsc::Receiver<crate::ai_hook::AiHookEvent>,
    shell_events: std::sync::mpsc::Receiver<GpuiShellEvent>,
    initial_cwd: Option<PathBuf>,
    initial_command: Option<crate::config::ui_config::Program>,
    shell_id: Option<String>,
    launched_at_login: bool,
    hold: bool,
) {
    if !hold && let Some(sessions) = crate::update_download::handoff::restore_ticket() {
        if let Err(error) = open_update_windows(sessions, Some(ai_events), Some(shell_events), cx) {
            log::error!("Could not reopen updated workspace: {}", error.message);
            assert!(
                !cx.global::<WindowRegistry>().entries.is_empty(),
                "failed to reopen updated workspace"
            );
        }
    } else {
        let startup = if shell_id.is_some() {
            match runtime_window_startup(initial_cwd, shell_id.as_deref()) {
                Ok(startup) => startup,
                Err(error) => {
                    log::error!("Could not resolve requested shell: {error:?}");
                    return;
                },
            }
        } else {
            initial_startup(initial_cwd, initial_command, hold)
        };
        let startup = startup.with_hold(hold, cx);
        let start_hidden = initial_window_hidden(
            &startup,
            &nebula_settings::RuntimeSettings::load(),
            launched_at_login,
        );
        open_workspace_window_with_visibility(
            cx,
            startup,
            Some(ai_events),
            Some(shell_events),
            true,
            WindowRole::Regular,
            start_hidden,
        )
        .expect("failed to open Pebrel GPUI window");
    }

    // The Runtime can accept subscriptions during boot. Publish once after
    // all initial windows are registered, including when startup stays quiet.
    publish_runtime_snapshot(cx);
    if !hold && !crate::platform::startup::instance::explicitly_requested() {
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
    settings: &nebula_settings::RuntimeSettings,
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
        let program = command.program().to_owned();
        let name = program.rsplit(['/', '\\']).next().unwrap_or(&program).to_owned();
        let launch =
            crate::session::LaunchSession::Command { name, program, args: command.args().to_vec() };
        let launch = super::super::shell_launch::at_explicit_directory(launch, cwd.as_deref());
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
mod startup_tests {
    use super::*;

    fn imported_profile(
        directory: &std::path::Path,
        name: &str,
    ) -> crate::terminal_profiles::TerminalProfile {
        let command = directory.join(name);
        let mut bytes = vec![0_u8; 0x86];
        bytes[..2].copy_from_slice(b"MZ");
        bytes[0x3c..0x40].copy_from_slice(&0x80_u32.to_le_bytes());
        bytes[0x80..0x84].copy_from_slice(b"PE\0\0");
        bytes[0x84..0x86].copy_from_slice(&0x014c_u16.to_le_bytes());
        std::fs::write(&command, bytes).unwrap();
        crate::terminal_profiles::TerminalProfile {
            id: format!("fixture-{name}"),
            name: name.into(),
            command,
            args: vec!["literal value".into()],
            cwd: None,
            shell_id: "pwsh".into(),
        }
    }

    #[cfg(feature = "gpui-test-support")]
    #[gpui::test]
    fn splits_resolve_the_imported_default_from_a_host_shell(cx: &mut gpui::TestAppContext) {
        let filter = "gpui_shell::workspace::windowing::startup::startup_tests::splits_resolve_the_imported_default_from_a_host_shell";
        if std::env::var_os("PEBREL_SPLIT_PROFILE_TEST").is_none() {
            let config = tempfile::tempdir().unwrap();
            let status = std::process::Command::new(std::env::current_exe().unwrap())
                .args(["--exact", filter, "--nocapture"])
                .env("PEBREL_SPLIT_PROFILE_TEST", "1")
                .env("PEBREL_CONFIG_DIR", config.path())
                .env("NEBULA_CONFIG_DIR", config.path())
                .status()
                .unwrap();
            assert!(status.success());
            return;
        }
        let directory = tempfile::tempdir().unwrap();
        let profile = imported_profile(directory.path(), "imported.exe");
        let mut store = crate::terminal_profiles::TerminalProfiles::default();
        store.upsert(profile.clone()).unwrap();
        store.save().unwrap();
        // The Windows launch snapshot also contains the PowerShell prompt integration.
        let expected_args = store.as_config_profiles()[0].shell().args().to_vec();
        assert!(expected_args.starts_with(&profile.args));
        transfer_tests::initialize_test(cx);
        cx.update(|cx| {
            let (window_id, workspace) = transfer_tests::open_test_window(cx, 1);
            let mut settings =
                crate::gpui_shell::config::Settings::load(nebula_settings::ThemeName::Nord);
            settings.shell_id = Some(format!("profile:pwsh|{}", profile.id));
            cx.set_global(settings);
            let anchor = workspace.read(cx).tabs[0].focused_view().unwrap().clone();
            anchor.update(cx, |view, _| view.cwd = directory.path().to_string_lossy().into_owned());
            let expected = super::super::super::shell_launch::configured_local_launch(cx);
            let crate::session::LaunchSession::Profile { name, shell_id, .. } = expected else {
                panic!("the configured default must resolve to the imported profile");
            };
            assert_eq!(name, profile.name);
            assert_eq!(shell_id.as_deref(), Some(profile.shell_id.as_str()));
            for direction in [
                crate::runtime_api::RuntimeSplitDirection::LeftRight,
                crate::runtime_api::RuntimeSplitDirection::TopBottom,
            ] {
                let command =
                    RuntimeCommand::Split { window_id: Some(window_id), pane_id: None, direction };
                let (dispatch, reply) = RuntimeDispatch::test(command);
                dispatch_runtime(dispatch, cx);
                reply.try_recv().unwrap().unwrap();
                let workspace = workspace.read(cx);
                let view = workspace.tabs[workspace.active].focused_view().unwrap().read(cx);
                let crate::session::LaunchSession::Shell { name, program, args } =
                    &view.session_launch
                else {
                    panic!("the split lost the imported shell launch snapshot");
                };
                assert_eq!(name, &profile.shell_id);
                assert_eq!(program, profile.command.to_str().unwrap());
                assert_eq!(args, &expected_args);
                assert_eq!(std::path::Path::new(&view.cwd), directory.path());
            }
        });
    }

    #[cfg(feature = "gpui-test-support")]
    #[gpui::test]
    fn isolated_startup_directory_reaches_first_terminal(cx: &mut gpui::TestAppContext) {
        let filter = "gpui_shell::workspace::windowing::startup::startup_tests::isolated_startup_directory_reaches_first_terminal";
        if std::env::var_os("PEBREL_STARTUP_DIRECTORY_TEST").is_none() {
            let config = tempfile::tempdir().unwrap();
            let status = std::process::Command::new(std::env::current_exe().unwrap())
                .args(["--exact", filter, "--nocapture"])
                .env("PEBREL_STARTUP_DIRECTORY_TEST", "1")
                .env("PEBREL_CONFIG_DIR", config.path())
                .env("NEBULA_CONFIG_DIR", config.path())
                .status()
                .unwrap();
            assert!(status.success());
            return;
        }
        let configured = tempfile::tempdir().unwrap();
        let explicit = tempfile::tempdir().unwrap();
        // Keep the real launch path, but fail process creation before a native PTY reader starts.
        let profile = imported_profile(configured.path(), "startup.exe");
        let mut store = crate::terminal_profiles::TerminalProfiles::default();
        store.upsert(profile.clone()).unwrap();
        store.save().unwrap();
        nebula_settings::persist_keys(&[
            ("startup_directory", configured.path().to_string_lossy().into_owned()),
            ("shell", format!("profile:pwsh|{}", profile.id)),
        ])
        .unwrap();
        cx.update(|cx| {
            gpui_component::init(cx);
            crate::gpui_shell::math_view::register(cx);
            crate::gpui_shell::file_editor::init(cx);
            super::super::super::init(cx);
            cx.set_global(crate::gpui_shell::config::Settings::load(
                nebula_settings::ThemeName::Nord,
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
        use nebula_terminal::event::Event;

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
        use nebula_settings::{RawSettings, RuntimeSettings};

        let _lock = lock_theme_studio();
        let _settings_guard = SettingsBytesGuard::capture();
        nebula_settings::persist_keys(&[("silent_start", "1".into()), ("tray", "1".into())])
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
        use nebula_settings::{RawSettings, RuntimeSettings};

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
            let mut options = nebula_terminal::tty::Options {
                shell: Some(nebula_terminal::tty::Shell::new(program, args)),
                working_directory: actual_cwd,
                ..Default::default()
            };
            crate::platform::environment::prepare_literal_command(&mut options);
            if cfg!(windows) {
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
