use super::*;
use crate::gpui_shell::terminal::view::{SidebarActivity, TermEvent, startup_tests::open};
use crate::runtime_api::RuntimeAgentStateSource;
use gpui::TestAppContext;
use pebrel_terminal::event_loop::StreamProcessor;

struct Wire {
    stream: StreamProcessor,
    events: crate::gpui_shell::terminal::event_mailbox::EventReceiver,
    proxy: crate::gpui_shell::terminal::session::EventProxy,
}

#[gpui::test]
fn osc1337_guest_directory_and_notifications_reach_the_owning_pane(cx: &mut TestAppContext) {
    let (view, window, _) = open(cx);
    let notices = std::rc::Rc::new(std::cell::RefCell::new(Vec::new()));
    let received = notices.clone();
    let _subscription = window.update(|_, cx| {
        cx.subscribe(&view, move |_, event, _| {
            if let TerminalViewEvent::Notification(notification) = event {
                received.borrow_mut().push(notification.clone());
            }
        })
    });
    view.update(window, |view, cx| {
        let mut wire = Wire::install(view);
        view.suggest.suggest_env = crate::display::SuggestEnv::Wsl { distro: "Debian".into() };
        wire.feed(view, cx, b"\x1b]1337;CurrentDir=/home/user/project%20one\x07");
        assert_eq!(view.cwd, "/home/user/project%20one");
        assert_eq!(view.suggest.cwd, view.cwd);
        view.suggest.last_committed = "cargo build".into();
        wire.feed(view, cx, b"\x1b]133;C\x07");
        assert_eq!(view.runtime_task_state(), RuntimeTaskState::Running);
        wire.feed(view, cx, b"\x1b]1337;Notification=title=V1NM;message=RG9uZQ==\x1b\\");
        assert_eq!(
            view.runtime_task_state(),
            RuntimeTaskState::Running,
            "notification prose is not task state"
        );
        wire.feed(view, cx, b"\x1b]133;D;1\x07");
        assert_eq!(view.runtime_task_state(), RuntimeTaskState::Idle);
        assert!(view.last_command_failed);
        wire.feed(view, cx, b"\x1b]133;D;1\x07");
    });
    let notices = notices.borrow();
    assert_eq!(notices.len(), 2, "duplicate shell completion must not notify again");
    assert!(
        matches!(&notices[0], crate::notify::Notification::Text { body, .. } if body == "WSL\nDone")
    );
    assert!(matches!(&notices[1], crate::notify::Notification::CommandFailed { exit_code: 1, .. }));
}

#[gpui::test]
fn guest_hook_stream_preserves_attention_completion_and_token_ownership(cx: &mut TestAppContext) {
    use base64::Engine as _;
    let (view, window, _) = open(cx);
    let notices = std::rc::Rc::new(std::cell::Cell::new(0));
    let received = notices.clone();
    let _subscription = window.update(|_, cx| {
        cx.subscribe(&view, move |_, event, _| {
            if matches!(
                event,
                TerminalViewEvent::Notification(_) | TerminalViewEvent::AiAttention(_)
            ) {
                received.set(received.get() + 1);
            }
        })
    });
    view.update(window, |view, cx| {
        const TOKEN: &str = "0123456789abcdef0123456789abcdef";
        let mut wire = Wire::install(view);
        wire.stream.set_remote_hook_token(TOKEN.into());
        view.suggest.suggest_env = crate::display::SuggestEnv::Wsl { distro: "Debian".into() };
        let frame = |token: &str, event: &str, sequence: u64| {
            let body = serde_json::json!({
                "hook_event_name": event,
                "session_id": "guest-wire-lifecycle",
                "bridge_sequence": sequence,
                "tool_name": "Bash",
                "last_assistant_message": "completed"
            });
            // 信封内的 pane 声明不能越过实际接收它的 PTY。
            let envelope = format!("nebula-hook/1 source=claude pane=999 process=412:9\n{body}");
            let encoded = base64::engine::general_purpose::STANDARD.encode(envelope);
            format!("\x1b]777;nebula-hook;{token};{encoded}\x07")
        };
        wire.feed(
            view,
            cx,
            frame("ffffffffffffffffffffffffffffffff", "UserPromptSubmit", 1).as_bytes(),
        );
        assert!(view.runtime_agent().is_none());
        for (event, sequence, expected) in [
            ("UserPromptSubmit", 1, RuntimeTaskState::Running),
            ("PermissionRequest", 2, RuntimeTaskState::Attention),
            ("PostToolUse", 3, RuntimeTaskState::Running),
            ("Stop", 4, RuntimeTaskState::Finished),
        ] {
            let bytes = frame(TOKEN, event, sequence);
            for chunk in bytes.as_bytes().chunks(7) {
                wire.feed(view, cx, chunk);
            }
            assert_eq!(view.runtime_task_state(), expected, "{event}");
            assert_eq!(
                view.runtime_agent().unwrap().session_id.as_deref(),
                Some("guest-wire-lifecycle")
            );
        }
        wire.feed(view, cx, frame(TOKEN, "Stop", 4).as_bytes());
        wire.feed(view, cx, frame(TOKEN, "SessionEnd", 5).as_bytes());
        assert_eq!(view.runtime_task_state(), RuntimeTaskState::Idle);
        assert!(view.runtime_agent().is_none());
    });
    assert_eq!(notices.get(), 2, "one attention and one completion from the accepted guest");
}

