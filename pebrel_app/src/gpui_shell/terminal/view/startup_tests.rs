use super::*;
use gpui::{Entity, TestAppContext, VisualTestContext, size};
use gpui_component::Root;
use pebrel_terminal::event::Event;
use std::sync::mpsc::Receiver;

// Keep the terminal entity off the layout tree so tests control each viewport
// and PTY event explicitly, while using real GPUI tasks and terminal parsing.
struct Surface {
    focus: FocusHandle,
}
impl Render for Surface {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div().id("terminal-test-surface").size_full().track_focus(&self.focus)
    }
}

impl TerminalView {
    // 工作区级按键回归复用同一个终端夹具，避免另造一套输入/会话状态。
    pub(crate) fn install_completion_test_session(&mut self) -> Receiver<Msg> {
        let (session, receiver) = session::test_session();
        self.session = Some(session);
        self.error = None;
        self.exited = None;
        self.retain_failed_session = false;
        self.exec_context = None;
        self.suggest.suggest_env = crate::display::SuggestEnv::Wsl { distro: "Debian".into() };
        receiver
    }

    pub(crate) fn install_remote_files_test_session(
        &mut self,
        destination: &str,
        cx: &mut Context<Self>,
    ) -> Receiver<Msg> {
        let receiver = self.install_completion_test_session();
        self.ssh_destination = Some(destination.into());
        self.suggest.suggest_env =
            crate::display::SuggestEnv::Ssh { destination: destination.into() };
        self.cwd.clear();
        self.apply_ssh_stage(crate::ssh_session::SshStage::Ready, cx);
        receiver
    }

    pub(crate) fn remote_files_test_event(&mut self, event: TermEvent, cx: &mut Context<Self>) {
        self.process_event(event, cx);
    }

    pub(crate) fn completion_test_state(
        &self,
    ) -> (String, bool, usize, bool, crate::display::CompletionStyle) {
        (
            self.suggest.screen_line.clone(),
            self.suggest.completion_popup_requested,
            self.suggest.completion_items.len(),
            self.completion_popup_geometry().is_some(),
            self.completion_style,
        )
    }
}

pub(in crate::gpui_shell::terminal) fn open(
    cx: &mut TestAppContext,
) -> (Entity<TerminalView>, &mut VisualTestContext, Receiver<Msg>) {
    open_at(cx, None)
}

