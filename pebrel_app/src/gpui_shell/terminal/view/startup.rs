//! Terminal creation, frozen launch context and startup resources.

use super::*;

pub(super) enum LocalRestore<'a> {
    Wake(&'a mut Option<pebrel_terminal::term::grid_content::Scrollback>),
    Attach(&'a str),
}

fn accepts_startup_intro(shell: Option<&pebrel_terminal::tty::Shell>, restoring: bool) -> bool {
    if restoring {
        return false;
    }
    // 复用器的 stdin 是界面按键，不是 shell 提示符；注入欢迎命令会误触操作。
    !shell.is_some_and(|shell| {
        shell.program().rsplit(['/', '\\']).next().is_some_and(|name| {
            name.eq_ignore_ascii_case("zellij") || name.eq_ignore_ascii_case("zellij.exe")
        })
    })
}

fn prepare_attachment(
    options: &mut pebrel_terminal::tty::Options,
    expected: &str,
    current: Option<&str>,
) -> std::io::Result<()> {
    if expected.is_empty() || current != Some(expected) {
        return Err(std::io::ErrorKind::NotConnected.into());
    }
    // The view already captured the launch context. Never give a spawn
    // fallback the old executable or arguments if the PTY exits now.
    options.shell = None;
    Ok(())
}

fn startup_history_directory(
    options: &pebrel_terminal::tty::Options,
    env: &crate::display::SuggestEnv,
) -> Option<std::path::PathBuf> {
    env.is_this_machine()
        .then(|| options.working_directory.clone().or_else(|| std::env::current_dir().ok()))
        .flatten()
        .and_then(|path| std::path::absolute(path).ok())
}

impl TerminalView {
    /// `spawn_grid`：PTY 出生网格（宿主已把窗口定形到该几何）。首帧布局
    /// 与之相同则零下发；见 `set_layout` 的启动稳定闸。
    pub fn new(
        pane_id: u64,
        spawn_grid: (u16, u16),
        launch: TerminalLaunch,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        Self::start(pane_id, spawn_grid, launch, None, &Default::default(), window, cx)
    }

    pub(in crate::gpui_shell) fn start(
        pane_id: u64,
        spawn_grid: (u16, u16),
        launch: TerminalLaunch,
        scrollback: Option<&mut Option<pebrel_terminal::term::grid_content::Scrollback>>,
        runtime_env: &crate::profile_environment::ProfileEnvironment,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        Self::start_with_local_spawn(
            pane_id,
            spawn_grid,
            launch,
            scrollback.map(LocalRestore::Wake),
            runtime_env,
            window,
            cx,
            session::spawn,
        )
    }

    pub(in crate::gpui_shell) fn attach(
        pane_id: u64,
        identity: &str,
        spawn_grid: (u16, u16),
        launch: TerminalLaunch,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        Self::start_with_local_spawn(
            pane_id,
            spawn_grid,
            launch,
            Some(LocalRestore::Attach(identity)),
            &Default::default(),
            window,
            cx,
            session::spawn,
        )
    }

    // Exercise the real view and launch options in pointer tests without opening
    // a console and pipe workers just to reject a nonexistent shell on Windows.
    pub(super) fn start_with_local_spawn(
        pane_id: u64,
        spawn_grid: (u16, u16),
        launch: TerminalLaunch,
        restore: Option<LocalRestore<'_>>,
        runtime_env: &crate::profile_environment::ProfileEnvironment,
        window: &mut Window,
        cx: &mut Context<Self>,
        spawn_local: impl FnOnce(
            WindowSize,
            pebrel_terminal::term::Config,
            pebrel_terminal::tty::Options,
            Arc<std::sync::atomic::AtomicBool>,
            Option<&mut Option<pebrel_terminal::term::grid_content::Scrollback>>,
        ) -> std::io::Result<session::SpawnedSession>,
    ) -> Self {
        crate::gpui_shell::font_loading::ensure_selected(cx);
        // 字体、调色板与终端启动配置来自用户配置（nebula.toml +
        // nebula_settings.txt，bootstrap 时装载为全局 Settings）。
        let (
            families,
            font_size,
            cell_width_mode,
            font_offset_x,
            font_offset_y,
            line_height_multiplier,
            palette,
            term_config,
            copy_on_select,
        ) = match cx.try_global::<Settings>() {
            Some(settings) => (
                [
                    settings.font_family.clone(),
                    settings.font_bold_family.clone(),
                    settings.font_italic_family.clone(),
                    settings.font_bold_italic_family.clone(),
                ],
                px(settings.font_size_px),
                settings.cell_width_mode,
                settings.font_offset_x,
                settings.font_offset_y,
                settings.theme_line_height,
                Arc::new(settings.palette.clone()),
                settings.term_config(),
                settings.copy_on_select,
            ),
            None => (
                std::array::from_fn(|_| REQUIRED_FONT_FAMILY.to_owned()),
                px(15.0),
                CellWidthModeName::Compact,
                0.0,
                0.0,
                None,
                Arc::new(Palette::default()),
                pebrel_terminal::term::Config::default(),
                // 旧壳的出厂默认即开。
                true,
            ),
        };
        let ligatures =
            cx.try_global::<Settings>().map(|settings| settings.ligatures).unwrap_or(true);
        let default_cursor_style = term_config.default_cursor_style;
        let (cell_w, line_h) = Self::cell_metrics(window, cx);
        // 像素口径与 viewport 上报一致（设备 px），避免首帧一次像素级差异。
        let scale = window.scale_factor();
        let initial = WindowSize {
            num_lines: spawn_grid.1.max(2),
            num_cols: spawn_grid.0.max(2),
            cell_width: (cell_w.as_f32() * scale).round().max(1.0) as u16,
            cell_height: (line_h.as_f32() * scale).round().max(1.0) as u16,
        };
        let (launch, saved_launch, profile_env, literal_argv) = match launch {
            TerminalLaunch::Profile { profile, cwd } => {
                let shell = crate::profile_launch::shell(&profile);
                let shell_name = profile.shell_id.clone().or_else(|| Some(profile.name.clone()));
                let env = profile.env.clone();
                let identity = crate::profile_launch::snapshot(profile);
                (
                    TerminalLaunch::Local { cwd, shell: Some(shell), shell_name },
                    Some(identity),
                    env,
                    false,
                )
            },
            TerminalLaunch::Command { name, shell, cwd } => {
                let identity = crate::session::LaunchSession::Command {
                    name: name.clone(),
                    program: shell.program().to_owned(),
                    args: shell.args().to_vec(),
                };
                (
                    TerminalLaunch::Local { cwd, shell: Some(shell), shell_name: Some(name) },
                    Some(identity),
                    Default::default(),
                    true,
                )
            },
            launch => (launch, None, Default::default(), false),
        };
        let mut initial_cwd = match &launch {
            TerminalLaunch::Local { cwd, .. } => {
                cwd.as_ref().map(|path| path.to_string_lossy().into_owned()).unwrap_or_default()
            },
            TerminalLaunch::Profile { .. } | TerminalLaunch::Command { .. } => {
                unreachable!("local launch normalized above")
            },
            TerminalLaunch::Ssh { destination, cwd, .. } => {
                cwd.clone().unwrap_or_else(|| destination.clone())
            },
            TerminalLaunch::Serial { .. } => String::new(),
        };
        let is_serial = matches!(launch, TerminalLaunch::Serial { .. });
        let automatic_command_views = session::automatic_command_views(cx);
        // 启动目录已经是 PTY 的输入事实，不能等第一次 OSC 上报才交给补全。
        // WSL 的启动目录属于宿主，必须保持空值，直到来宾自己报告 cwd。
        let mut completion_cwd = String::new();
        let mut startup_intro = false;
        let mut attached_snapshot = false;
        let (
            ssh_destination,
            initial_title,
            intro_shell_name,
            suggest_env,
            exec_context,
            session_launch,
            spawned,
        ) = match launch {
            TerminalLaunch::Local { cwd, shell: launch_shell, shell_name } => {
                // 显式 launch（会话恢复/创建时冻结）优先；只有旧会话没有
                // 身份时才回退当前设置。这正是共享 v4 的 Default 语义。
                // 设置里的 shell 只在这一刻解析：SSH/串口和已冻结的 launch
                // 用不到它，提前解析只会白做一次注册表/PATH 探测。
                let (effective, snapshot_shell) =
                    if matches!(restore, Some(LocalRestore::Attach(_))) {
                        // An orphan has no known launch. Today's default could
                        // describe an unrelated WSL distro or shell.
                        (launch_shell.clone(), launch_shell)
                    } else {
                        let effective = launch_shell.or_else(|| {
                            cx.try_global::<Settings>()
                                .and_then(|settings| settings.shell_id.as_deref())
                                .and_then(crate::shell_detect::resolve_id)
                                .map(|detected| detected.shell())
                        });
                        let snapshot = crate::platform::shell::snapshot_shell(effective.clone());
                        (effective, snapshot)
                    };
                startup_intro =
                    !literal_argv && accepts_startup_intro(effective.as_ref(), restore.is_some());
                // The WSL distribution is resolved once, at spawn, and pinned into
                // the spawn while `session_launch` stays as configured.
                let wsl_distro = snapshot_shell
                    .as_ref()
                    .filter(|shell| {
                        !literal_argv
                            || crate::platform::launch_directory::is_wsl_program(shell.program())
                    })
                    .and_then(|shell| {
                        crate::shell_detect::wsl_spawn_distro(shell.program(), shell.args())
                    });
                let spawn_shell = crate::shell_detect::spawn_shell(
                    effective,
                    snapshot_shell.as_ref(),
                    wsl_distro.as_deref(),
                );
                // 补齐要知道这个 pane 面对**哪台机器**：`wsl.exe -d <发行版>`
                // 启动的 tab，文件系统和命令集都在来宾里，本进程的 `std::fs`
                // 和 PATH 描述的是另一台机器。
                let suggest_env = spawn_shell
                    .as_ref()
                    .map(|shell| {
                        if literal_argv {
                            crate::completion_context::literal_launch_environment(
                                shell.program(),
                                shell.args(),
                            )
                        } else {
                            crate::completion_context::launch_environment(
                                shell.program(),
                                shell.args(),
                            )
                        }
                    })
                    .unwrap_or_default();
                let session_launch = snapshot_shell.as_ref().map_or(
                    crate::session::LaunchSession::Default,
                    |shell| crate::session::LaunchSession::Shell {
                        name: shell_name.clone().unwrap_or_else(|| shell.program().to_owned()),
                        program: shell.program().to_owned(),
                        args: shell.args().to_vec(),
                    },
                );
                let global_env = cx.try_global::<Settings>().map(|settings| &settings.env);
                let (mut options, exec_context) = session::local_options(
                    spawn_shell,
                    pane_id,
                    cwd,
                    global_env,
                    &profile_env,
                    literal_argv,
                    runtime_env,
                );
                let session_launch = match saved_launch {
                    Some(crate::session::LaunchSession::Command { name, .. }) => {
                        let shell =
                            options.shell.as_ref().expect("explicit command retains its program");
                        crate::session::LaunchSession::Command {
                            name,
                            program: shell.program().to_owned(),
                            args: shell.args().to_vec(),
                        }
                    },
                    identity => identity.unwrap_or(session_launch),
                };
                if let Some(cwd) = &options.working_directory {
                    initial_cwd = cwd.to_string_lossy().into_owned();
                }
                let history_cwd = startup_history_directory(&options, &suggest_env);
                completion_cwd = history_cwd
                    .as_ref()
                    .map(|path| path.to_string_lossy().into_owned())
                    .unwrap_or_default();
                // Only the child gets the overlay. local_options already captured
                // the independent execution context before merging it.
                let ready = match restore {
                    Some(LocalRestore::Wake(history)) => Ok(Some(history)),
                    Some(LocalRestore::Attach(identity)) => {
                        attached_snapshot = suggest_env.is_this_machine();
                        let current = crate::session_host::has_live(pane_id)
                            .then(|| crate::session_host::identity(pane_id))
                            .flatten();
                        prepare_attachment(&mut options, identity, current.as_deref()).map(|_| None)
                    },
                    None => Ok(None),
                };
                let spawned = ready.and_then(|scrollback| {
                    spawn_local(initial, term_config, options, automatic_command_views, scrollback)
                });
                if spawned.is_ok()
                    && let Some(cwd) = history_cwd
                {
                    // 目录校验和原子落盘不能拖慢开窗；已成功启动的访问记录也不随 pane 关闭取消。
                    cx.background_executor()
                        .spawn(async move {
                            if let Some(cwd) = cwd.to_str() {
                                crate::directory_history::global().record(cwd);
                            }
                        })
                        .detach();
                }
                (
                    None,
                    String::from("shell"),
                    shell_name,
                    suggest_env,
                    Some(exec_context),
                    session_launch,
                    spawned,
                )
            },
            TerminalLaunch::Profile { .. } | TerminalLaunch::Command { .. } => {
                unreachable!("local launch normalized above")
            },
            TerminalLaunch::Ssh { destination, cwd, resume_target } => (
                Some(destination.clone()),
                destination.clone(),
                None,
                crate::display::SuggestEnv::Ssh { destination: destination.clone() },
                None,
                crate::session::LaunchSession::Ssh { host: destination.clone() },
                session::spawn_ssh(
                    destination,
                    cwd,
                    resume_target,
                    initial,
                    term_config,
                    automatic_command_views,
                ),
            ),
            TerminalLaunch::Serial { destination } => (
                None,
                crate::serial_session::display_name(&destination).to_owned(),
                None,
                crate::display::SuggestEnv::Shell {
                    scope: crate::nebula_history::HistoryScope::Ssh(destination.clone()),
                },
                None,
                crate::session::LaunchSession::Serial { destination: destination.clone() },
                session::spawn_serial(&destination, initial, term_config, automatic_command_views),
            ),
        };
        let shell_artwork = exec_context.as_ref().and_then(|context| {
            super::tab_identity::shell_artwork(context, intro_shell_name.as_deref())
        });
        let is_ssh = ssh_destination.is_some();
        let (session, error) = match spawned {
            Ok((session, rx, stage_rx)) => {
                // 新会话欢迎屏（设置 fetch=1，旧壳 fastfetch 同一入口）：
                // 命令先进 conhost 输入队列，shell 出提示符即执行。宽度按
                // 出生网格裁定双列/堆叠版式；bash/WSL id 走 fastfetch 回退
                // 链，其余按 PowerShell 智能双列脚本。SSH 会话不注入本地
                // 欢迎屏（远端 shell 有自己的首屏）。
                if let Some(runtime) = (!is_ssh && startup_intro)
                    .then(pebrel_settings::RuntimeSettings::load)
                    .filter(|runtime| runtime.fetch)
                {
                    use pebrel_terminal::event::Notify as _;
                    let id = intro_shell_name
                        .as_deref()
                        .or(runtime.shell.as_deref())
                        .unwrap_or_default()
                        .to_ascii_lowercase();
                    // Unix 没有 PowerShell 版欢迎脚本：一律走 fastfetch 回退链。
                    let intro_shell = if !cfg!(windows) || id.contains("wsl") || id.contains("bash")
                    {
                        crate::display::NebulaShell::Bash
                    } else {
                        crate::display::NebulaShell::PowerShell
                    };
                    let notifier =
                        pebrel_terminal::event_loop::Notifier(session.notifier.0.clone());
                    notifier.notify(
                        crate::window_context::welcome::nebula_fastfetch_intro_command_for(
                            usize::from(spawn_grid.0),
                            intro_shell,
                        ),
                    );
                }
                super::super::session_pump::attach(rx, stage_rx, is_ssh, cx);
                (Some(session), None)
            },
            Err(err) => {
                let message = if is_ssh {
                    crate::i18n::Message::TerminalSshStartFailed
                } else if is_serial {
                    crate::i18n::Message::TerminalSerialStartFailed
                } else {
                    crate::i18n::Message::TerminalPtyStartFailed
                };
                let error = crate::gpui_shell::config::ui_language(cx)
                    .format(message, &[("error", &err.to_string())]);
                (None, Some(error))
            },
        };

        let (ghost_enabled, completion_style, inline_shell_tab) = match cx.try_global::<Settings>()
        {
            Some(settings) => {
                (settings.ghost, settings.completion_style, settings.inline_shell_tab)
            },
            None => (true, Default::default(), false),
        };

        let focus_handle = cx.focus_handle();
        let cursor_window_active = window.is_window_active();
        let cursor_pane_focused = focus_handle.is_focused(window);
        let cursor_blink_subscriptions = [
            cx.observe_window_activation(window, |view, window, cx| {
                let active = window.is_window_active();
                if !active {
                    view.image_paste.clipboard_retry = None;
                    view.shell_pointer.invalidate();
                    view.cancel_pointer_gesture();
                    // Blur is dispatched at paint time. A suspended window may
                    // reactivate without ever drawing its inactive frame.
                    view.marked_text = None;
                }
                if view.cursor_window_active != active {
                    view.cursor_window_active = active;
                    view.restart_cursor_blink(cx);
                }
            }),
            cx.on_focus_in(&focus_handle, window, |view, _window, cx| {
                if !view.cursor_pane_focused {
                    view.cursor_pane_focused = true;
                    view.restart_cursor_blink(cx);
                }
            }),
            // GPUI routes composition updates to the current text handler. A
            // new owner (even a child search field) can receive the only end
            // event, leaving this pane suppressing Esc indefinitely on return.
            cx.on_blur(&focus_handle, window, |view, _, cx| {
                if view.marked_text.take().is_some() {
                    view.restart_cursor_blink(cx);
                }
            }),
            cx.on_focus_out(&focus_handle, window, |view, _event, _window, cx| {
                view.image_paste.clipboard_retry = None;
                view.shell_pointer.invalidate();
                view.cancel_pointer_gesture();
                if view.cursor_pane_focused {
                    view.cursor_pane_focused = false;
                    view.restart_cursor_blink(cx);
                }
            }),
        ];

        let mut view = Self {
            _history_subscription: cx
                .observe_global::<crate::gpui_shell::completion_history::ClearState>(|view, cx| {
                    view.invalidate_completion_history(cx);
                }),
            native_results: Default::default(),
            character_art: Default::default(),
            pane_id,
            session,
            focus_handle,
            math: super::super::math_overlay::MathOverlay::default(),

            effect: None,
            answers: crate::assistant_answer::AnswerInbox::default(),
            answer_reader: None,
            reading: super::super::reading::ReadingState::default(),
            confirmation: super::super::confirmation::ConfirmationState::default(),
            font: mono_font(&families[0], FontWeight::NORMAL, FontStyle::Normal, ligatures),
            font_bold: mono_font(&families[1], FontWeight::BOLD, FontStyle::Normal, ligatures),
            font_italic: mono_font(&families[2], FontWeight::NORMAL, FontStyle::Italic, ligatures),
            font_bold_italic: mono_font(
                &families[3],
                FontWeight::BOLD,
                FontStyle::Italic,
                ligatures,
            ),
            font_size,
            ligatures,
            cell_width_mode,
            font_offset_x,
            font_offset_y,
            line_height_multiplier,
            palette,
            color_resolver: Default::default(),
            marked_text: None,
            ime_bounds: Bounds::default(),
            title: initial_title,
            cwd: initial_cwd,
            branch: String::new(),
            running_program: None,
            command_running: false,
            command_running_disproved: false,
            interactive_login: false,
            command_started: None,
            runtime_submit_sent_at: None,
            command_child_observed: false,
            last_process_probe: None,
            activity_probe: None,
            attached_snapshot,
            prompt_process_probe: None,
            prompt_input_epoch: 0,
            native_prompt_seen: false,
            native_prompt_epoch: None,
            last_prompt_process_probe: None,
            active_run: None,
            last_run: None,
            agent_activity: Default::default(),
            remote_activity: Default::default(),
            program_status: None,
            program_status_seen: false,
            pty_failed: false,
            progress: crate::taskbar::TaskProgress::None,
            pending_runtime_submit: None,
            pending_shell_command: None,
            pending_shell_command_epoch: 0,
            recovery: startup_command::SessionRecovery::default(),
            session_launch,
            shell_artwork,
            inline_images: super::super::inline_image::InlineImageStore::default(),
            image_paste: image_paste::ImagePasteState::default(),
            native_clipboard: native_clipboard::NativeClipboard::default(),
            shell_pointer: shell_pointer::Pointer::default(),
            path_drop: path_drop::PathDropState::default(),
            ssh_host_icon: ssh_destination
                .as_ref()
                .map(|_| crate::display::ui::os_icons::resolve(None)),
            ssh_destination,
            port_forwards: Vec::new(),
            port_forward_task: None,
            ssh_label: None,
            manual_ssh_label: None,
            exec_context,
            ssh_stage: None,
            ssh_retry_pending: false,
            ssh_connect: None,
            ssh_connect_last_step: std::time::Instant::now(),
            ai_session: None,
            ai_session_probe_pending: false,
            ai_session_from_probe: false,
            active_codex_profile: None,
            active_launch_options: None,
            ai_session_probe_epoch: 0,
            last_ai_session_probe: None,
            error,
            exited: None,
            retain_failed_session: false,
            hold_on_exit: false,
            scrollbar_drag: None,
            scrollbar_hovered: false,
            scrollbar_visibility: cx
                .try_global::<Settings>()
                .map(|settings| settings.scrollbar_visibility)
                .unwrap_or_default(),
            origin: point(px(0.0), px(0.0)),
            cell_width: cell_w,
            line_height: line_h,
            cols: initial.num_cols as usize,
            rows: initial.num_lines as usize,
            window_size: initial,
            grid_synced: false,
            spawn_at: std::time::Instant::now(),
            viewports: ViewportTracker::default(),
            pending_resize: None,
            structural_resize: false,
            resize_epoch: 0,
            scroll_px: 0.0,
            wheel_zoom: Default::default(),
            selecting: false,
            selection_scroll_epoch: 0,
            selection_scroll_active: false,
            hint_config: super::super::osc_links::hint_config(),
            link_hover: None,
            pending_link_open: false,
            copy_on_select,
            last_report_point: None,
            application_mouse: None,
            touch: None,
            drag_to_scroll: false,
            cursor_visible: true,
            cursor_animation: Default::default(),
            cursor_blink_epoch: 0,
            cursor_blink_tick: None,
            cursor_blink_last_activity: std::time::Instant::now(),
            cursor_blink_paused: false,
            cursor_window_active,
            cursor_pane_focused,
            output_visible: true,
            history_compaction: None,
            sleep_idle_since: std::time::Instant::now(),
            power_shell_sleep_epoch: None,
            last_output_frame: None,
            output_trailing_frame: None,
            _cursor_blink_subscriptions: cursor_blink_subscriptions,
            default_cursor_style,
            suggest: {
                // `NebulaPaneState` 有几个 display 模块私有的字段，函数式更新
                // 语法（`..Default::default()`）在本模块用不了；先取默认值，再
                // 写这里唯一要定制的公开字段。
                let mut state = crate::display::NebulaPaneState::default();
                state.cwd = completion_cwd;
                state.suggest_env = suggest_env;
                state
            },
            suggest_anchor: None,
            suggestion_task: None,
            completion_session: crate::completion::Session::default(),
            completion_editor: super::editor::Editor::default(),
            editor_query_task: None,
            completion_viewport: super::super::completion_viewport::CompletionViewport::default(),
            ghost_enabled,
            completion_style,
            inline_shell_tab,
            awaiting_input: false,
            last_command_failed: false,
            completion_badge: Default::default(),
            last_task_state: None,
            bell_flash: false,
            bell_flash_epoch: 0,
        };
        // 出生即把亮暗种进 Term：`Term::color_scheme_dark` 的默认值是「暗」，
        // 浅色主题下启动的 pane 如果不种，第一次真实的亮暗翻转会被
        // `set_color_scheme` 的同值去重吞掉，订阅方漏收第一条通知。
        if let Some(session) = &view.session {
            session.term.lock().set_color_scheme(view.palette.is_dark());
        }
        view.refresh_ssh_label();
        view.restart_cursor_blink(cx);
        view
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn live_attach_rejects_a_lost_or_replaced_pty_and_cannot_replay_argv() {
        let mut options = pebrel_terminal::tty::Options::default();
        options.shell = Some(pebrel_terminal::tty::Shell::new("task".into(), vec!["run".into()]));
        assert!(prepare_attachment(&mut options, "old", None).is_err());
        assert!(prepare_attachment(&mut options, "old", Some("new")).is_err());
        assert!(prepare_attachment(&mut options, "", Some("")).is_err());
        prepare_attachment(&mut options, "old", Some("old")).unwrap();
        assert!(options.shell.is_none());
    }

    #[test]
    fn zellij_launch_preserves_input_for_the_multiplexer() {
        for program in ["zellij", "/opt/homebrew/bin/zellij", "/usr/local/bin/zellij"] {
            let shell = pebrel_terminal::tty::Shell::new(program.into(), vec![]);
            assert!(!accepts_startup_intro(Some(&shell), false));
        }
        assert!(accepts_startup_intro(None, false));
        assert!(!accepts_startup_intro(None, true));
        let shell = pebrel_terminal::tty::Shell::new("/bin/zsh".into(), vec!["-l".into()]);
        assert!(accepts_startup_intro(Some(&shell), false));
        assert!(!accepts_startup_intro(Some(&shell), true));
    }

    #[test]
    fn startup_history_uses_only_local_initial_directories() {
        let directory = tempfile::tempdir().unwrap();
        let mut options = pebrel_terminal::tty::Options::default();
        options.working_directory = Some(directory.path().to_path_buf());

        assert_eq!(
            startup_history_directory(&options, &crate::display::SuggestEnv::Local).as_deref(),
            Some(directory.path())
        );
        assert_eq!(
            startup_history_directory(
                &options,
                &crate::display::SuggestEnv::Wsl { distro: "Debian".into() }
            ),
            None
        );
        assert_eq!(
            startup_history_directory(
                &options,
                &crate::display::SuggestEnv::Ssh { destination: "example".into() }
            ),
            None
        );
        options.working_directory = None;
        assert_eq!(
            startup_history_directory(&options, &crate::display::SuggestEnv::Local),
            Some(std::path::absolute(std::env::current_dir().unwrap()).unwrap())
        );
    }
}