#[gpui::test]
fn osc7501_identity_never_borrows_another_clients_session(cx: &mut TestAppContext) {
    let (view, window, _) = open(cx);
    view.update(window, |view, cx| {
        let mut wire = Wire::install(view);
        view.running_program = Some("codex".into());
        view.ai_session = Some(crate::display::AiSessionIdentity {
            source: "codex".into(),
            session_id: "old-codex-session".into(),
        });
        wire.feed(view, cx, b"\x1b]7501;state=blocked:app=claude-code\x07");
        let agent = view.runtime_agent().unwrap();
        assert_eq!(agent.kind, "claude");
        assert_eq!(agent.session_id, None);
        wire.feed(view, cx, b"\x1b]7501;state=working:app=cargo\x07");
        assert!(view.runtime_agent().is_none());
    });
}

impl Wire {
    fn install(view: &mut TerminalView) -> Self {
        let (session, _, events, proxy) =
            crate::gpui_shell::terminal::session::test_session_with_events();
        view.session = Some(session);
        Self { stream: StreamProcessor::default(), events, proxy }
    }

    fn feed(&mut self, view: &mut TerminalView, cx: &mut Context<TerminalView>, bytes: &[u8]) {
        {
            let mut term = view.session.as_ref().unwrap().term.lock();
            self.stream.feed(&mut term, &self.proxy, bytes);
        }
        while let Ok(event) = self.events.try_recv() {
            view.process_event(event, cx);
        }
    }
}

#[gpui::test]
fn osc7501_message_only_updates_do_not_refresh_workspace_status(cx: &mut TestAppContext) {
    let (view, window, _) = open(cx);
    let updates = std::rc::Rc::new(std::cell::Cell::new(0));
    let count = updates.clone();
    let _subscription = window.update(|_, cx| {
        cx.subscribe(&view, move |_, event, _| {
            if matches!(event, TerminalViewEvent::TitleChanged) {
                count.set(count.get() + 1);
            }
        })
    });
    let mut wire = view.update(window, |view, _| Wire::install(view));
    view.update(window, |view, cx| wire.feed(view, cx, b"\x1b]7501;state=working:app=codex\x07"));
    let before = updates.get();
    assert!(before > 0);
    view.update(window, |view, cx| {
        wire.feed(view, cx, b"\x1b]7501;state=working:app=codex:msg=VGVzdA==\x07");
        wire.feed(view, cx, b"\x1b]7501;state=working:app=codex:title=VGVzdA==\x07");
    });
    assert_eq!(updates.get(), before);
}