#[gpui::test]
fn claude_permission_mode_survives_hooks_snapshot_and_resume(cx: &mut TestAppContext) {
    let (view, window, _receiver) = open(cx);
    view.update(window, |view, cx| {
        view.agent_activity.begin_command(true);
        for (mode, expected) in [
            (Some("bypassPermissions"), "bypassPermissions"),
            (None, "bypassPermissions"),
            (Some("plan"), "plan"),
            (Some("default"), "default"),
        ] {
            let mut payload = serde_json::json!({"hook_event_name":"UserPromptSubmit", "session_id":"saved-claude"});
            if let Some(mode) = mode {
                payload["permission_mode"] = mode.into();
            }
            let wire = format!("pebrel-hook/1 source=claude pane={}\n{payload}", view.pane_id);
            let event = crate::ai_hook::parse_remote_envelope(wire.as_bytes(), Some(view.pane_id)).unwrap();
            assert!(view.handle_ai_hook(&event, cx));
            let snapshot = serde_json::to_vec(&view.session_agent().unwrap()).unwrap();
            let saved: crate::session::AgentSession = serde_json::from_slice(&snapshot).unwrap();
            assert_eq!(saved.resume_command().unwrap(), format!("claude --resume saved-claude --permission-mode {expected}"));
        }
        let old: crate::session::AgentSession = serde_json::from_str(r#"{"source":"claude","session_id":"old"}"#).unwrap();
        assert_eq!(old.resume_command().as_deref(), Some("claude --resume old"));
        let no_id: crate::session::AgentSession = serde_json::from_str(r#"{"source":"claude","permission_mode":"bypassPermissions"}"#).unwrap();
        assert!(no_id.resume_command().is_none());
    });
}

#[gpui::test]
fn print_resume_preserves_the_restricted_claude_session_without_replaying_its_prompt(
    cx: &mut TestAppContext,
) {
    let (view, window, _) = open(cx);
    let snapshot = view.update(window, |view, cx| {
        view.suggest.line_buf = "claude -p 'previous test question' --permission-mode acceptEdits".into();
        view.commit_line(cx);
        let wire = format!("pebrel-hook/1 source=claude pane={}\n{{\"hook_event_name\":\"UserPromptSubmit\",\"session_id\":\"qa-claude\",\"permission_mode\":\"plan\"}}", view.pane_id);
        let event = crate::ai_hook::parse_remote_envelope(wire.as_bytes(), Some(view.pane_id)).unwrap();
        assert!(view.handle_ai_hook(&event, cx));
        let json = serde_json::to_string(&view.session_agent().unwrap()).unwrap();
        assert!(!json.contains("previous test question"));
        view.finish_foreground_command(Some(0), cx);
        assert!(view.active_launch_options.is_none());
        json
    });
    let (next, window, receiver) = open(cx);
    next.update(window, |view, cx| {
        let saved: crate::session::AgentSession = serde_json::from_str(&snapshot).unwrap();
        let mut unknown = saved.clone();
        unknown.session_id = None;
        assert!(unknown.resume_command().is_none());
        view.restore_agent(saved, cx);
        feed(view, b"\x1b]133;A\x07user@host:~$ ");
        view.flush_pending_shell_command(cx);
        let writes: Vec<_> = receiver
            .try_iter()
            .filter_map(|m| match m {
                Msg::Input(bytes) => Some(bytes.into_owned()),
                _ => None,
            })
            .collect();
        assert_eq!(writes.concat(), b"claude -p --resume qa-claude --permission-mode plan ");
        assert!(view.running_program.is_none() && view.pending_runtime_submit.is_none());
        assert_eq!(view.session_agent().unwrap().session_id.as_deref(), Some("qa-claude"));
        view.suggest.last_committed = "echo changed".into();
        view.classify_submitted_command();
        assert!(view.recovery.target.is_none());
    });
}

fn open_at(
    cx: &mut TestAppContext,
    cwd: Option<std::path::PathBuf>,
) -> (Entity<TerminalView>, &mut VisualTestContext, Receiver<Msg>) {
    cx.update(|cx| {
        gpui_component::init(cx);
        cx.set_global(Settings::load(pebrel_settings::ThemeName::Nord));
    });
    let mut result = None;
    let (_, window) = cx.add_window_view(|window, cx| {
        let view = cx.new(|cx| {
            TerminalView::new(
                42,
                (80, 24),
                TerminalLaunch::Local {
                    cwd,
                    shell: Some(pebrel_terminal::tty::Shell::new(
                        "pebrel-test-missing-shell-executable".into(),
                        vec![],
                    )),
                    shell_name: None,
                },
                window,
                cx,
            )
        });
        let receiver = view.update(cx, |view, _| view.install_completion_test_session());
        // 测试直接发送按键前也需聚焦终端；只挂接焦点，不让真实布局改变手动设置的网格。
        let focus = view.read(cx).focus_handle.clone();
        window.focus(&focus, cx);
        result = Some((view, receiver));
        Root::new(cx.new(|_| Surface { focus }), window, cx)
    });
    let (view, receiver) = result.unwrap();
    (view, window, receiver)
}

pub(super) fn feed(view: &mut TerminalView, bytes: &[u8]) {
    let mut term = view.session.as_ref().unwrap().term.lock();
    let mut parser = pebrel_terminal::vte::ansi::Processor::<
        pebrel_terminal::vte::ansi::StdSyncHandler,
    >::default();
    parser.advance(&mut *term, bytes);
}

#[gpui::test]
fn clear_screen_clears_history_and_redraws_only_through_the_integration_key(
    cx: &mut TestAppContext,
) {
    let (view, cx, receiver) = open(cx);
    // (prompt, ready, redraw)：redraw 是独立于 query 的显式能力。命令运行
    // 中、无任何声明、以及 2.5.3 旧集成的 query-only 会话（ready 有、
    // redraw 缺席——键在旧 shell 里未绑定）都不发任何字节（应用侧光标归
    // 顶）；只有 `pebrel_editor_redraw` 声明的提示符才发 `\e[46~`。任何状
    // 态都绝不发 ^L——无论清屏快捷键绑定在哪个键上，^L 都会执行 shell 里
    // 用户对 Ctrl+L 的任意重绑定（审查裁定 2026-11-12）。
    for (prompt, ready, redraw) in
        [(false, false, false), (true, false, false), (true, true, false), (true, true, true)]
    {
        view.update(cx, |view, cx| {
            if ready || redraw {
                view.process_event(
                    TermEvent::UserVar {
                        name: "pebrel_shell".into(),
                        value: "bash:clear-fixture".into(),
                    },
                    cx,
                );
            }
            if ready {
                view.process_event(
                    TermEvent::UserVar {
                        name: "pebrel_editor_ready".into(),
                        value: "bash:clear-fixture".into(),
                    },
                    cx,
                );
            }
            if redraw {
                view.process_event(
                    TermEvent::UserVar {
                        name: "pebrel_editor_redraw".into(),
                        value: "bash:clear-fixture".into(),
                    },
                    cx,
                );
            }
            for _ in 0..40 {
                feed(view, b"previous output\r\n");
            }
            {
                let mut term = view.session.as_ref().unwrap().term.lock();
                assert!(term.history_size() > 0);
                term.selection = Some(Selection::new(
                    SelectionType::Simple,
                    TermPoint::new(Line(0), Column(0)),
                    Side::Left,
                ));
                if prompt {
                    term.nebula_add_prompt_mark();
                } else {
                    term.nebula_end_prompt();
                }
            }
            receiver.try_iter().for_each(drop);
            view.clear_screen(cx);
            let term = view.session.as_ref().unwrap().term.lock();
            assert_eq!(term.history_size(), 0);
            assert_eq!(term.grid().display_offset(), 0);
            assert!(term.selection.is_none());
            assert!(term.grid().display_iter().all(|cell| cell.c == ' '));
            if !prompt || !redraw {
                assert_eq!(term.grid().cursor.point, TermPoint::new(Line(0), Column(0)));
            }
        });
        let writes: Vec<_> = receiver
            .try_iter()
            .filter_map(|message| match message {
                Msg::Input(bytes) => Some(bytes.into_owned()),
                _ => None,
            })
            .collect();
        let expected = if prompt && redraw { vec![b"\x1b[46~".to_vec()] } else { vec![] };
        assert_eq!(writes, expected, "prompt={prompt} ready={ready} redraw={redraw}");
        assert!(writes.iter().all(|bytes| !bytes.contains(&0x0c)), "{writes:?}");
    }
}

#[gpui::test]
fn clear_screen_sends_the_owned_powershell_chord_for_pwsh(cx: &mut TestAppContext) {
    let (view, cx, receiver) = open(cx);
    view.update(cx, |view, cx| {
        view.process_event(
            TermEvent::UserVar { name: "pebrel_shell".into(), value: "pwsh:clear-fixture".into() },
            cx,
        );
        view.process_event(
            TermEvent::UserVar {
                name: "pebrel_editor_ready".into(),
                value: "pwsh:clear-fixture".into(),
            },
            cx,
        );
        view.process_event(
            TermEvent::UserVar {
                name: "pebrel_editor_redraw".into(),
                value: "pwsh:clear-fixture".into(),
            },
            cx,
        );
        feed(view, b"previous output\r\n");
        view.session.as_ref().unwrap().term.lock().nebula_add_prompt_mark();
        receiver.try_iter().for_each(drop);
        view.clear_screen(cx);
    });
    let writes: Vec<_> = receiver
        .try_iter()
        .filter_map(|message| match message {
            Msg::Input(bytes) => Some(bytes.into_owned()),
            _ => None,
        })
        .collect();
    let expected = view.read_with(cx, |view, _| {
        let key = gpui::Keystroke::parse("ctrl-shift-f9").unwrap();
        vec![keymap::encode(&key, &view.term_mode()).unwrap()]
    });
    assert_eq!(writes, expected);
    assert!(writes.iter().all(|bytes| !bytes.contains(&0x0c)), "{writes:?}");
}

#[gpui::test]
fn clear_screen_forgets_redraw_ownership_when_revoked(cx: &mut TestAppContext) {
    let (view, cx, receiver) = open(cx);
    view.update(cx, |view, cx| {
        for (name, value) in [
            ("pebrel_shell", "bash:rebind-fixture"),
            ("pebrel_editor_ready", "bash:rebind-fixture"),
            ("pebrel_editor_redraw", "bash:rebind-fixture"),
        ] {
            view.process_event(TermEvent::UserVar { name: name.into(), value: value.into() }, cx);
        }
        feed(view, b"previous output\r\n");
        view.session.as_ref().unwrap().term.lock().nebula_add_prompt_mark();
        receiver.try_iter().for_each(drop);
        view.clear_screen(cx);
        assert_eq!(
            receiver
                .try_iter()
                .filter_map(|message| match message {
                    Msg::Input(bytes) => Some(bytes.into_owned()),
                    _ => None,
                })
                .collect::<Vec<_>>(),
            vec![b"\x1b[46~".to_vec()]
        );
        // 同一会话内用户重绑了 chord:下一个提示符的撤销上报（空值）让视图
        // 忘掉所有权,再清屏退回应用侧光标归顶,不向已不属于集成的键发字节。
        view.process_event(
            TermEvent::UserVar { name: "pebrel_editor_redraw".into(), value: String::new() },
            cx,
        );
        receiver.try_iter().for_each(drop);
        view.clear_screen(cx);
        let term = view.session.as_ref().unwrap().term.lock();
        assert_eq!(term.grid().cursor.point, TermPoint::new(Line(0), Column(0)));
    });
    let writes: Vec<_> = receiver
        .try_iter()
        .filter_map(|message| match message {
            Msg::Input(bytes) => Some(bytes.into_owned()),
            _ => None,
        })
        .collect();
    assert_eq!(writes, Vec::<Vec<u8>>::new());
    assert!(writes.iter().all(|bytes| !bytes.contains(&0x0c)), "{writes:?}");
}

#[gpui::test]
fn clear_screen_keeps_alternate_screen_and_primary_history(cx: &mut TestAppContext) {
    let (view, cx, receiver) = open(cx);
    view.update(cx, |view, cx| {
        for _ in 0..40 {
            feed(view, b"primary output\r\n");
        }
        let history = view.session.as_ref().unwrap().term.lock().history_size();
        assert!(history > 0);
        feed(view, b"\x1b[?1049hfull-screen application");
        let before = {
            let term = view.session.as_ref().unwrap().term.lock();
            (
                term.grid().cursor.point,
                term.grid().display_iter().map(|cell| cell.c).collect::<String>(),
            )
        };
        receiver.try_iter().for_each(drop);
        view.clear_screen(cx);
        {
            let term = view.session.as_ref().unwrap().term.lock();
            assert!(term.mode().contains(TermMode::ALT_SCREEN));
            assert_eq!(
                before,
                (
                    term.grid().cursor.point,
                    term.grid().display_iter().map(|cell| cell.c).collect::<String>()
                )
            );
        }
        assert!(receiver.try_iter().all(|message| !matches!(message, Msg::Input(_))));
        feed(view, b"\x1b[?1049l");
        assert_eq!(view.session.as_ref().unwrap().term.lock().history_size(), history);
    });
}

fn refresh_completion_from_grid(view: &mut TerminalView, cx: &mut Context<TerminalView>) {
    let (line, anchor) = {
        let term = view.session.as_ref().unwrap().term.lock();
        let cursor = term.grid().cursor.point;
        let line = crate::display::nebula_prompt_line_from_raw_grid(
            &term,
            cursor,
            &view.suggest.line_buf,
            &view.suggest.suggest_env,
        )
        .or_else(|| {
            view.suggest
                .completion_popup_requested
                .then(|| view.suggest.completion_prefix_from_raw_grid(&term, cursor))
                .flatten()
        })
        .map(|line| line.input);
        (line, Some((cursor.line.0 as usize, cursor.column.0)))
    };
    view.refresh_suggestion_from_snapshot(line, anchor, cx);
}

#[gpui::test]
fn command_history_clear_invalidates_other_windows_and_cancels_pending_results(
    cx: &mut TestAppContext,
) {
    use crate::gpui_shell::completion_history::ClearState;
    let (first, window, _first_input) = open(cx);
    window.run_until_parked();
    first.update(window, |view, _| {
        view.suggest.begin_completion_query("old query".into(), false);
        view.suggest.suggestion = "old recorded command".into();
        view.suggest.completion_popup_requested = true;
    });
    let (second, window, _second_input) = open(cx);
    window.run_until_parked();
    let cancellation = second.update(window, |view, cx| {
        view.ghost_enabled = true;
        view.completion_style = crate::display::CompletionStyle::Hybrid;
        view.refresh_suggestion_from_snapshot(Some("systemc".into()), Some((0, 7)), cx);
        let cancellation = view.suggestion_task.as_ref().unwrap().cancellation();
        cx.set_global(ClearState::Finished(Ok(())));
        cancellation
    });
    window.run_until_parked();
    assert!(cancellation.is_cancelled());
    for view in [first, second] {
        view.read_with(window, |view, _| {
            assert!(view.suggestion_task.is_none());
            assert!(view.suggest.suggestion.is_empty());
            assert!(!view.suggest.completion_query_matches("old query"));
            assert!(view.suggest.completion_items.is_empty());
            assert!(!view.suggest.completion_popup_requested);
        });
    }
}

#[gpui::test]
fn git_completion_real_repository_reaches_all_modes_and_preserves_quoted_edits(
    cx: &mut TestAppContext,
) {
    use crate::display::CompletionStyle;
    let repository = crate::git_completion::tests::repository();
    for mode in [CompletionStyle::Inline, CompletionStyle::Popup, CompletionStyle::Hybrid] {
        for line in
            ["git switch feature/中", "git switch \"feature/中\"", "git switch \"feature/中"]
        {
            let (view, window, receiver) = open_at(cx, Some(repository.path().to_owned()));
            view.update(window, |view, cx| {
                view.exec_context = Some(crate::runtime_exec::PaneExecContext::from_pty_options(
                    &pebrel_terminal::tty::Options {
                        shell: Some(pebrel_terminal::tty::Shell::new("pwsh".into(), vec![])),
                        working_directory: Some(repository.path().to_owned()),
                        ..Default::default()
                    },
                ));
                view.suggest.suggest_env = crate::display::SuggestEnv::Local;
                view.ghost_enabled = true;
                view.completion_style = mode;
                feed(view, format!("❯ {line}").as_bytes());
                refresh_completion_from_grid(view, cx);
            });
            window.run_until_parked();
            view.update(window, |view, _| {
                assert!(
                    !view.suggest.suggestion.is_empty() || !view.suggest.completion_items.is_empty(),
                    "missing Git candidate before acceptance: mode={mode:?} input={line:?} captured={:?} env={:?} cwd={:?} cache={:?}",
                    view.suggest.screen_line, view.suggest.suggest_env, view.suggest.cwd,
                    view.completion_session,
                );
            });
            if mode == CompletionStyle::Hybrid {
                window.update(|window, cx| {
                    view.update(cx, |view, cx| {
                        assert!(!view.suggest.suggestion.is_empty());
                        view.on_terminal_tab(&TerminalTab, window, cx);
                    })
                });
                window.run_until_parked();
                assert!(
                    receiver.try_iter().all(|message| !matches!(message, Msg::Input(_))),
                    "Tab opens without writing to the shell"
                );
            }
            window.update(|window, cx| {
                view.update(cx, |view, cx| {
                    if mode == CompletionStyle::Hybrid {
                        assert_eq!(view.suggest.completion_items[0].label, "feature/中文");
                        assert!(view.handle_completion_key("enter", cx));
                    } else {
                        view.on_terminal_tab(&TerminalTab, window, cx);
                    }
                })
            });
            let input: Vec<u8> = receiver
                .try_iter()
                .filter_map(|message| match message {
                    Msg::Input(bytes) => Some(bytes.into_owned()),
                    _ => None,
                })
                .flatten()
                .collect();
            assert!(!input.is_empty(), "a real Git candidate must reach PTY input");
            assert!(
                !input.contains(&b'\r') && !input.contains(&b'\n'),
                "acceptance never executes"
            );
            let mut accepted = line.to_owned();
            for ch in String::from_utf8(input).unwrap().chars() {
                if matches!(ch, '\x08' | '\x7f') {
                    accepted.pop();
                } else {
                    accepted.push(ch);
                }
            }
            assert_eq!(
                accepted,
                if line.contains('"') {
                    "git switch \"feature/中文\""
                } else {
                    "git switch feature/中文"
                }
            );
        }
    }
}

#[gpui::test]
fn git_completion_rejects_previous_directory_and_remote_context(cx: &mut TestAppContext) {
    let repository = crate::git_completion::tests::repository();
    let other = tempfile::tempdir().unwrap();
    let (view, window, _) = open_at(cx, Some(repository.path().to_owned()));
    view.update(window, |view, cx| {
        view.exec_context = Some(crate::runtime_exec::PaneExecContext::from_pty_options(
            &pebrel_terminal::tty::Options {
                working_directory: Some(repository.path().to_owned()),
                ..Default::default()
            },
        ));
        view.suggest.suggest_env = crate::display::SuggestEnv::Local;
        view.ghost_enabled = true;
        view.completion_style = crate::display::CompletionStyle::Inline;
        feed(view, "❯ git switch fe".as_bytes());
        refresh_completion_from_grid(view, cx);
        let cancellation = view.suggestion_task.as_ref().unwrap().cancellation();
        view.suggest.cwd = other.path().to_string_lossy().into_owned();
        refresh_completion_from_grid(view, cx);
        assert!(cancellation.is_cancelled());
    });
    window.run_until_parked();
    view.update(window, |view, cx| {
        assert!(view.suggest.suggestion.is_empty());
        assert!(view.suggest.completion_items.is_empty());
        view.suggest.cwd = repository.path().to_string_lossy().into_owned();
        view.suggest.suggest_env =
            crate::display::SuggestEnv::Ssh { destination: "completion-test.invalid".into() };
        refresh_completion_from_grid(view, cx);
    });
    window.run_until_parked();
    view.update(window, |view, _| {
        assert!(view.suggest.suggestion.is_empty(), "host branches cannot leak into SSH");
        assert!(view.suggest.suggestion_edit.is_none());
    });
}

#[gpui::test]
fn issue_353_initial_directory_reaches_completion_and_tab_writes_the_suffix(
    cx: &mut TestAppContext,
) {
    let directory = tempfile::tempdir().unwrap();
    std::fs::write(directory.path().join("issue353-file.txt"), b"").unwrap();
    let (view, window, receiver) = open_at(cx, Some(directory.path().to_path_buf()));
    window.update(|window, cx| {
        view.update(cx, |view, cx| {
            assert_eq!(view.suggest.cwd, directory.path().to_string_lossy());
            view.suggest.suggest_env = crate::display::SuggestEnv::Local;
            view.ghost_enabled = true;
            view.completion_style = crate::display::CompletionStyle::Inline;
            feed(view, "❯ cat issue353-f".as_bytes());
            refresh_completion_from_grid(view, cx);
        });
    });
    window.run_until_parked();
    window.update(|window, cx| {
        view.update(cx, |view, cx| {
            assert_eq!(view.suggest.suggestion, "ile.txt");
            view.on_terminal_tab(&TerminalTab, window, cx);
            let input: Vec<u8> = receiver
                .try_iter()
                .filter_map(|msg| match msg {
                    Msg::Input(bytes) => Some(bytes.into_owned()),
                    _ => None,
                })
                .flatten()
                .collect();
            assert_eq!(input, b"ile.txt", "Tab accepts without executing the command");
        });
    });
}

#[gpui::test]
fn issue_353_history_uses_echoed_command_and_refreshes_on_all_platforms(cx: &mut TestAppContext) {
    let (view, window, _) = open(cx);
    view.update(window, |view, cx| {
        let scope = crate::nebula_history::HistoryScope::Wsl("issue353-history".into());
        view.suggest.suggest_env = crate::display::SuggestEnv::Shell { scope: scope.clone() };
        view.suggest.line_buf = "cd wrong-mirror".into();
        feed(view, "❯ cd Downloads".as_bytes());
        view.commit_line(cx);
        assert_eq!(suggest::history_hint_for_test(&scope, "cd ").as_deref(), Some("Downloads"));
        feed(view, "\r\n❯ cd ".as_bytes());
        view.ghost_enabled = true;
        view.completion_style = crate::display::CompletionStyle::Inline;
        refresh_completion_from_grid(view, cx);
    });
    window.run_until_parked();
    view.update(window, |view, _| assert_eq!(view.suggest.suggestion, "Downloads"));
}

#[gpui::test]
fn nested_path_completion_after_native_tab_keeps_the_shell_in_control(cx: &mut TestAppContext) {
    use gpui::EntityInputHandler as _;
    let (view, window, receiver) = open(cx);
    window.update(|window, cx| {
        view.update(cx, |view, cx| {
            view.suggest.suggest_env = crate::display::SuggestEnv::Local;
            view.completion_style = crate::display::CompletionStyle::Inline;
            // Some shell integrations report prompt start without OSC 133;B.
            view.session.as_ref().unwrap().term.lock().nebula_add_prompt_mark();
            feed(view, b"> ");
            view.ghost_enabled = false;
            view.replace_text_in_range(None, "cd lin", window, cx);
            feed(view, b"cd lin");
            view.on_terminal_tab(&TerminalTab, window, cx);
            assert!(view.suggest.line_buf.is_empty());
            // The shell completed the parent directory; only subsequent typing
            // is present in the mirror when Pebrel next considers a suggestion.
            feed(view, b"gting/");
            view.ghost_enabled = true;
            view.replace_text_in_range(None, "li", window, cx);
            feed(view, b"li");
            refresh_completion_from_grid(view, cx);
            assert!(view.suggest.screen_line.is_empty(), "a path suffix is not a command line");
        })
    });
    window.run_until_parked();
    window.update(|window, cx| {
        view.update(cx, |view, cx| {
            assert!(view.suggest.suggestion.is_empty());
            assert!(view.suggest.completion_items.is_empty());
            view.on_terminal_tab(&TerminalTab, window, cx);
        })
    });
    // A prompt marker may precede its editor capability report. Let the normal
    // bounded query fallback deliver Tab when this shell never reports one.
    window.run_until_parked();
    window.executor().advance_clock(std::time::Duration::from_secs(1));
    window.run_until_parked();
    let input: Vec<u8> = receiver
        .try_iter()
        .filter_map(|message| match message {
            Msg::Input(bytes) => Some(bytes.into_owned()),
            _ => None,
        })
        .flatten()
        .collect();
    assert_eq!(input, b"cd lin\tli\t", "both Tabs must reach the native editor unchanged");
}

#[gpui::test]
fn completion_never_accepts_a_candidate_for_partial_pty_echo(cx: &mut TestAppContext) {
    use gpui::EntityInputHandler as _;
    let directory = tempfile::tempdir().unwrap();
    std::fs::write(directory.path().join("echo-candidate.txt"), b"").unwrap();
    let (view, window, receiver) = open_at(cx, Some(directory.path().to_owned()));
    window.update(|window, cx| {
        view.update(cx, |view, cx| {
            view.suggest.suggest_env = crate::display::SuggestEnv::Local;
            view.ghost_enabled = true;
            view.completion_style = crate::display::CompletionStyle::Inline;
            feed(view, "❯ ".as_bytes());
            refresh_completion_from_grid(view, cx);
            view.replace_text_in_range(None, "cat echo-ca", window, cx);
            feed(view, b"cat echo-c");
            refresh_completion_from_grid(view, cx);
        })
    });
    window.run_until_parked();
    view.update(window, |view, cx| {
        assert!(view.suggest.suggestion.is_empty(), "the last sent character is still in flight");
        assert!(view.suggest.completion_items.is_empty());
        feed(view, b"a");
        refresh_completion_from_grid(view, cx);
    });
    window.run_until_parked();
    window.update(|window, cx| {
        view.update(cx, |view, cx| {
            assert_eq!(view.suggest.suggestion, "ndidate.txt");
            view.on_terminal_tab(&TerminalTab, window, cx);
        })
    });
    let input: Vec<u8> = receiver
        .try_iter()
        .filter_map(|message| match message {
            Msg::Input(bytes) => Some(bytes.into_owned()),
            _ => None,
        })
        .flatten()
        .collect();
    assert_eq!(input, b"cat echo-candidate.txt");
}

#[gpui::test]
fn completion_mode_hybrid_lists_without_writing_and_cancels_pending_results(
    cx: &mut TestAppContext,
) {
    let directory = tempfile::tempdir().unwrap();
    std::fs::write(directory.path().join("mode-candidate.txt"), b"").unwrap();
    std::fs::write(directory.path().join("mode-choice.txt"), b"").unwrap();
    crate::completion::record_command(
        &crate::nebula_history::HistoryScope::Local,
        "nvim mode-cached.txt",
        directory.path().to_str().unwrap(),
    );
    let (view, window, receiver) = open_at(cx, Some(directory.path().to_path_buf()));
    view.update(window, |view, cx| {
        view.suggest.suggest_env = crate::display::SuggestEnv::Local;
        view.ghost_enabled = true;
        view.completion_style = crate::display::CompletionStyle::Hybrid;
        feed(view, "❯ nvim mode-c".as_bytes());
        refresh_completion_from_grid(view, cx);
    });
    window.run_until_parked();
    view.update(window, |view, cx| {
        assert_eq!(view.suggest.suggestion, "andidate.txt");
        assert!(view.suggest.completion_items.is_empty());
        assert!(view.handle_completion_key("tab", cx));
        assert!(view.suggest.completion_popup_requested);
        assert!(view.handle_completion_key("escape", cx));
    });
    window.run_until_parked();
    view.update(window, |view, cx| {
        assert!(view.suggest.completion_items.is_empty(), "Esc cancels pending list results");
        refresh_completion_from_grid(view, cx);
    });
    window.run_until_parked();
    window.update(|window, cx| {
        view.update(cx, |view, cx| {
            assert_eq!(view.suggest.suggestion, "andidate.txt");
            view.on_terminal_tab(&TerminalTab, window, cx);
        });
    });
    window.run_until_parked();
    assert!(
        receiver.try_iter().all(|message| !matches!(message, Msg::Input(_))),
        "Tab only opens the list"
    );
    view.update(window, |view, cx| {
        assert_eq!(view.suggest.completion_items[0].insert, "andidate.txt");
        assert_eq!(view.suggest.completion_items[1].insert, "hoice.txt");
        assert_eq!(view.suggest.completion_items.len(), 2);
        assert_eq!(view.suggest.completion_selected, Some(0));
        assert!(view.handle_completion_key("tab", cx));
        assert_eq!(view.suggest.completion_selected, Some(1));
        assert!(view.handle_completion_key("tab", cx));
        assert_eq!(view.suggest.completion_selected, Some(0));
        crate::display::nebula_input_char(&mut view.suggest, 'a');
        feed(view, b"a");
        refresh_completion_from_grid(view, cx);
    });
    window.run_until_parked();
    view.update(window, |view, cx| {
        assert!(view.suggest.completion_popup_requested, "typing keeps the requested list open");
        assert_eq!(view.suggest.completion_items[0].insert, "ndidate.txt");
        assert!(view.handle_completion_key("enter", cx));
        assert!(!view.suggest.completion_popup_requested);
    });
    let input: Vec<u8> = receiver
        .try_iter()
        .filter_map(|message| match message {
            Msg::Input(bytes) => Some(bytes.into_owned()),
            _ => None,
        })
        .flatten()
        .collect();
    assert_eq!(input, b"ndidate.txt", "acceptance must not execute a command");
}

#[gpui::test]
fn completion_mode_switch_invalidates_a_pending_list_and_right_accepts_inline(
    cx: &mut TestAppContext,
) {
    let (view, window, receiver) = open(cx);
    view.update(window, |view, cx| {
        view.ghost_enabled = true;
        view.completion_style = crate::display::CompletionStyle::Hybrid;
        view.refresh_suggestion_from_snapshot(Some("systemc".into()), Some((0, 7)), cx);
        let inline_request = view.suggestion_task.as_ref().unwrap().cancellation();
        view.handle_completion_key("tab", cx);
        assert!(inline_request.is_cancelled());
        let list_request = view.suggestion_task.as_ref().unwrap().cancellation();
        cx.global_mut::<Settings>().completion_style = crate::display::CompletionStyle::Inline;
        cx.global_mut::<Settings>().ghost = true;
        view.apply_settings(cx);
        assert!(list_request.is_cancelled());
        assert!(view.suggestion_task.is_none());
    });
    window.run_until_parked();
    view.update(window, |view, cx| {
        assert!(!view.suggest.completion_popup_requested);
        assert!(view.suggest.completion_items.is_empty());
        cx.global_mut::<Settings>().completion_style = crate::display::CompletionStyle::Hybrid;
        view.apply_settings(cx);
        view.refresh_suggestion_from_snapshot(Some("systemc".into()), Some((0, 7)), cx);
    });
    window.run_until_parked();
    view.update(window, |view, cx| assert!(view.handle_completion_key("right", cx)));
    let input: Vec<u8> = receiver
        .try_iter()
        .filter_map(|message| match message {
            Msg::Input(bytes) => Some(bytes.into_owned()),
            _ => None,
        })
        .flatten()
        .collect();
    assert_eq!(input, b"tl");
}

#[gpui::test]
fn completion_mode_list_tab_accepts_first_candidate_and_ime_keeps_the_key(cx: &mut TestAppContext) {
    let (view, window, receiver) = open(cx);
    view.update(window, |view, cx| {
        view.ghost_enabled = true;
        view.completion_style = crate::display::CompletionStyle::Popup;
        feed(view, "❯ systemc".as_bytes());
        refresh_completion_from_grid(view, cx);
    });
    window.run_until_parked();
    window.update(|window, cx| {
        view.update(cx, |view, cx| {
            assert_eq!(view.suggest.completion_selected, None);
            assert_eq!(view.suggest.completion_items[0].insert, "tl");
            view.marked_text = Some("输入法".into());
            view.on_terminal_tab(&TerminalTab, window, cx);
            assert!(receiver.try_iter().all(|message| !matches!(message, Msg::Input(_))));
            assert_eq!(view.suggest.completion_selected, None);
            view.marked_text = None;
            view.on_terminal_tab(&TerminalTab, window, cx);
            assert!(view.suggest.completion_items.is_empty());
        });
    });
    let input: Vec<u8> = receiver
        .try_iter()
        .filter_map(|message| match message {
            Msg::Input(bytes) => Some(bytes.into_owned()),
            _ => None,
        })
        .flatten()
        .collect();
    assert_eq!(input, b"tl", "the first Tab inserts without navigation or command execution");
}

#[gpui::test]
fn issue_358_history_popup_matches_a_command_prefix_without_a_trailing_space(
    cx: &mut TestAppContext,
) {
    let (view, window, receiver) = open(cx);
    view.update(window, |view, cx| {
        let scope = crate::nebula_history::HistoryScope::Wsl("issue358-popup".into());
        view.suggest.suggest_env = crate::display::SuggestEnv::Shell { scope };
        for command in ["cls;calc", "cls;notepad"] {
            feed(view, format!("\x1b[2J\x1b[H❯ {command}").as_bytes());
            view.commit_line(cx);
            view.process_event(Event::CommandStart, cx);
            view.process_event(
                Event::CommandDone { exit_code: Some(0), empty_prompt_zone: false },
                cx,
            );
        }
        feed(view, "\x1b[2J\x1b[H❯ cls".as_bytes());
        view.ghost_enabled = true;
        view.completion_style = crate::display::CompletionStyle::Popup;
        refresh_completion_from_grid(view, cx);
    });
    window.run_until_parked();
    window.update(|window, cx| {
        view.update(cx, |view, cx| {
            assert_eq!(view.suggest.screen_line, "cls");
            assert!(view.suggest.suggestion.is_empty());
            let candidates: Vec<_> =
                view.suggest.completion_items.iter().map(|item| item.insert.as_str()).collect();
            assert_eq!(candidates, [";notepad", ";calc"]);
            view.on_key_down(
                &KeyDownEvent {
                    keystroke: gpui::Keystroke::parse("down").unwrap(),
                    is_held: false,
                    prefer_character_input: false,
                },
                window,
                cx,
            );
            assert_eq!(view.suggest.completion_selected, Some(0));
            view.on_key_down(
                &KeyDownEvent {
                    keystroke: gpui::Keystroke::parse("tab").unwrap(),
                    is_held: false,
                    prefer_character_input: false,
                },
                window,
                cx,
            );
            let input: Vec<u8> = receiver
                .try_iter()
                .filter_map(|message| match message {
                    Msg::Input(bytes) => Some(bytes.into_owned()),
                    _ => None,
                })
                .flatten()
                .collect();
            assert_eq!(input, b";notepad", "accept the candidate without submitting the command");
        });
    });
}

#[gpui::test]
fn hybrid_tab_opens_history_behind_native_prediction_without_writing(cx: &mut TestAppContext) {
    let (view, window, receiver) = open(cx);
    view.update(window, |view, cx| {
        let scope = crate::nebula_history::HistoryScope::Wsl("issue358-prediction".into());
        view.suggest.suggest_env = crate::display::SuggestEnv::Shell { scope };
        for command in ["cls;calc", "cls;notepad"] {
            feed(view, format!("\x1b[2J\x1b[H❯ {command}").as_bytes());
            view.commit_line(cx);
            view.process_event(Event::CommandStart, cx);
            view.process_event(
                Event::CommandDone { exit_code: Some(0), empty_prompt_zone: false },
                cx,
            );
        }
        view.ghost_enabled = true;
        view.completion_style = crate::display::CompletionStyle::Hybrid;
        feed(view, "\x1b[2J\x1b[H❯ ".as_bytes());
        refresh_completion_from_grid(view, cx);
        crate::display::nebula_input_text(&mut view.suggest, "cls");
        feed(view, b"cls\x1b[90m;notepad\x1b[0m\x1b[8D");
        refresh_completion_from_grid(view, cx);
        assert!(view.suggest.screen_line.is_empty(), "normal capture rejects shell prediction");
    });
    window.update(|window, cx| {
        view.update(cx, |view, cx| view.on_terminal_tab(&TerminalTab, window, cx));
    });
    window.run_until_parked();
    view.update(window, |view, cx| {
        assert_eq!(view.suggest.screen_line, "cls");
        assert_eq!(view.suggest.completion_items.len(), 2);
        assert!(receiver.try_iter().all(|message| !matches!(message, Msg::Input(_))));
        refresh_completion_from_grid(view, cx);
        assert!(view.suggest.completion_popup_requested, "the next frame keeps the list open");
    });
    window.update(|window, cx| {
        view.update(cx, |view, cx| {
            view.on_key_down(
                &KeyDownEvent {
                    keystroke: gpui::Keystroke::parse("enter").unwrap(),
                    is_held: false,
                    prefer_character_input: false,
                },
                window,
                cx,
            );
        });
    });
    let input: Vec<u8> = receiver
        .try_iter()
        .filter_map(|message| match message {
            Msg::Input(bytes) => Some(bytes.into_owned()),
            _ => None,
        })
        .flatten()
        .collect();
    assert_eq!(input, b";notepad", "acceptance excludes the prediction and never submits");
}

#[gpui::test]
fn hybrid_tab_with_a_native_editor_queries_it_instead_of_the_mirror(cx: &mut TestAppContext) {
    let (view, window, receiver) = open(cx);
    view.update(window, |view, cx| {
        view.ghost_enabled = true;
        view.completion_style = crate::display::CompletionStyle::Hybrid;
        view.completion_editor.advertise("fixture");
        feed(view, "❯ ".as_bytes());
        view.session.as_ref().unwrap().term.lock().nebula_add_prompt_mark();
        refresh_completion_from_grid(view, cx);
        crate::display::nebula_input_text(&mut view.suggest, "cls");
        feed(view, b"cls\x1b[90m;notepad\x1b[0m\x1b[8D");
        refresh_completion_from_grid(view, cx);
        {
            let term = view.session.as_ref().unwrap().term.lock();
            let cursor = term.grid().cursor.point;
            assert!(view.suggest.completion_prefix_from_raw_grid(&term, cursor).is_some());
        }
    });
    window.update(|window, cx| {
        view.update(cx, |view, cx| view.on_terminal_tab(&TerminalTab, window, cx));
    });
    view.update(window, |view, _| {
        assert!(view.completion_editor.is_querying());
        assert!(view.suggest.screen_line.is_empty(), "the mirror does not answer first");
        assert_eq!(
            receiver.try_iter().filter(|message| matches!(message, Msg::Input(_))).count(),
            1,
            "only the native editor query reaches the PTY"
        );
    });
    window.update(|window, cx| {
        view.update(cx, |view, cx| view.on_terminal_tab(&TerminalTab, window, cx));
    });
    view.update(window, |view, _| {
        assert!(view.completion_editor.is_querying());
        assert!(receiver.try_iter().all(|message| !matches!(message, Msg::Input(_))));
    });
}

#[gpui::test]
fn hybrid_tab_yields_after_cursor_edit_or_history_even_when_typed_prefix_matches(
    cx: &mut TestAppContext,
) {
    for key in ["home", "up", "ctrl-r"] {
        let (view, window, receiver) = open(cx);
        window.update(|window, cx| {
            view.update(cx, |view, cx| {
                view.ghost_enabled = true;
                view.completion_style = crate::display::CompletionStyle::Hybrid;
                crate::display::nebula_input_text(&mut view.suggest, "existing");
                feed(view, "❯ existing".as_bytes());
                refresh_completion_from_grid(view, cx);
                view.on_key_down(
                    &KeyDownEvent {
                        keystroke: gpui::Keystroke::parse(key).unwrap(),
                        is_held: false,
                        prefer_character_input: false,
                    },
                    window,
                    cx,
                );
                receiver.try_iter().for_each(drop);
                // A frame before the control key echoes must not restore trust.
                refresh_completion_from_grid(view, cx);
                crate::display::nebula_input_text(&mut view.suggest, "cls");
                feed(view, "\x1b[2J\x1b[H❯ clsexisting\x1b[8D".as_bytes());
                refresh_completion_from_grid(view, cx);
                view.on_terminal_tab(&TerminalTab, window, cx);
                assert!(!view.suggest.completion_popup_requested, "{key} invalidates mirror trust");
                assert!(receiver.try_iter().any(|message| matches!(message, Msg::Input(_))));
            });
        });
    }
}

#[gpui::test]
fn native_shell_suggestion_and_zellij_alternate_screen_keep_their_input(cx: &mut TestAppContext) {
    let (view, window, receiver) = open(cx);
    window.update(|window, cx| {
        view.update(cx, |view, cx| {
            view.ghost_enabled = true;
            view.completion_style = crate::display::CompletionStyle::Hybrid;
            // Shell 自己绘制的灰字在光标后，不能被当成已经接受的输入。
            feed(view, "❯ echo native_hint\x1b[11D".as_bytes());
            refresh_completion_from_grid(view, cx);
            assert!(view.suggest.suggestion.is_empty());
            assert!(view.suggest.completion_items.is_empty());
            // Zellij 已进入备用屏时，即使上一帧有建议也不能截获它的按键。
            feed(view, b"\x1b[?1049h");
            for (combo, expected) in [("tab", b"\t".as_slice()), ("ctrl-p", b"\x10".as_slice())] {
                view.suggest.suggestion = "stale suggestion".into();
                let event = KeyDownEvent {
                    keystroke: gpui::Keystroke::parse(combo).unwrap(),
                    is_held: false,
                    prefer_character_input: false,
                };
                view.on_key_down(&event, window, cx);
                let input: Vec<u8> = receiver
                    .try_iter()
                    .filter_map(|msg| match msg {
                        Msg::Input(bytes) => Some(bytes.into_owned()),
                        _ => None,
                    })
                    .flatten()
                    .collect();
                assert_eq!(input, expected, "{combo}");
            }
        });
    });
}

#[gpui::test]
fn pending_completion_cannot_restore_hints_after_input_or_cancellation(cx: &mut TestAppContext) {
    let (view, window, _) = open(cx);
    view.update(window, |view, cx| {
        view.ghost_enabled = true;
        view.completion_style = crate::display::CompletionStyle::Inline;
        view.refresh_suggestion_from_snapshot(Some("systemc".into()), Some((0, 7)), cx);
        crate::display::nebula_input_char(&mut view.suggest, 'x');
    });
    window.run_until_parked();
    view.update(window, |view, cx| {
        assert!(view.suggest.suggestion.is_empty());
        view.refresh_suggestion_from_snapshot(Some("gre".into()), Some((0, 3)), cx);
        view.refresh_suggestion_from_snapshot(Some("systemc".into()), Some((0, 7)), cx);
    });
    window.run_until_parked();
    view.update(window, |view, cx| {
        assert_eq!(view.suggest.suggestion, "tl", "only the latest request may be applied");
        view.refresh_suggestion_from_snapshot(Some("gre".into()), Some((0, 3)), cx);
        view.refresh_suggestion_from_snapshot(None, None, cx);
    });
    window.run_until_parked();
    view.update(window, |view, _| {
        assert!(view.suggest.suggestion.is_empty());
        assert!(view.suggestion_task.is_none());
    });
}

#[gpui::test]
fn ended_command_does_not_leave_osc_progress_running(cx: &mut TestAppContext) {
    let (view, window, _) = open(cx);
    view.update(window, |view, cx| {
        for exit_code in [Some(0), Some(1), None] {
            view.process_event(Event::CommandStart, cx);
            view.process_event(Event::Progress { state: 3, value: None }, cx);
            assert_eq!(view.sidebar_activity(), SidebarActivity::Running);
            view.process_event(Event::CommandDone { exit_code, empty_prompt_zone: false }, cx);
            let expected = if exit_code.is_some_and(|code| code != 0) {
                SidebarActivity::CommandFailed
            } else {
                SidebarActivity::Idle
            };
            assert_eq!(view.sidebar_activity(), expected);
            assert_eq!(view.progress, crate::taskbar::TaskProgress::None);
        }
    });
}

#[gpui::test]
fn ligature_changes_update_all_faces_without_replacing_the_open_session(cx: &mut TestAppContext) {
    let (view, window, _) = open(cx);
    view.update(window, |view, cx| {
        feed(view, b"a->b != c");
        let term = view.session.as_ref().unwrap().term.clone();
        for enabled in [false, true] {
            cx.global_mut::<Settings>().ligatures = enabled;
            view.apply_settings(cx);
            assert_eq!(view.ligatures, enabled);
            assert!(std::sync::Arc::ptr_eq(&term, &view.session.as_ref().unwrap().term));
            for font in [&view.font, &view.font_bold, &view.font_italic, &view.font_bold_italic] {
                for tag in ["calt", "liga", "clig"] {
                    assert!(
                        font.features.tag_value_list().contains(&(tag.into(), u32::from(enabled)))
                    );
                }
            }
            assert_eq!(
                term.lock().grid()[pebrel_terminal::index::Line(0)]
                    [pebrel_terminal::index::Column(1)]
                .c,
                '-'
            );
        }
    });
}

#[gpui::test]
fn ssh_tab_name_and_hover_preserve_host_identity_across_remote_titles(cx: &mut TestAppContext) {
    let (view, window, _) = open(cx);
    view.update(window, |view, cx| {
        view.ssh_destination = Some("root@192.0.2.10:2222".into());
        view.ssh_label = Some("SG-1 新加坡".into());
        view.process_event(Event::CwdReport("/srv/project".into()), cx);
        view.process_event(Event::Title("NEBULA|/srv/project|main|htop".into()), cx);
        assert_eq!(view.tab_label(cx), "SG-1 新加坡");
        assert_eq!(
            view.tab_tooltip("SG-1 新加坡"),
            "SG-1 新加坡\nroot@192.0.2.10:2222\n/srv/project\nhtop"
        );
        assert!(
            view.tab_tooltip("手动命名").starts_with("手动命名\nSG-1 新加坡\nroot@192.0.2.10:2222")
        );
        view.ssh_label = None;
        assert_eq!(view.tab_label(cx), "root@192.0.2.10:2222");
    });
}

#[gpui::test]
fn ai_tab_name_shows_reported_task_and_restores_directory_on_exit(cx: &mut TestAppContext) {
    let (view, window, _) = open(cx);
    view.update(window, |view, cx| {
        view.process_event(Event::CwdReport("/home/test/很长的项目目录".into()), cx);
        for program in ["codex", "claude", "pi", "opencode", "qoder"] {
            view.running_program = Some(program.into());
            assert_eq!(
                view.tab_label(cx),
                "很长的项目目录",
                "a new task must not inherit an old title"
            );
            view.process_event(Event::Title("修复 SSH 标签名称".into()), cx);
            assert_eq!(view.tab_label(cx), "修复 SSH 标签名称", "{program}");
            let hover = view.tab_tooltip(&view.tab_label(cx));
            assert!(hover.contains("/home/test/很长的项目目录"));
            assert!(hover.contains("修复 SSH 标签名称"));
            view.process_event(
                Event::CommandDone { exit_code: Some(0), empty_prompt_zone: false },
                cx,
            );
            assert_eq!(view.tab_label(cx), "很长的项目目录");
            assert!(!view.tab_tooltip(&view.tab_label(cx)).contains("修复 SSH 标签名称"));
        }
    });
}

#[gpui::test]
fn antigravity_task_fallback_respects_native_titles_and_static_tabs(cx: &mut TestAppContext) {
    let (view, window, _) = open(cx);
    view.update(window, |view, cx| {
        view.cwd = "/home/test/project".into();
        let body = serde_json::json!({
            "conversationId":"agy-title-fixture", "lastUserInput":"修复\n 中文标题"
        });
        let wire = format!("nebula-hook/1 source=antigravity pane=42 event=tool-complete\n{body}");
        let event = crate::ai_hook::parse_remote_envelope(wire.as_bytes(), Some(42)).unwrap();
        assert!(view.handle_ai_hook(&event, cx));
        cx.global_mut::<Settings>().static_tab_titles = false;
        assert_eq!(view.tab_label(cx), "修复 中文标题");
        cx.global_mut::<Settings>().static_tab_titles = true;
        assert_eq!(view.tab_label(cx), "project");
        assert!(view.tab_tooltip("project").contains("修复 中文标题"));
        cx.global_mut::<Settings>().static_tab_titles = false;
        if crate::platform::Platform::current() == crate::platform::Platform::Windows {
            for noise in [r"C:\Program Files\PowerShell\7\pwsh.exe", "chrome-devtools-mcp"] {
                view.process_event(Event::Title(noise.into()), cx);
                assert_eq!(view.tab_label(cx), "修复 中文标题");
            }
        }
        view.process_event(Event::Title("Provider summary".into()), cx);
        assert_eq!(view.tab_label(cx), "Provider summary");
        view.finish_foreground_command(Some(0), cx);
        assert_eq!(view.tab_label(cx), "project");
    });
}

#[gpui::test]
fn static_tab_titles_keep_the_directory_while_hover_names_the_ai_task(cx: &mut TestAppContext) {
    let (view, window, _) = open(cx);
    view.update(window, |view, cx| {
        view.process_event(Event::CwdReport("/home/test/很长的项目目录".into()), cx);
        view.running_program = Some("pi".into());
        view.process_event(Event::Title("VALE".into()), cx);
        cx.global_mut::<Settings>().static_tab_titles = false;
        assert_eq!(view.tab_label(cx), "VALE");

        cx.global_mut::<Settings>().static_tab_titles = true;
        assert_eq!(view.tab_label(cx), "很长的项目目录");
        let hover = view.tab_tooltip(&view.tab_label(cx));
        assert!(hover.contains("/home/test/很长的项目目录"));
        assert!(hover.contains("VALE"), "the running task is still visible: {hover}");

        cx.global_mut::<Settings>().static_tab_titles = false;
        assert_eq!(view.tab_label(cx), "VALE");

        cx.global_mut::<Settings>().static_tab_titles = true;
        view.process_event(Event::CommandDone { exit_code: Some(0), empty_prompt_zone: false }, cx);
        assert_eq!(view.tab_label(cx), "很长的项目目录");
    });
}

#[gpui::test]
fn ai_task_name_preserves_remote_identity_in_hover_and_shell_fallback(cx: &mut TestAppContext) {
    let (view, window, _) = open(cx);
    view.update(window, |view, cx| {
        view.ssh_destination = Some("root@192.0.2.10:2222".into());
        view.ssh_label = Some("SG-1 新加坡".into());
        view.cwd = "/srv/project".into();
        view.running_program = Some("claude".into());
        for title in ["", "shell", "claude", "Claude Code", "/srv/project", "root@192.0.2.10:2222"]
        {
            view.process_event(Event::Title(title.into()), cx);
            assert_eq!(view.tab_label(cx), "SG-1 新加坡", "{title}");
        }
        view.process_event(Event::Title("修复登录失败".into()), cx);
        assert_eq!(view.tab_label(cx), "修复登录失败");
        assert_eq!(
            view.tab_tooltip(&view.tab_label(cx)),
            "修复登录失败\nSG-1 新加坡\nroot@192.0.2.10:2222\n/srv/project\nclaude · 修复登录失败"
        );
        view.process_event(Event::CommandDone { exit_code: Some(0), empty_prompt_zone: false }, cx);
        assert_eq!(view.tab_label(cx), "SG-1 新加坡");
        view.running_program = Some("htop".into());
        view.process_event(Event::Title("ordinary application title".into()), cx);
        assert_eq!(view.tab_label(cx), "SG-1 新加坡");
    });
}

#[gpui::test]
fn review_regression_cold_resume_survives_initial_prompt_and_clears_on_exit(
    cx: &mut TestAppContext,
) {
    let (view, window, receiver) = open(cx);
    window.update(|_, cx| view.update(cx, |view, cx| {
        view.run_command("codex resume saved-42".into(), cx);
        view.seed_ai_session("codex".into(), "saved-42".into(), cx);
        assert!(receiver.try_recv().is_err(), "do not submit into shell initialization");
        assert_eq!(view.session_agent().unwrap().session_id.as_deref(), Some("saved-42"));
        view.process_event(Event::CommandDone { exit_code: Some(0), empty_prompt_zone: false }, cx);
        assert!(view.pending_shell_command.is_some());
        feed(view, b"\x1b]133;A\x07hello@host:/home/hello$ ");
        view.process_event(Event::Wakeup, cx);
        assert!(view.pending_shell_command.is_none());
        assert_eq!(view.running_program.as_deref(), Some("codex"));
        assert!(view.ai_session.is_none(), "submission is not confirmation");
        assert!(matches!(receiver.try_recv().unwrap(), Msg::Input(bytes) if bytes.as_ref() == b"codex resume saved-42"));
        // The initial shell edge cannot consume the pending Enter or identity.
        view.process_event(Event::CommandDone { exit_code: Some(0), empty_prompt_zone: false }, cx);
        assert!(view.recovery.awaiting_confirmation);
        feed(view, b"codex resume saved-42");
        view.flush_pending_runtime_submit(cx);
        assert!(matches!(receiver.try_recv().unwrap(), Msg::Input(bytes) if bytes.as_ref() == b"\r"));
        view.process_event(Event::CommandStart, cx);
        assert_eq!(view.runtime_agent().unwrap().kind, "codex");
        let mut event = crate::ai_hook::parse_remote_envelope(
            b"nebula-hook/1 source=codex\n{\"type\":\"agent-turn-complete\",\"thread-id\":\"saved-42\"}", Some(view.pane_id)
        ).expect("native hook");
        event.pane = Some(view.pane_id);
        assert!(view.handle_ai_hook(&event, cx));
        assert_eq!(view.ai_session.as_ref().unwrap().session_id, "saved-42");
        view.process_event(Event::CommandDone { exit_code: Some(0), empty_prompt_zone: false }, cx);
        assert!(view.running_program.is_none());
        assert!(view.ai_session.is_none(), "both foreground fields must clear together");
        assert!(view.runtime_agent().is_none());
    }));
}

#[gpui::test]
fn pi_cancelled_turn_becomes_idle_instead_of_completed(cx: &mut TestAppContext) {
    let (view, window, _) = open(cx);
    view.update(window, |view, cx| {
        for payload in [
            r#"{"kind":"prompt","session_id":"pi-cancelled-test"}"#,
            r#"{"kind":"done","stop_reason":"aborted","session_id":"pi-cancelled-test"}"#,
        ] {
            let wire = format!("nebula-hook/1 source=pi\n{payload}");
            let event = crate::ai_hook::parse_remote_envelope(wire.as_bytes(), Some(view.pane_id))
                .expect("Pi hook");
            assert!(view.handle_ai_hook(&event, cx));
        }
        assert_eq!(view.agent_activity.status(), crate::ai_agents::AgentStatus::Idle);
    });
}

#[gpui::test]
fn pi_outcomes_emit_only_the_matching_notification(cx: &mut TestAppContext) {
    use std::cell::RefCell;
    use std::rc::Rc;

    let (view, window, _) = open(cx);
    let notifications = Rc::new(RefCell::new(Vec::new()));
    let observed = notifications.clone();
    let _subscription = view.update(window, |_, cx| {
        cx.subscribe(&view, move |_, _, event, _| {
            if let TerminalViewEvent::Notification(notification) = event {
                observed.borrow_mut().push(notification.clone());
            }
        })
    });
    for (reason, status, expected_count) in [
        ("aborted", crate::ai_agents::AgentStatus::Idle, 0),
        ("unknown", crate::ai_agents::AgentStatus::Idle, 1),
        ("error", crate::ai_agents::AgentStatus::Idle, 2),
        ("stop", crate::ai_agents::AgentStatus::Done, 3),
    ] {
        view.update(window, |view, cx| {
            for payload in [
                serde_json::json!({"kind": "prompt", "session_id": "pi-test"}),
                serde_json::json!({"kind": "done", "stop_reason": reason, "session_id": "pi-test"}),
            ] {
                let wire = format!("nebula-hook/1 source=pi\n{payload}");
                let event =
                    crate::ai_hook::parse_remote_envelope(wire.as_bytes(), Some(view.pane_id))
                        .expect("Pi hook");
                assert!(view.handle_ai_hook(&event, cx));
            }
            assert_eq!(view.agent_activity.status(), status);
        });
        assert_eq!(notifications.borrow().len(), expected_count, "{reason}");
    }
    let notifications = notifications.borrow();
    assert!(matches!(
        &notifications[1],
        crate::notify::Notification::AiTurnIssue {
            outcome: crate::ai_hook::AiTurnOutcome::Failed,
            ..
        }
    ));
    assert!(!notifications[1].is_attention());
}

#[gpui::test]
fn failed_cold_resume_keeps_target_for_retry(cx: &mut TestAppContext) {
    let (view, window, receiver) = open(cx);
    window.update(|_, cx| {
        view.update(cx, |view, cx| {
            let saved = crate::session::AgentSession {
                launch_options: None,
                codex_profile: None,
                permission_mode: None,
                source: "codex".into(),
                session_id: Some("saved-42".into()),
                session_file: None,
            };
            view.restore_agent(saved.clone(), cx);
            feed(view, b"\x1b]133;A\x07hello@host:/home/hello$ ");
            view.process_event(Event::Wakeup, cx);
            assert!(receiver.try_recv().is_ok());
            feed(view, b"codex resume saved-42");
            view.flush_pending_runtime_submit(cx);
            view.process_event(Event::CommandStart, cx);
            feed(view, b"\r\nNo session found matching 'saved-42'\r\n");
            view.process_event(
                Event::CommandDone { exit_code: Some(1), empty_prompt_zone: false },
                cx,
            );
            assert!(view.ai_session.is_none());
            assert_eq!(view.session_agent(), Some(saved));
            assert!(view.recovery.awaiting_confirmation);
            assert!(view.recovery_pending(), "failure must not acknowledge the update ticket");
            assert!(!view.recovery_ready());
            assert!(view.can_retry_recovery());
            assert!(view.ai_fork_command().is_none());
        })
    });
}

#[gpui::test]
fn review_regression_saved_identity_without_a_resume_command_is_not_live(cx: &mut TestAppContext) {
    let (view, window, _) = open(cx);
    window.update(|_, cx| {
        view.update(cx, |view, cx| {
            view.seed_ai_session("codex".into(), "saved-42".into(), cx);
            assert!(view.ai_session.is_none());
            view.run_command("codex resume saved-42".into(), cx);
            feed(view, b"Password: ");
            view.process_event(Event::Wakeup, cx);
            assert!(
                view.pending_shell_command.is_some(),
                "never send a command into authentication"
            );
            assert!(view.running_program.is_none());
        })
    });
}

#[gpui::test]
fn structural_layout_during_startup_commits_without_the_window_grace(cx: &mut TestAppContext) {
    let (view, window, receiver) = open(cx);
    window.update(|_, cx| {
        view.update(cx, |view, cx| {
            view.mark_structural_resize();
            view.set_layout(
                point(px(0.0), px(0.0)),
                px(10.0),
                px(20.0),
                size(px(1200.0), px(700.0)),
                1.0,
                cx,
            );
        });
    });
    let sizes: Vec<_> = receiver
        .try_iter()
        .filter_map(|message| match message {
            Msg::Resize(size) => Some((size.num_cols, size.num_lines)),
            _ => None,
        })
        .collect();
    assert_eq!(sizes, [(120, 35)], "explicit layout precedes the next input immediately");
    window.run_until_parked();
    window.executor().advance_clock(TerminalView::STARTUP_GRID_GRACE);
    window.run_until_parked();
    assert!(!receiver.try_iter().any(|message| matches!(message, Msg::Resize(_))));
}

#[gpui::test]
fn review_regression_quiet_startup_and_maximize_deliver_the_latest_pty_size(
    cx: &mut TestAppContext,
) {
    let (view, window, receiver) = open(cx);
    window.update(|_, cx| {
        view.update(cx, |view, cx| {
            view.set_layout(
                point(px(0.0), px(0.0)),
                px(10.0),
                px(20.0),
                size(px(1200.0), px(700.0)),
                1.0,
                cx,
            );
            view.set_layout(
                point(px(0.0), px(0.0)),
                px(10.0),
                px(20.0),
                size(px(1600.0), px(900.0)),
                1.0,
                cx,
            );
            assert!(receiver.try_recv().is_err(), "startup waits for final layout");
        })
    });
    window.run_until_parked();
    window.executor().advance_clock(TerminalView::STARTUP_GRID_GRACE);
    window.run_until_parked();
    let sizes: Vec<_> = receiver
        .try_iter()
        .filter_map(|message| match message {
            Msg::Resize(size) => Some((size.num_cols, size.num_lines)),
            _ => None,
        })
        .collect();
    assert_eq!(sizes, [(160, 45)], "one final resize even without a new terminal frame");
    window.update(|_, cx| {
        view.update(cx, |view, cx| {
            view.mark_structural_resize();
            view.set_layout(
                point(px(0.0), px(0.0)),
                px(10.0),
                px(20.0),
                size(px(800.0), px(500.0)),
                1.0,
                cx,
            );
        })
    });
    assert!(receiver.try_iter().any(|message| matches!(message, Msg::Resize(size) if size.num_cols == 80 && size.num_lines == 25)));
}

#[gpui::test]
fn shutdown_waits_for_missing_native_identity_but_keeps_a_known_target(cx: &mut TestAppContext) {
    let (view, window, _) = open(cx);
    window.update(|_, cx| {
        view.update(cx, |view, cx| {
            view.running_program = Some("pi".into());
            assert!(view.ai_session_save_pending());
            view.seed_ai_session("pi".into(), "native-id".into(), cx);
            assert!(!view.ai_session_save_pending(), "the saved target survives a failed refresh");
            assert!(view.recovery_pending(), "durable target is not a live acknowledgement");
        })
    });
}

#[test]
fn different_native_session_cannot_confirm_or_erase_a_pending_resume() {
    use super::startup_command::SessionRecovery;
    let saved = crate::session::AgentSession {
        launch_options: None,
        codex_profile: None,
        permission_mode: None,
        source: "pi".into(),
        session_id: Some("saved".into()),
        session_file: None,
    };
    let mut recovery = SessionRecovery::default();
    recovery.target = Some(saved.clone());
    recovery.awaiting_confirmation = true;
    assert!(!recovery.confirm(crate::session::AgentSession {
        launch_options: None,
        codex_profile: None,
        permission_mode: None,
        session_id: Some("unrelated".into()),
        ..saved.clone()
    }));
    assert_eq!(recovery.target, Some(saved.clone()));
    assert!(recovery.awaiting_confirmation);
    assert!(recovery.confirm(saved));
    recovery.command_ended();
    assert!(recovery.target.is_none(), "intentional exit must not resurrect the conversation");
}

#[test]
fn native_acknowledgements_keep_known_files_when_a_bridge_omits_the_path() {
    use super::startup_command::SessionRecovery;
    for source in ["claude", "codex", "pi", "omp", "gemini", "opencode", "kimi"] {
        let saved = crate::session::AgentSession {
            launch_options: None,
            codex_profile: None,
            permission_mode: None,
            source: source.into(),
            session_id: Some("saved-conversation".into()),
            session_file: Some("/sessions/conversation.jsonl".into()),
        };
        let mut recovery = SessionRecovery::default();
        recovery.target = Some(saved.clone());
        recovery.awaiting_confirmation = true;
        let mut acknowledgement = saved.clone();
        acknowledgement.session_file = Some("/sessions/unrelated.jsonl".into());
        assert!(!recovery.confirm(acknowledgement.clone()), "{source}: conflicting file");
        acknowledgement.session_file = None;
        acknowledgement.session_id = Some("unrelated".into());
        assert!(!recovery.confirm(acknowledgement.clone()), "{source}: conflicting identity");
        acknowledgement.session_id = saved.session_id.clone();
        assert!(recovery.confirm(acknowledgement), "{source}: native identity matches");
        assert_eq!(recovery.target, Some(saved));
        assert!(!recovery.awaiting_confirmation);
    }
}

#[gpui::test]
fn cold_resume_normalizes_codex_identity_before_waiting_for_native_confirmation(
    cx: &mut TestAppContext,
) {
    let (view, window, _) = open(cx);
    view.update(window, |view, cx| {
        let thread = "0199a213-c2a4-7cf5-8f6b-d746fbb6e86c";
        let path = format!(r"C:\Users\user\.codex\sessions\rollout-date-{thread}.jsonl");
        view.restore_agent(
            crate::session::AgentSession {
                launch_options: None,
                codex_profile: None,
                permission_mode: None,
                source: "codex".into(),
                session_id: Some("obsolete-hook-group".into()),
                session_file: Some(path.clone()),
            },
            cx,
        );
        let target = view.session_agent().unwrap();
        assert_eq!(target.session_id.as_deref(), Some(thread));
        assert_eq!(target.resume_command(), Some(format!("codex resume {thread}")));
        let event = crate::ai_hook::parse_remote_envelope(
            format!(
                "nebula-hook/1 source=codex codex_hooks=full\n{}",
                serde_json::json!({
                    "hook_event_name": "SessionStart", "session_id": "new-runtime-group",
                    "transcript_path": path,
                })
            )
            .as_bytes(),
            Some(view.pane_id),
        )
        .unwrap();
        assert!(view.handle_ai_hook(&event, cx));
        assert!(!view.recovery_pending());
        assert_eq!(view.session_agent().unwrap(), target);
    });
}

#[gpui::test]
fn cold_resume_of_supported_clis_waits_for_the_shell_and_preserves_each_target(
    cx: &mut TestAppContext,
) {
    for (source, expected) in [
        ("claude", "claude --resume saved-conversation"),
        ("codex", "codex resume saved-conversation"),
        ("gemini", "gemini --resume saved-conversation"),
        ("opencode", "opencode --session saved-conversation"),
        ("amp", "amp threads continue saved-conversation"),
        ("cursor", "agent --resume=saved-conversation"),
        ("copilot", "copilot --resume saved-conversation"),
        ("grok", "grok --resume saved-conversation"),
        ("codebuddy", "codebuddy --resume saved-conversation --port 0"),
        ("omp", "omp --resume saved-conversation"),
        ("kimi", "kimi --session saved-conversation"),
    ] {
        let (view, window, receiver) = open(cx);
        view.update(window, |view, cx| {
            let saved = crate::session::AgentSession {
                launch_options: None,
                codex_profile: None,
                permission_mode: None,
                source: source.into(),
                session_id: Some("saved-conversation".into()),
                session_file: None,
            };
            view.restore_agent(saved.clone(), cx);
            assert_eq!(view.session_agent(), Some(saved.clone()), "{source}");
            assert!(view.ai_session.is_none(), "queuing is not a provider acknowledgement");
            assert!(!receiver.try_iter().any(|message| matches!(message, Msg::Input(_))));
            feed(view, b"\x1b]133;A\x07user@host:~$ ");
            view.flush_pending_shell_command(cx);
            assert!(
                receiver.try_iter().any(|message| {
                    matches!(message, Msg::Input(bytes) if bytes.as_ref() == expected.as_bytes())
                }),
                "{source}: exact saved conversation submitted when the prompt is ready"
            );
            assert_eq!(view.session_agent(), Some(saved));
            assert!(view.recovery_pending());
        });
    }
}

#[test]
fn file_only_recovery_requires_the_provider_to_confirm_that_file() {
    use super::startup_command::SessionRecovery;
    let saved = crate::session::AgentSession {
        launch_options: None,
        codex_profile: None,
        permission_mode: None,
        source: "pi".into(),
        session_id: None,
        session_file: Some("/sessions/selected.jsonl".into()),
    };
    let mut recovery = SessionRecovery::default();
    recovery.target = Some(saved.clone());
    recovery.awaiting_confirmation = true;
    assert!(!recovery.confirm(crate::session::AgentSession {
        launch_options: None,
        codex_profile: None,
        permission_mode: None,
        source: "pi".into(),
        session_id: Some("unrelated".into()),
        session_file: None,
    }));
    assert!(recovery.awaiting_confirmation);
    assert_eq!(recovery.target, Some(saved.clone()));
    assert!(recovery.confirm(crate::session::AgentSession {
        launch_options: None,
        codex_profile: None,
        permission_mode: None,
        session_id: Some("selected-native-id".into()),
        ..saved
    }));
}

#[gpui::test]
fn cold_resume_preserves_codex_id_with_a_legacy_native_file(cx: &mut TestAppContext) {
    let (view, window, receiver) = open(cx);
    view.update(window, |view, cx| {
        let event = crate::ai_hook::parse_remote_envelope(
            b"nebula-hook/1 source=codex codex_hooks=full\n{\"hook_event_name\":\"SessionStart\",\"session_id\":\"saved-thread\",\"session_file\":\"/sessions/conversation.jsonl\"}",
            Some(view.pane_id),
        ).unwrap();
        let reported = crate::session::AgentSession {
            launch_options: None,
            codex_profile: None,
            permission_mode: None,
            source: event.source,
            session_id: event.session_id,
            session_file: event.session_file,
        };
        let saved = serde_json::from_str::<crate::session::AgentSession>(
            &serde_json::to_string(&reported).unwrap(),
        ).unwrap();
        view.restore_agent(saved.clone(), cx);
        assert_eq!(view.session_agent(), Some(saved.clone()));
        assert!(view.pending_shell_command.is_some());
        assert!(!view.can_retry_recovery(), "a known ID must not become a failed restore");
        assert!(!receiver.try_iter().any(|message| matches!(message, Msg::Input(_))));
        feed(view, b"\x1b]133;A\x07user@host:~$ ");
        view.flush_pending_shell_command(cx);
        assert!(receiver.try_iter().any(|message| {
            matches!(message, Msg::Input(bytes) if bytes.as_ref() == b"codex resume saved-thread")
        }));
        assert_eq!(view.session_agent(), Some(saved));
        assert!(view.recovery_pending(), "submission still waits for provider confirmation");
    });
}

#[gpui::test]
fn cold_resume_keeps_the_codex_launch_profile_after_chat_input(cx: &mut TestAppContext) {
    let (view, window, _) = open(cx);
    let snapshot = view.update(window, |view, cx| {
        view.suggest.line_buf = "codex -p qa-work".into();
        view.commit_line(cx);
        let event = crate::ai_hook::parse_remote_envelope(
            b"nebula-hook/1 source=codex codex_hooks=full\n{\"hook_event_name\":\"SessionStart\",\"session_id\":\"test-thread\"}",
            Some(view.pane_id),
        ).unwrap();
        assert!(view.handle_ai_hook(&event, cx));
        view.suggest.last_committed = "sample chat text".into();
        let snapshot = serde_json::to_vec(&view.session_agent().unwrap()).unwrap();
        view.finish_foreground_command(Some(0), cx);
        view.suggest.line_buf = "codex".into();
        view.commit_line(cx);
        assert!(view.session_agent().unwrap().codex_profile.is_none());
        snapshot
    });
    let (next, window, receiver) = open(cx);
    next.update(window, |next, cx| {
        next.restore_agent(serde_json::from_slice(&snapshot).unwrap(), cx);
        feed(next, b"\x1b]133;A\x07user@host:~$ ");
        next.flush_pending_shell_command(cx);
        assert!(receiver.try_iter().any(|message| matches!(message, Msg::Input(bytes)
            if bytes.as_ref() == b"codex -p qa-work resume test-thread")));
    });
}

#[gpui::test]
fn codex_snapshot_without_an_id_queues_the_native_picker_at_the_shell_prompt(
    cx: &mut TestAppContext,
) {
    let (view, window, receiver) = open(cx);
    view.update(window, |view, cx| {
        let saved = crate::session::AgentSession {
            launch_options: None,
            codex_profile: None,
            permission_mode: None,
            source: "codex".into(),
            session_id: None,
            session_file: None,
        };
        view.restore_agent(saved.clone(), cx);
        assert!(receiver.try_iter().all(|message| !matches!(message, Msg::Input(_))));
        feed(view, b"\x1b]133;A\x07user@host:~$ ");
        view.process_event(Event::Wakeup, cx);
        assert!(receiver.try_iter().any(|message| {
            matches!(message, Msg::Input(bytes) if bytes.as_ref() == b"codex resume")
        }));
        assert!(view.recovery_pending());
        assert_eq!(view.session_agent(), Some(saved));
    });
}

fn submit_codex_restore(
    view: &mut TerminalView,
    receiver: &Receiver<Msg>,
    cx: &mut Context<TerminalView>,
) -> crate::session::AgentSession {
    let saved = crate::session::AgentSession {
        launch_options: None,
        codex_profile: None,
        permission_mode: None,
        source: "codex".into(),
        session_id: Some("saved-missing".into()),
        session_file: None,
    };
    view.restore_agent(saved.clone(), cx);
    feed(view, b"\x1b]133;A\x07user@host:~$ ");
    view.flush_pending_shell_command(cx);
    feed(view, b"codex resume saved-missing");
    view.flush_pending_runtime_submit(cx);
    view.process_event(Event::CommandStart, cx);
    receiver.try_iter().for_each(drop);
    saved
}

#[gpui::test]
fn missing_codex_thread_reuses_only_a_standalone_launch_profile(cx: &mut TestAppContext) {
    for (suffix, may_choose) in
        [("", true), (" --sandbox read-only", false), (" -a untrusted", false)]
    {
        let (view, window, receiver) = open(cx);
        view.update(window, |view, cx| {
            let launch = format!("codex resume saved-missing -p qa-work{suffix}");
            let target = crate::session::AgentSession {
                source: "codex".into(),
                session_id: Some("saved-missing".into()),
                launch_options: crate::session::submitted_launch_options(&launch),
                codex_profile: crate::session::codex_profile::launch_profile(&launch)
                    .map(str::to_owned),
                permission_mode: None,
                session_file: None,
            };
            assert!(target.codex_profile.is_none() && target.launch_options.is_some());
            let exact = target.resume_command().unwrap();
            view.restore_agent(target, cx);
            feed(view, b"\x1b]133;A\x07user@host:~$ ");
            view.flush_pending_shell_command(cx);
            assert!(
                receiver
                    .try_iter()
                    .any(|m| matches!(m, Msg::Input(bytes) if bytes.as_ref() == exact.as_bytes()))
            );
            feed(view, exact.as_bytes());
            view.flush_pending_runtime_submit(cx);
            view.process_event(Event::CommandStart, cx);
            receiver.try_iter().for_each(drop);
            feed(view, b"\r\nERROR: No saved session found with ID saved-missing.\r\n");
            view.process_event(
                Event::CommandDone { exit_code: Some(1), empty_prompt_zone: false },
                cx,
            );
            assert_eq!(view.pending_shell_command.is_some(), may_choose);
            feed(view, b"\x1b]133;A\x07user@host:~$ ");
            view.process_event(Event::Wakeup, cx);
            let input: Vec<_> = receiver
                .try_iter()
                .filter_map(|m| match m {
                    Msg::Input(bytes) => Some(bytes.into_owned()),
                    _ => None,
                })
                .collect();
            if may_choose {
                assert_eq!(input.concat(), b"codex -p qa-work resume");
            } else {
                assert!(input.is_empty());
                assert!(!view.can_choose_recovery_session());
            }
            assert_eq!(view.session_agent().unwrap().session_id.as_deref(), Some("saved-missing"));
        });
    }
}

#[gpui::test]
fn missing_codex_target_opens_the_native_chooser_and_confirms_the_users_choice(
    cx: &mut TestAppContext,
) {
    let (view, window, receiver) = open(cx);
    view.update(window, |view, cx| {
        let saved = submit_codex_restore(view, &receiver, cx);
        feed(view, b"\r\nERROR: No saved session found with ID saved-missing. Run codex resume without an ID.\r\n");
        view.process_event(Event::CommandDone { exit_code: Some(1), empty_prompt_zone: false }, cx);
        assert_eq!(view.session_agent(), Some(saved));
        assert!(view.pending_shell_command.is_some());
        assert!(receiver.try_iter().all(|message| !matches!(message, Msg::Input(_))));
        feed(view, b"\x1b]133;A\x07user@host:~$ ");
        view.process_event(Event::Wakeup, cx);
        assert!(receiver.try_iter().any(|message| {
            matches!(message, Msg::Input(bytes) if bytes.as_ref() == b"codex resume")
        }));
        assert!(view.recovery_pending(), "opening a chooser is not a recovered conversation");
        let selected = crate::session::AgentSession {
            launch_options: None,
            codex_profile: None,
            permission_mode: None,
            source: "codex".into(),
            session_id: Some("0199a213-c2a4-7cf5-8f6b-d746fbb6e86c".into()),
            session_file: Some("/sessions/rollout-date-0199a213-c2a4-7cf5-8f6b-d746fbb6e86c.jsonl".into()),
        };
        assert!(!view.recovery.accepts(&crate::session::AgentSession {
            launch_options: None,
            codex_profile: None,
            permission_mode: None,
            source: "claude".into(),
            ..selected.clone()
        }));
        let event = crate::ai_hook::parse_remote_envelope(
            b"nebula-hook/1 source=codex codex_hooks=full\n{\"hook_event_name\":\"SessionStart\",\"session_id\":\"hook-group\",\"transcript_path\":\"/sessions/rollout-date-0199a213-c2a4-7cf5-8f6b-d746fbb6e86c.jsonl\"}",
            Some(view.pane_id),
        ).unwrap();
        let mut old_end = event.clone();
        old_end.kind = crate::ai_hook::AiHookKind::SessionEnd;
        assert!(!view.handle_ai_hook(&old_end, cx), "a delayed session end is not the user's choice");
        let mut foreign_start = event.clone();
        foreign_start.source = "claude".into();
        foreign_start.session_id = None;
        foreign_start.session_file = None;
        assert!(!view.handle_ai_hook(&foreign_start, cx));
        assert!(view.recovery_pending());
        assert!(view.handle_ai_hook(&event, cx));
        assert_eq!(view.session_agent(), Some(selected));
        assert!(!view.recovery_pending());
    });
}

#[gpui::test]
fn unrelated_codex_failures_do_not_replace_the_saved_target(cx: &mut TestAppContext) {
    for (message, exit_code) in [
        ("ERROR: No saved session found with ID somebody-else.", Some(1)),
        ("ERROR: network unavailable", Some(1)),
        ("ERROR: No saved session found with ID saved-missing.", Some(0)),
        ("ERROR: network unavailable", None),
    ] {
        let (view, window, receiver) = open(cx);
        view.update(window, |view, cx| {
            let saved = submit_codex_restore(view, &receiver, cx);
            feed(view, format!("\r\n{message}\r\n").as_bytes());
            view.process_event(Event::CommandDone { exit_code, empty_prompt_zone: false }, cx);
            assert!(view.pending_shell_command.is_none(), "{message}: {exit_code:?}");
            assert_eq!(view.session_agent(), Some(saved));
        });
    }
}

#[gpui::test]
fn cmd_prompt_completion_without_exit_code_still_offers_the_missing_conversation(
    cx: &mut TestAppContext,
) {
    let (view, window, receiver) = open(cx);
    view.update(window, |view, cx| {
        let saved = submit_codex_restore(view, &receiver, cx);
        view.suggest.suggest_env = crate::display::SuggestEnv::Local;
        feed(view, b"\r\nERROR: No saved session found with ID saved-missing.\r\n");
        view.session.as_ref().unwrap().native_prompt.observe_prompt();
        view.apply_prompt_process_probe(
            view.command_started,
            view.prompt_input_epoch,
            Ok(vec![crate::process_tree::ProcessEntry {
                pid: 1,
                parent_pid: 0,
                executable: "cmd.exe".into(),
                depth: 0,
            }]),
            cx,
        );
        assert_eq!(view.session_agent(), Some(saved));
        assert!(
            view.pending_shell_command.is_some(),
            "the real CMD completion route queues the chooser"
        );
        assert!(view.recovery_pending());
    });
}

#[gpui::test]
fn a_failed_restore_can_choose_a_conversation_without_recognizing_an_error_string(
    cx: &mut TestAppContext,
) {
    let (view, window, receiver) = open(cx);
    view.update(window, |view, cx| {
        let saved = submit_codex_restore(view, &receiver, cx);
        assert!(!view.can_choose_recovery_session(), "cannot inject a chooser into a running CLI");
        feed(view, "\r\n未找到指定会话\r\n".as_bytes());
        view.finish_foreground_command(None, cx);
        assert!(view.can_choose_recovery_session());
        view.choose_recovery_session(cx);
        assert!(view.pending_shell_command.is_some());
        assert_eq!(view.session_agent(), Some(saved));
        assert!(view.recovery_pending());
    });
}

#[gpui::test]
fn lifecycle_only_hook_cannot_replace_a_verified_rollout_id(cx: &mut TestAppContext) {
    let (view, window, _) = open(cx);
    view.update(window, |view, cx| {
        let id = "0199a213-c2a4-7cf5-8f6b-d746fbb6e86c";
        let target = crate::session::AgentSession { launch_options: None, codex_profile: None, permission_mode: None, source: "codex".into(), session_id: Some(id.into()),
            session_file: Some(format!("C:/sessions/rollout-date-{id}.jsonl")) };
        assert!(view.recovery.confirm(target.clone()));
        view.ai_session = Some(crate::display::AiSessionIdentity { source: "codex".into(), session_id: id.into() });
        view.ai_session_from_probe = true;
        view.running_program = Some("codex".into());
        view.agent_activity.begin_command(true);
        let event = crate::ai_hook::parse_remote_envelope(
            b"nebula-hook/1 source=codex codex_hooks=full\n{\"hook_event_name\":\"SessionStart\",\"session_id\":\"runtime-group\"}", Some(view.pane_id),
        ).unwrap();
        assert!(view.handle_ai_hook(&event, cx));
        assert_eq!(view.session_agent(), Some(target));
        assert_eq!(view.ai_session.as_ref().unwrap().session_id, id);
    });
}

#[gpui::test]
fn a_failed_codex_chooser_does_not_start_an_automatic_retry_loop(cx: &mut TestAppContext) {
    let (view, window, receiver) = open(cx);
    view.update(window, |view, cx| {
        let saved = submit_codex_restore(view, &receiver, cx);
        let error = b"\r\nERROR: No saved session found with ID saved-missing.\r\n";
        feed(view, error);
        view.process_event(Event::CommandDone { exit_code: Some(1), empty_prompt_zone: false }, cx);
        feed(view, b"\x1b]133;A\x07user@host:~$ ");
        view.flush_pending_shell_command(cx);
        feed(view, b"codex resume");
        view.flush_pending_runtime_submit(cx);
        view.process_event(Event::CommandStart, cx);
        receiver.try_iter().for_each(drop);
        feed(view, error);
        view.process_event(Event::CommandDone { exit_code: Some(1), empty_prompt_zone: false }, cx);
        assert!(view.pending_shell_command.is_none());
        assert_eq!(view.session_agent(), Some(saved));
        assert!(view.can_retry_recovery());
        assert!(receiver.try_iter().all(|message| !matches!(message, Msg::Input(_))));
    });
}

#[gpui::test]
fn shift_home_and_end_reach_the_local_powershell_editor(cx: &mut TestAppContext) {
    let (view, window, receiver) = open(cx);
    window.update(|window, cx| {
        view.update(cx, |view, cx| {
            view.suggest.suggest_env = crate::display::SuggestEnv::Local;
            view.exec_context = Some(crate::runtime_exec::PaneExecContext::from_pty_options(
                &pebrel_terminal::tty::Options {
                    shell: Some(pebrel_terminal::tty::Shell::new("powershell.exe".into(), vec![])),
                    ..Default::default()
                },
            ));
            for (token, forwarded) in
                [(None, true), (Some("pwsh:42"), true), (Some("bash:43"), false)]
            {
                if let Some(token) = token {
                    view.suggest.completion_shell_report("pebrel_shell", token);
                }
                for chord in ["shift-home", "shift-end"] {
                    let event = KeyDownEvent {
                        keystroke: gpui::Keystroke::parse(chord).unwrap(),
                        is_held: false,
                        prefer_character_input: false,
                    };
                    let expected = keymap::encode(&event.keystroke, &view.term_mode()).unwrap();
                    view.on_key_down(&event, window, cx);
                    let input: Vec<_> = receiver
                        .try_iter()
                        .filter_map(|msg| match msg {
                            Msg::Input(bytes) => Some(bytes.into_owned()),
                            _ => None,
                        })
                        .flatten()
                        .collect();
                    assert_eq!(
                        input,
                        if forwarded { expected } else { vec![] },
                        "{token:?} {chord}"
                    );
                }
            }
        });
    });
}

#[gpui::test]
fn host_administrator_scope_excludes_remote_and_wsl_shells(cx: &mut TestAppContext) {
    let (view, window, _) = open(cx);
    view.update(window, |view, _| {
        let context = |program: &str| {
            crate::runtime_exec::PaneExecContext::from_pty_options(&pebrel_terminal::tty::Options {
                shell: Some(pebrel_terminal::tty::Shell::new(program.into(), vec![])),
                ..Default::default()
            })
        };
        view.suggest.suggest_env = crate::display::SuggestEnv::Local;
        view.exec_context = Some(context("pwsh.exe"));
        assert!(view.inherits_windows_host_token());
        view.suggest.suggest_env = crate::display::SuggestEnv::Shell {
            scope: crate::nebula_history::HistoryScope::Ssh("user@remote".into()),
        };
        assert!(!view.inherits_windows_host_token());
        view.suggest.suggest_env = crate::display::SuggestEnv::Shell {
            scope: crate::nebula_history::HistoryScope::Wsl("Ubuntu".into()),
        };
        assert!(!view.inherits_windows_host_token());
        view.suggest.suggest_env = crate::display::SuggestEnv::Local;
        view.exec_context = Some(context("wsl.exe"));
        assert!(!view.inherits_windows_host_token());
        view.exec_context = Some(context("pwsh.exe"));
        view.ssh_destination = Some("user@remote".into());
        assert!(!view.inherits_windows_host_token());
        view.ssh_destination = None;
        view.exec_context = None;
        assert!(!view.inherits_windows_host_token());
    });
}

#[gpui::test]
fn remote_scroll_reuses_mouse_alternate_screen_and_history_routing(cx: &mut TestAppContext) {
    use pebrel_terminal::vte::ansi::{Processor, StdSyncHandler};
    let (view, window, receiver) = open(cx);
    window.update(|window, cx| {
        view.update(cx, |view, cx| {
            view.suggest.suggest_env = crate::display::SuggestEnv::Local;
            view.line_height = px(20.0);
            view.cell_width = px(10.0);
            let mut parser = Processor::<StdSyncHandler>::default();
            parser.advance(
                &mut *view.session.as_ref().unwrap().term.lock(),
                b"\x1b[?1000h\x1b[?1006h",
            );
            receiver.try_iter().for_each(drop);
            view.runtime_scroll(2, 3, 4, false, window, cx).unwrap();
            let bytes: Vec<u8> = receiver
                .try_iter()
                .filter_map(|m| match m {
                    Msg::Input(bytes) => Some(bytes.into_owned()),
                    _ => None,
                })
                .flatten()
                .collect();
            assert_eq!(bytes, b"\x1b[<64;4;5M\x1b[<64;4;5M");
            parser.advance(
                &mut *view.session.as_ref().unwrap().term.lock(),
                b"\x1b[?1000l\x1b[?1006l\x1b[?1049h\x1b[?1007h",
            );
            view.runtime_scroll(-2, 3, 4, true, window, cx).unwrap();
            let bytes: Vec<u8> = receiver
                .try_iter()
                .filter_map(|m| match m {
                    Msg::Input(bytes) => Some(bytes.into_owned()),
                    _ => None,
                })
                .flatten()
                .collect();
            assert_eq!(bytes, b"\x1b[B\x1b[B");
            parser.advance(&mut *view.session.as_ref().unwrap().term.lock(), b"\x1b[?1049l");
            for _ in 0..40 {
                parser.advance(&mut *view.session.as_ref().unwrap().term.lock(), b"history\r\n");
            }
            // 排队中的手机滚轮遇到应用已退出备用屏，不能移动 PC 历史。
            view.runtime_scroll(3, 3, 4, true, window, cx).unwrap();
            assert_eq!(view.session.as_ref().unwrap().term.lock().grid().display_offset(), 0);
            parser.advance(&mut *view.session.as_ref().unwrap().term.lock(), b"\x1b[?1000h");
            view.runtime_scroll(3, 3, 4, true, window, cx).unwrap();
            assert!(receiver.try_iter().all(|m| !matches!(m, Msg::Input(_))));
            parser.advance(&mut *view.session.as_ref().unwrap().term.lock(), b"\x1b[?1000l");
            view.runtime_scroll(3, 3, 4, false, window, cx).unwrap();
            assert_eq!(view.session.as_ref().unwrap().term.lock().grid().display_offset(), 3);
            assert!(receiver.try_iter().all(|m| !matches!(m, Msg::Input(_))));
            assert!(view.runtime_scroll(1, 400, 0, false, window, cx).is_err());
        });
    });
}