#[gpui::test]
fn osc7501_rearms_a_seen_completion_even_when_one_read_contains_the_whole_turn(
    cx: &mut TestAppContext,
) {
    let (view, window, _) = open(cx);
    view.update(window, |view, cx| {
        let mut wire = Wire::install(view);
        wire.feed(view, cx, b"\x1b]7501;state=done:app=codex\x07");
        view.sync_activity_badges(cx);
        for coalesced in [true, false] {
            assert!(view.mark_completion_seen());
            assert_eq!(view.sidebar_activity(), SidebarActivity::Idle);
            assert_eq!(view.runtime_task_state(), RuntimeTaskState::Finished);
            view.set_output_visible(false, cx);

            if coalesced {
                wire.feed(
                    view,
                    cx,
                    b"\x1b]7501;state=working:app=codex\x07\x1b]7501;state=done:app=codex\x07",
                );
            } else {
                wire.feed(view, cx, b"\x1b]7501;state=working:app=codex\x07");
                assert_eq!(view.sidebar_activity(), SidebarActivity::Running);
                wire.feed(view, cx, b"\x1b]7501;state=done:app=codex\x07");
            }
            assert_eq!(view.sidebar_activity(), SidebarActivity::Done);
            assert!(!view.mark_completion_seen());
            view.sync_activity_badges(cx);
            assert_eq!(view.sidebar_activity(), SidebarActivity::Done);
            assert_eq!(view.runtime_task_state(), RuntimeTaskState::Finished);
            assert_eq!(
                view.runtime_agent().unwrap().state_source,
                RuntimeAgentStateSource::Osc7501
            );
            view.set_output_visible(true, cx);
        }
        assert!(view.mark_completion_seen());
        assert_eq!(view.sidebar_activity(), SidebarActivity::Idle);
    });
}

#[gpui::test]
fn osc7501_repeated_done_and_metadata_updates_keep_a_completion_seen(cx: &mut TestAppContext) {
    let (view, window, _) = open(cx);
    view.update(window, |view, cx| {
        let mut wire = Wire::install(view);
        let done = b"\x1b]7501;state=done:id=task:app=codex\x07";
        wire.feed(view, cx, done);
        assert!(view.mark_completion_seen());
        wire.feed(view, cx, done);
        assert_eq!(view.sidebar_activity(), SidebarActivity::Idle);
        wire.feed(view, cx, b"\x1b]7501;state=done:id=task:app=codex:msg=VGVzdA==\x07");
        assert_eq!(view.sidebar_activity(), SidebarActivity::Idle);
        wire.feed(view, cx, b"\x1b]7501;state=done:id=task:app=cargo\x07");
        assert_eq!(view.sidebar_activity(), SidebarActivity::Idle);
        assert!(view.runtime_agent().is_none());
        wire.feed(view, cx, done);
        assert_eq!(view.sidebar_activity(), SidebarActivity::Idle);
        wire.feed(
            view,
            cx,
            b"\x1b]7501;state=done:id=task/child\x07\x1b]7501;state=clear:id=task/child\x07",
        );
        assert_eq!(view.sidebar_activity(), SidebarActivity::Idle);
        wire.feed(view, cx, b"\x1b]7501;state=done:id=other:app=codex\x07");
        assert!(view.mark_completion_seen(), "a different id completed");
        wire.feed(view, cx, done);
        assert_eq!(view.sidebar_activity(), SidebarActivity::Idle);
        wire.feed(view, cx, b"\x1b]7501;state=clear:id=other\x07");
        view.sync_activity_badges(cx);
        assert_eq!(view.sidebar_activity(), SidebarActivity::Idle);
        assert!(!view.mark_completion_seen());
        assert_eq!(view.runtime_task_state(), RuntimeTaskState::Finished);
    });
}

#[gpui::test]
fn osc7501_drives_agent_state_child_priority_and_progress_without_notifications(
    cx: &mut TestAppContext,
) {
    let (view, window, _) = open(cx);
    let notifications = std::rc::Rc::new(std::cell::Cell::new(0));
    let count = notifications.clone();
    let _subscription = window.update(|_, cx| {
        cx.subscribe(&view, move |_, event, _| {
            if matches!(event, TerminalViewEvent::Notification(_)) {
                count.set(count.get() + 1);
            }
        })
    });
    view.update(window, |view, cx| {
        let mut wire = Wire::install(view);
        wire.feed(view, cx, b"\x1b]7501;state=working:app=codex:progress=35\x07");
        assert_eq!(view.runtime_task_state(), RuntimeTaskState::Running);
        assert_eq!(view.sidebar_activity(), SidebarActivity::Running);
        assert_eq!(view.progress, TaskProgress::Value(35));
        let agent = view.runtime_agent().unwrap();
        assert_eq!(agent.kind, "codex");
        assert_eq!(agent.state_source, RuntimeAgentStateSource::Osc7501);
        assert!(!agent.hook_seen);
        for _ in 0..4 {
            wire.feed(view, cx, b"\x1b]7501;state=blocked:id=worker:kind=permission\x07");
            view.refresh_agent_screen_state(cx);
            assert_eq!(view.runtime_task_state(), RuntimeTaskState::Attention);
            assert_eq!(view.sidebar_activity(), SidebarActivity::Attention);
            assert_eq!(view.runtime_agent().unwrap().kind, "codex");
        }
        assert_eq!(view.progress, TaskProgress::Paused(None));
        view.process_event(TermEvent::Progress { state: 0, value: None }, cx);
        assert_eq!(view.progress, TaskProgress::Paused(None));
        wire.feed(view, cx, b"\x1b]7501;state=clear:id=worker\x07");
        assert_eq!(view.runtime_task_state(), RuntimeTaskState::Running);
        wire.feed(view, cx, b"\x1b]7501;state=done:app=codex\x07\x1b]133;A\x07");
        view.finish_foreground_command(Some(0), cx);
        assert_eq!(view.runtime_task_state(), RuntimeTaskState::Finished);
        assert_eq!(view.progress, TaskProgress::None);
        view.process_event(TermEvent::Exit, cx);
        assert_eq!(view.runtime_task_state(), RuntimeTaskState::Finished);
        view.process_event(TermEvent::PtyFailure("fixture broken pipe".into()), cx);
        assert_eq!(view.runtime_task_state(), RuntimeTaskState::Failed);
        assert_eq!(view.sidebar_activity(), SidebarActivity::Failed);
    });
    assert_eq!(notifications.get(), 0);
}

#[gpui::test]
fn osc7501_overrides_conflicting_hooks_in_either_arrival_order(cx: &mut TestAppContext) {
    for hook_first in [true, false] {
        let session = if hook_first { "osc7501-hook-first" } else { "osc7501-hook-last" };
        let (view, window, _) = open(cx);
        view.update(window, |view, cx| {
            let mut wire = Wire::install(view);
            for (index, (report, state, badge, progress)) in [
                ("idle", RuntimeTaskState::Idle, SidebarActivity::Idle, TaskProgress::None),
                (
                    "working:progress=35",
                    RuntimeTaskState::Running,
                    SidebarActivity::Running,
                    TaskProgress::Value(35),
                ),
                ("done", RuntimeTaskState::Finished, SidebarActivity::Done, TaskProgress::None),
                (
                    "blocked:kind=question",
                    RuntimeTaskState::Attention,
                    SidebarActivity::Attention,
                    TaskProgress::Paused(None),
                ),
                (
                    "blocked:kind=permission:progress=40",
                    RuntimeTaskState::Attention,
                    SidebarActivity::Attention,
                    TaskProgress::Paused(Some(40)),
                ),
                (
                    "blocked:kind=auth",
                    RuntimeTaskState::Attention,
                    SidebarActivity::Attention,
                    TaskProgress::Paused(None),
                ),
                (
                    "error",
                    RuntimeTaskState::Failed,
                    SidebarActivity::CommandFailed,
                    TaskProgress::Error(None),
                ),
            ]
            .into_iter()
            .enumerate()
            {
                wire.feed(view, cx, b"\x1b]7501;state=clear\x07");
                let name = if state == RuntimeTaskState::Running {
                    "PermissionRequest"
                } else {
                    "UserPromptSubmit"
                };
                let event = hook(session, name, index as u64 + 1);
                if hook_first {
                    assert!(view.handle_ai_hook(&event, cx));
                }
                let bytes = format!("\x1b]7501;state={report}:app=claude-code\x07");
                wire.feed(view, cx, bytes.as_bytes());
                if !hook_first {
                    assert!(view.handle_ai_hook(&event, cx));
                }
                view.refresh_agent_screen_state(cx);
                assert_eq!(view.runtime_task_state(), state, "{report}, hook_first={hook_first}");
                assert_eq!(view.sidebar_activity(), badge);
                assert_eq!(view.progress, progress);
                let agent = view.runtime_agent().unwrap();
                assert_eq!(agent.state_source, RuntimeAgentStateSource::Osc7501);
                assert_eq!(
                    agent.attention_kind,
                    (state == RuntimeTaskState::Attention)
                        .then_some(crate::ai_hook::AttentionKind::Unknown)
                );
                assert_eq!(agent.session_id.as_deref(), Some(session));
                assert!(agent.hook_seen);
            }
        });
    }
}

fn hook(session: &str, name: &str, sequence: u64) -> crate::ai_hook::AiHookEvent {
    let payload = serde_json::json!({
        "hook_event_name": name,
        "session_id": session,
        "bridge_sequence": sequence,
    });
    let envelope = format!("nebula-hook/1 source=claude pane=42\n{payload}");
    crate::ai_hook::parse_remote_envelope(envelope.as_bytes(), Some(42)).unwrap()
}

#[gpui::test]
fn absent_or_cleared_osc7501_falls_back_to_hooks_then_screen(cx: &mut TestAppContext) {
    let (view, window, _) = open(cx);
    view.update(window, |view, cx| {
        let mut wire = Wire::install(view);
        view.running_program = Some("claude".into());
        wire.feed(
            view,
            cx,
            "Do you want to proceed?\r\n❯ 1. Yes\r\n2. No\r\nEsc to cancel".as_bytes(),
        );
        view.refresh_agent_screen_state(cx);
        assert_eq!(view.runtime_task_state(), RuntimeTaskState::Attention);
        assert_eq!(view.runtime_agent().unwrap().state_source, RuntimeAgentStateSource::Screen);
        assert_eq!(
            view.runtime_agent().unwrap().attention_kind,
            Some(crate::ai_hook::AttentionKind::Unknown)
        );
        wire.feed(view, cx, b"\x1b]7501;state=done:app=claude-code\x07");
        assert_eq!(view.runtime_task_state(), RuntimeTaskState::Finished);
        wire.feed(view, cx, b"\x1b]7501;state=clear\x07");
        assert_eq!(view.runtime_task_state(), RuntimeTaskState::Attention);
        assert_eq!(view.runtime_agent().unwrap().state_source, RuntimeAgentStateSource::Screen);

        assert!(view.handle_ai_hook(&hook("osc7501-fallback", "UserPromptSubmit", 1), cx));
        view.refresh_agent_screen_state(cx);
        assert_eq!(view.runtime_task_state(), RuntimeTaskState::Running);
        assert_eq!(view.runtime_agent().unwrap().state_source, RuntimeAgentStateSource::Hook);
        wire.feed(view, cx, b"\x1b]7501;state=error:app=claude-code\x07");
        assert_eq!(view.runtime_task_state(), RuntimeTaskState::Failed);
        wire.feed(view, cx, b"\x1b]7501;state=clear\x07\x1b]7501;state=invalid\x07");
        assert_eq!(view.runtime_task_state(), RuntimeTaskState::Running);
        assert_eq!(view.runtime_agent().unwrap().state_source, RuntimeAgentStateSource::Hook);
        assert_eq!(view.progress, TaskProgress::None);
        wire.feed(view, cx, b"\x1b]7501;state=idle:app=claude-code\x07");
        assert_eq!(view.runtime_task_state(), RuntimeTaskState::Idle);
        wire.feed(view, cx, b"\x1bc");
        assert_eq!(view.runtime_task_state(), RuntimeTaskState::Running);
        assert_eq!(view.runtime_agent().unwrap().state_source, RuntimeAgentStateSource::Hook);
    });
}

#[gpui::test]
fn osc7501_cannot_override_pane_failures(cx: &mut TestAppContext) {
    let (view, window, _) = open(cx);
    view.update(window, |view, cx| {
        let mut wire = Wire::install(view);
        assert!(view.handle_ai_hook(&hook("osc7501-pane-failure", "UserPromptSubmit", 1), cx));
        wire.feed(view, cx, b"\x1b]7501;state=done:app=claude-code\x07");
        assert_eq!(view.runtime_task_state(), RuntimeTaskState::Finished);
        view.error = Some("fixture transport failure".into());
        assert_eq!(view.runtime_task_state(), RuntimeTaskState::Failed);
        assert_eq!(view.sidebar_activity(), SidebarActivity::Failed);
    });
}

#[gpui::test]
fn osc7501_working_report_keeps_spinning_in_the_alternate_screen(cx: &mut TestAppContext) {
    let (view, window, _) = open(cx);
    view.update(window, |view, cx| {
        let mut wire = Wire::install(view);
        view.mark_command_running();
        view.running_program = Some("btop".into());
        wire.feed(view, cx, b"\x1b[?1049h");
        assert_eq!(view.sidebar_activity(), SidebarActivity::Idle);
        // 全屏推断只是弱证据，不能盖掉程序的显式报告（#805）。
        wire.feed(view, cx, b"\x1b]7501;state=working:app=cargo\x07");
        assert_eq!(view.runtime_task_state(), RuntimeTaskState::Running);
        assert_eq!(view.sidebar_activity(), SidebarActivity::Running);
    });
}

#[gpui::test]
fn osc7501_error_and_ris_do_not_leave_stale_taskbar_state(cx: &mut TestAppContext) {
    let (view, window, _) = open(cx);
    view.update(window, |view, cx| {
        let mut wire = Wire::install(view);
        wire.feed(view, cx, b"\x1b]7501;state=error:app=cargo\x07");
        assert_eq!(view.runtime_task_state(), RuntimeTaskState::Failed);
        assert_eq!(view.sidebar_activity(), SidebarActivity::CommandFailed);
        assert_eq!(view.progress, TaskProgress::Error(None));
        assert!(view.runtime_agent().is_none());
        wire.feed(view, cx, b"\x1bc");
        assert_eq!(view.runtime_task_state(), RuntimeTaskState::Idle);
        assert_eq!(view.progress, TaskProgress::None);
        view.process_event(TermEvent::Progress { state: 1, value: Some(50) }, cx);
        assert_eq!(view.progress, TaskProgress::Value(50));
        wire.feed(view, cx, b"\x1b]7501;state=working:app=claude-code:msg=ZG9uZQ==\x07");
        assert_eq!(view.runtime_task_state(), RuntimeTaskState::Running, "msg is not evidence");
        assert_eq!(view.runtime_agent().unwrap().kind, "claude");
        wire.feed(view, cx, b"\x1b]7501;state=clear\x07");
        assert_eq!(view.runtime_task_state(), RuntimeTaskState::Idle);
        assert_eq!(view.progress, TaskProgress::None);
    });
}

#[gpui::test]
fn editing_a_finished_agent_draft_does_not_restart_the_spinner(cx: &mut TestAppContext) {
    use crate::runtime_api::RuntimeKey;

    let (view, window, _) = open(cx);
    view.update(window, |view, cx| {
        let mut wire = Wire::install(view);
        view.suggest.last_committed = "pi".into();
        wire.feed(view, cx, b"\x1b]133;C\x07\x1b]7501;state=working:app=pi\x07");
        assert_eq!(view.sidebar_activity(), SidebarActivity::Running);
        wire.feed(view, cx, b"\x1b]7501;state=done:app=pi\x07");
        assert_eq!(view.runtime_task_state(), RuntimeTaskState::Finished);
        assert!(!view.runtime_agent().unwrap().hook_seen);

        view.runtime_prompt("x".into(), false, cx).unwrap();
        assert_eq!(view.runtime_task_state(), RuntimeTaskState::Idle);
        for key in [RuntimeKey::Backspace, RuntimeKey::Left] {
            view.runtime_send_key(key, Default::default(), 1, cx).unwrap();
            view.refresh_agent_screen_state(cx);
            view.sync_activity_badges(cx);
            assert_eq!(view.sidebar_activity(), SidebarActivity::Idle);
            assert_eq!(view.runtime_agent().unwrap().kind, "pi");
        }

        view.runtime_prompt("next".into(), true, cx).unwrap();
        assert_eq!(view.runtime_task_state(), RuntimeTaskState::Running);
        assert!(view.pending_runtime_submit.is_some());
        wire.feed(view, cx, b"next\x1b]7501;state=done:app=pi\x07");
        view.flush_pending_runtime_submit(cx);
        assert!(view.pending_runtime_submit.is_none());
        assert_eq!(view.runtime_task_state(), RuntimeTaskState::Running);
        wire.feed(view, cx, b"\x1b]7501;state=working:app=pi\x07");
        assert_eq!(view.sidebar_activity(), SidebarActivity::Running);
        wire.feed(view, cx, b"\x1b]7501;state=error:app=pi\x07");
        assert_eq!(view.runtime_task_state(), RuntimeTaskState::Failed);
        view.runtime_send_key(RuntimeKey::Left, Default::default(), 1, cx).unwrap();
        assert_eq!(view.sidebar_activity(), SidebarActivity::Idle);
        wire.feed(view, cx, b"\x1b]7501;state=working:app=pi\x07");
        assert_eq!(view.sidebar_activity(), SidebarActivity::Running);
        wire.feed(view, cx, b"\x1b]7501;state=done:app=pi\x07");
        assert_eq!(view.runtime_task_state(), RuntimeTaskState::Finished);
    });
}

#[gpui::test]
fn only_the_foreground_agents_own_result_can_retire_process_activity(cx: &mut TestAppContext) {
    let (view, window, _) = open(cx);
    view.update(window, |view, cx| {
        let mut wire = Wire::install(view);
        view.mark_command_running();
        view.running_program = Some("pi".into());
        for report in ["done:app=codex", "done:app=pi:id=worker", "error:app=cargo"] {
            let bytes = format!("\x1b]7501;state={report}\x07");
            wire.feed(view, cx, bytes.as_bytes());
            view.write_input(vec![b'x'], cx);
            assert_eq!(view.runtime_task_state(), RuntimeTaskState::Running, "{report}");
        }
        wire.feed(view, cx, b"\x1b]7501;state=done:app=pi\x07");
        view.write_input(vec![b'x'], cx);
        assert_eq!(view.runtime_task_state(), RuntimeTaskState::Idle);
        view.suggest.last_committed = "cargo build".into();
        wire.feed(view, cx, b"\x1b]133;A\x07\x1b]133;C\x07");
        assert_eq!(view.runtime_task_state(), RuntimeTaskState::Running);
        assert!(view.runtime_agent().is_none());

        assert!(view.handle_ai_hook(&hook("draft-with-hook", "UserPromptSubmit", 1), cx));
        wire.feed(view, cx, b"\x1b]7501;state=done:app=claude-code\x07");
        view.write_input(vec![b'x'], cx);
        assert_eq!(view.runtime_task_state(), RuntimeTaskState::Running);
        assert_eq!(view.runtime_agent().unwrap().state_source, RuntimeAgentStateSource::Hook);
    });
}

#[gpui::test]
fn retained_results_are_acknowledged_by_input_or_the_next_shell_command(cx: &mut TestAppContext) {
    for result in ["done", "error"] {
        let (view, window, _) = open(cx);
        view.update(window, |view, cx| {
            let mut wire = Wire::install(view);
            let report = format!("\x1b]7501;state={result}:app=codex\x07");
            wire.feed(view, cx, report.as_bytes());
            wire.feed(view, cx, b"\x1b]133;A\x07");
            assert!(view.effective_program_status().is_some(), "the prompt retains results");
            view.suggest.last_committed = "sleep 10".into();
            wire.feed(view, cx, b"\x1b]133;C\x07");
            assert_eq!(view.runtime_task_state(), RuntimeTaskState::Running);
            assert_eq!(view.progress, TaskProgress::None);
            assert!(view.runtime_agent().is_none(), "the old app cannot identify the new command");

            wire.feed(view, cx, report.as_bytes());
            assert!(view.effective_program_status().is_some(), "a fresh report rearms the result");
            view.write_input(vec![b'x'], cx);
            assert!(view.effective_program_status().is_none());
            assert_eq!(view.runtime_task_state(), RuntimeTaskState::Running);
            assert_eq!(view.progress, TaskProgress::None);
            wire.feed(view, cx, b"\x1b]7501;state=blocked:app=codex\x07");
            view.write_input(vec![b'y'], cx);
            assert_eq!(view.runtime_task_state(), RuntimeTaskState::Attention);
            assert_eq!(
                view.runtime_agent().unwrap().state_source,
                RuntimeAgentStateSource::Osc7501
            );
        });
    }
}

#[gpui::test]
fn command_start_cannot_acknowledge_a_later_report_in_the_same_read(cx: &mut TestAppContext) {
    let (view, window, _) = open(cx);
    view.update(window, |view, cx| {
        let mut wire = Wire::install(view);
        wire.feed(view, cx, b"\x1b]7501;state=done:app=codex\x07\x1b]133;A\x07");
        view.suggest.last_committed = "codex".into();
        wire.feed(view, cx, b"\x1b]133;C\x07\x1b]7501;state=error:app=codex\x07");
        assert_eq!(view.runtime_task_state(), RuntimeTaskState::Failed);
        assert_eq!(view.progress, TaskProgress::Error(None));
        assert_eq!(view.runtime_agent().unwrap().state_source, RuntimeAgentStateSource::Osc7501);
    });
}

#[gpui::test]
fn legacy_progress_survives_hooks_and_exit_without_protocol_ownership(cx: &mut TestAppContext) {
    for after_reset in [false, true] {
        let (view, window, _) = open(cx);
        let received = std::rc::Rc::new(std::cell::RefCell::new(Vec::new()));
        let progress = received.clone();
        let _subscription = window.update(|_, cx| {
            cx.subscribe(&view, move |_, event, _| {
                if let TerminalViewEvent::ProgressChanged(value) = event {
                    progress.borrow_mut().push(*value);
                }
            })
        });
        view.update(window, |view, cx| {
            let mut wire = Wire::install(view);
            if after_reset {
                wire.feed(view, cx, b"\x1b]7501;state=working\x07");
                wire.feed(view, cx, b"\x1bc");
            }
            wire.feed(view, cx, b"\x1b]7501;?\x07\x1b]7501;state=invalid\x07");
            assert!(!view.program_status_seen);
            wire.feed(view, cx, b"\x1b]9;4;1;25\x07");
            let session = format!("legacy-progress-{after_reset}");
            assert!(view.handle_ai_hook(&hook(&session, "UserPromptSubmit", 1), cx));
            view.apply_ssh_stage(crate::ssh_session::SshStage::Failed("disconnected".into()), cx);
            view.process_event(TermEvent::Exit, cx);
            assert_eq!(view.progress, TaskProgress::Value(25));
        });
        let expected = if after_reset {
            vec![TaskProgress::Indeterminate, TaskProgress::None, TaskProgress::Value(25)]
        } else {
            vec![TaskProgress::Value(25)]
        };
        assert_eq!(*received.borrow(), expected);
    }
}

#[gpui::test]
fn protocol_progress_changes_once_at_reset_or_transport_failure(cx: &mut TestAppContext) {
    for report in ["working", "blocked", "error"] {
        for boundary in ["ris", "clear", "pty", "ssh"] {
            let (view, window, _) = open(cx);
            let received = std::rc::Rc::new(std::cell::RefCell::new(Vec::new()));
            let progress = received.clone();
            let _subscription = window.update(|_, cx| {
                cx.subscribe(&view, move |_, event, _| {
                    if let TerminalViewEvent::ProgressChanged(value) = event {
                        progress.borrow_mut().push(*value);
                    }
                })
            });
            let expected = view.update(window, |view, cx| {
                let mut wire = Wire::install(view);
                let bytes = format!("\x1b]7501;state={report}:app=claude-code\x07");
                wire.feed(view, cx, bytes.as_bytes());
                let initial = view.progress;
                let session = format!("protocol-progress-{report}-{boundary}");
                assert!(view.handle_ai_hook(&hook(&session, "SessionEnd", 1), cx));
                assert_eq!(view.progress, initial);
                for _ in 0..2 {
                    match boundary {
                        "ris" => wire.feed(view, cx, b"\x1bc"),
                        "clear" => wire.feed(view, cx, b"\x1b]7501;state=clear\x07"),
                        "pty" => {
                            view.process_event(TermEvent::PtyFailure("broken pipe".into()), cx)
                        },
                        "ssh" => view.apply_ssh_stage(
                            crate::ssh_session::SshStage::Failed("disconnected".into()),
                            cx,
                        ),
                        _ => unreachable!(),
                    }
                    assert_eq!(view.progress, TaskProgress::None);
                    if matches!(boundary, "pty" | "ssh") {
                        assert_eq!(view.runtime_task_state(), RuntimeTaskState::Failed);
                        assert_eq!(view.sidebar_activity(), SidebarActivity::Failed);
                    }
                }
                wire.feed(view, cx, b"\x1b]9;4;1;25\x07");
                let mut expected = vec![initial, TaskProgress::None];
                if boundary == "ris" {
                    expected.push(TaskProgress::Value(25));
                }
                assert_eq!(view.progress, *expected.last().unwrap());
                expected
            });
            assert_eq!(*received.borrow(), expected, "{report}, {boundary}");
        }
    }
}
