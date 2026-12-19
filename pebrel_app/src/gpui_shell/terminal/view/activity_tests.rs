use super::startup_tests::{feed, open};
use super::*;
use crate::ai_agents::{AgentStatus, AgentStatusSource};
use crate::ai_hook::AiHookEvent;
use gpui::TestAppContext;

fn hook(session: &str, name: &str, sequence: u64) -> AiHookEvent {
    let payload = serde_json::json!({
        "hook_event_name": name,
        "session_id": session,
        "bridge_sequence": sequence,
    });
    let wire = format!("nebula-hook/1 source=claude pane=42\n{payload}");
    crate::ai_hook::parse_remote_envelope(wire.as_bytes(), Some(42)).unwrap()
}

/// 与远端 bridge 真实信封同构：`process=<pid:epoch>` 进程身份（每次 CLI
/// 启动都换新值，各自的状态文件里 bridge_sequence 从 1 重新计数）。
fn remote_hook(session: &str, name: &str, process: &str, sequence: u64) -> AiHookEvent {
    let payload = serde_json::json!({
        "hook_event_name": name,
        "session_id": session,
        "bridge_sequence": sequence,
    });
    let wire = format!("nebula-hook/1 source=claude process={process}\n{payload}");
    crate::ai_hook::parse_remote_envelope(wire.as_bytes(), None).unwrap()
}

#[gpui::test]
fn wsl_claude_session_end_without_shell_markers_clears_the_saved_agent(cx: &mut TestAppContext) {
    let (view, window, _) = open(cx);
    view.update(window, |view, cx| {
        view.suggest.suggest_env =
            crate::display::SuggestEnv::Wsl { distro: "session-end-434".into() };
        assert!(view.handle_ai_hook(&remote_hook("exited", "SessionStart", "434:1", 1), cx));
        let saved = view.session_agent().expect("running conversation is restorable");
        assert_eq!(saved.source, "claude");
        assert_eq!(saved.session_id.as_deref(), Some("exited"));
        assert_eq!(view.running_program.as_deref(), Some("claude"));
        assert!(view.handle_ai_hook(&remote_hook("exited", "SessionEnd", "434:1", 2), cx));
        view.prepare_ai_session_save(cx);
        assert!(view.session_agent().is_none(), "window close must not resume an exited CLI");
        assert!(view.ai_session.is_none());
        assert!(view.recovery.target.is_none());
        assert!(view.running_program.is_none());
        assert!(!view.ai_session_save_pending());
        assert_eq!(view.sidebar_activity(), SidebarActivity::Idle);
    });
}

#[gpui::test]
fn exiting_foreground_agent_emits_session_identity_changed_for_checkpoint(cx: &mut TestAppContext) {
    use std::cell::Cell;
    use std::rc::Rc;

    let (view, window, _) = open(cx);
    let identity_events = Rc::new(Cell::new(0usize));
    let observed = identity_events.clone();
    let _subscription = view.update(window, |_, cx| {
        cx.subscribe(&view, move |_, _, event, _| {
            if matches!(event, TerminalViewEvent::SessionIdentityChanged) {
                observed.set(observed.get() + 1);
            }
        })
    });

    view.update(window, |view, cx| {
        view.suggest.suggest_env =
            crate::display::SuggestEnv::Wsl { distro: "session-end-434".into() };
        assert!(view.handle_ai_hook(&remote_hook("exited", "SessionStart", "434:2", 1), cx));
        assert!(view.session_agent().is_some());
    });
    window.run_until_parked();
    let after_start = identity_events.get();
    assert!(after_start >= 1, "starting an agent must checkpoint its session identity");

    view.update(window, |view, cx| {
        assert!(view.handle_ai_hook(&remote_hook("exited", "SessionEnd", "434:2", 2), cx));
        assert!(view.session_agent().is_none());
    });
    window.run_until_parked();
    assert!(
        identity_events.get() > after_start,
        "SessionEnd must emit SessionIdentityChanged so session.json clears the exited agent"
    );

    let before_command_done = identity_events.get();
    view.update(window, |view, cx| {
        assert!(view.handle_ai_hook(&remote_hook("cmd-done", "SessionStart", "434:3", 1), cx));
    });
    window.run_until_parked();
    let after_second_start = identity_events.get();
    assert!(after_second_start > before_command_done);

    view.update(window, |view, cx| {
        view.process_event(
            TermEvent::CommandDone { exit_code: Some(0), empty_prompt_zone: false },
            cx,
        );
        assert!(view.session_agent().is_none());
    });
    window.run_until_parked();
    assert!(
        identity_events.get() > after_second_start,
        "CommandDone clearing an agent must emit SessionIdentityChanged"
    );
}

#[gpui::test]
fn runtime_attention_details_track_hook_requests_and_disappear_after_resolution(
    cx: &mut TestAppContext,
) {
    use crate::runtime_api::RuntimeTaskState;
    let (view, window, _) = open(cx);
    view.update(window, |view, cx| {
        for (index, (payload, expected)) in [
            (serde_json::json!({"hook_event_name":"PermissionRequest", "tool_name":"Bash"}), "permission"),
            (serde_json::json!({"hook_event_name":"PreToolUse", "tool_name":"AskUserQuestion", "tool_input":{"questions":[{"question":"Choose a scope", "options":[{"label":"Local"}, {"label":"All"}]}]}}), "selection"),
            (serde_json::json!({"hook_event_name":"PermissionRequest", "tool_name":"ExitPlanMode"}), "confirmation"),
        ].into_iter().enumerate() {
            let mut payload = payload;
            payload["session_id"] = "runtime-attention-details".into();
            payload["bridge_sequence"] = ((index + 1) as u64).into();
            let wire = format!("nebula-hook/1 source=claude pane=42\n{payload}");
            let event = crate::ai_hook::parse_remote_envelope(wire.as_bytes(), Some(42)).unwrap();
            assert!(view.handle_ai_hook(&event, cx));
            assert_eq!(view.runtime_task_state(), RuntimeTaskState::Attention);
            assert_eq!(serde_json::to_value(view.runtime_agent().unwrap()).unwrap()["attention_kind"], expected);
        }
        view.error = Some("transport failed".into());
        assert_eq!(view.runtime_task_state(), RuntimeTaskState::Failed);
        assert_eq!(view.runtime_agent().unwrap().attention_kind, None);
        view.error = None;
        assert!(view.handle_ai_hook(&hook("runtime-attention-details", "PostToolUse", 4), cx));
        assert_eq!(view.runtime_task_state(), RuntimeTaskState::Running);
        assert!(serde_json::to_value(view.runtime_agent().unwrap()).unwrap().get("attention_kind").is_none());
        view.finish_foreground_command(Some(0), cx);
        assert!(view.runtime_agent().is_none());
    });
}

#[gpui::test]
fn pi_redraw_anchor_follows_accepted_hook_and_command_lifecycle(cx: &mut TestAppContext) {
    use pebrel_terminal::term::test::TermSize;
    use pebrel_terminal::vte::ansi::Processor;

    let (view, window, _) = open(cx);
    view.update(window, |view, cx| {
        let event = |kind: &str, seq: u64| {
            crate::ai_hook::parse_remote_envelope(
                format!("nebula-hook/1 source=pi pane=42\n{{\"kind\":\"{kind}\",\"session_id\":\"redraw-policy\",\"bridge_sequence\":{seq}}}").as_bytes(),
                Some(42),
            ).unwrap()
        };
        let check = |view: &mut TerminalView, expected: usize| {
            let mut term = view.session.as_ref().unwrap().term.lock();
            term.resize(TermSize::new(60, 5));
            let mut stream = Processor::<pebrel_terminal::vte::ansi::StdSyncHandler>::default();
            let text = (0..12).map(|n| format!("ROW_{n:03}")).collect::<Vec<_>>().join("\r\n");
            let frame = format!("\x1b[?2026h\x1b[2J\x1b[H\x1b[3J{text}\x1b[?2026l");
            term.scroll_display(Scroll::Bottom);
            stream.advance(&mut *term, frame.as_bytes());
            term.scroll_display(Scroll::Top);
            term.scroll_display(Scroll::Delta(-2));
            stream.advance(&mut *term, frame.as_bytes());
            assert_eq!(term.grid().display_offset(), expected);
        };
        check(view, 0);
        assert!(view.handle_ai_hook(&event("session-start", 1), cx));
        check(view, 5);
        assert!(view.handle_ai_hook(&event("done", 2), cx));
        check(view, 5); // 回合结束不是 Pi 进程退出。
        assert!(view.handle_ai_hook(&event("session-end", 3), cx));
        check(view, 0);
        assert!(view.handle_ai_hook(&event("session-start", 4), cx));
        check(view, 5);
        view.finish_foreground_command(Some(0), cx);
        check(view, 0);
    });
}

fn screen(view: &mut TerminalView, text: &str) {
    feed(view, format!("\x1b[2J\x1b[H{}", text.replace('\n', "\r\n")).as_bytes());
}

#[gpui::test]
fn hook_lifecycle_cannot_be_rewritten_by_screen_words_or_idle_samples(cx: &mut TestAppContext) {
    let (view, window, _) = open(cx);
    view.update(window, |view, cx| {
        view.handle_ai_hook(&hook("authority", "UserPromptSubmit", 1), cx);
        for text in [
            "code: contains = [\"(y/n)\"]\n❯ \n? for shortcuts",
            "Do you want to proceed?\n❯ 1. Yes\n2. No\nEsc to cancel",
            "────────\n❯ \n────────\n? for shortcuts",
        ] {
            screen(view, text);
            for _ in 0..6 {
                view.refresh_agent_screen_state(cx);
            }
            assert_eq!(view.agent_activity.status(), AgentStatus::Working, "{text}");
            assert_eq!(view.agent_activity.source(), AgentStatusSource::Hook);
        }
        screen(view, "Do you want to proceed?\n❯ 1. Yes\n2. No\nEsc to cancel");
        view.handle_ai_hook(&hook("authority", "Stop", 2), cx);
        view.refresh_agent_screen_state(cx);
        assert_eq!(view.agent_activity.status(), AgentStatus::Done, "Stop is a terminal event");
        view.handle_ai_hook(&hook("authority", "PermissionRequest", 3), cx);
        assert_eq!(view.agent_activity.status(), AgentStatus::Blocked);
        screen(view, "────────\n❯ \n────────\n? for shortcuts");
        for _ in 0..6 {
            view.refresh_agent_screen_state(cx);
        }
        assert_eq!(
            view.agent_activity.status(),
            AgentStatus::Blocked,
            "only the owner can resolve its request"
        );
        view.handle_ai_hook(&hook("authority", "PostToolUse", 4), cx);
        assert_eq!(view.agent_activity.status(), AgentStatus::Working);
    });
}

#[gpui::test]
fn vanished_claude_form_restores_running_with_a_custom_status_footer(cx: &mut TestAppContext) {
    use crate::runtime_api::RuntimeTaskState;

    let (view, window, _) = open(cx);
    view.update(window, |view, cx| {
        view.running_program = Some("claude".into());
        view.agent_activity.begin_command(true);
        view.agent_activity.submitted();
        assert_eq!(view.runtime_task_state(), RuntimeTaskState::Running);

        screen(view, "Do you want to proceed?\n❯ 1. Yes\n2. No\nEsc to cancel · Tab to amend");
        for _ in 0..6 {
            view.refresh_agent_screen_state(cx);
            assert_eq!(view.agent_activity.status(), AgentStatus::Blocked);
            assert_eq!(view.agent_activity.source(), AgentStatusSource::Screen);
            assert_eq!(view.agent_activity.rule(), Some("live_form_blocked"));
            assert_eq!(view.sidebar_activity(), SidebarActivity::Attention);
            assert_eq!(view.runtime_task_state(), RuntimeTaskState::Attention);
        }

        // This running layout has no interrupt hint, and its four custom footer
        // lines push the input prompt outside prompt_idle's observation region.
        let running = "* Ideating… (1m 20s · 2.3k tokens)\n\n❯ \n\n状态 运行中\n模型 Claude Sonnet\n目录 /project\n上下文 12%";
        assert!(crate::ai_agents::detect("claude", running).is_none());
        screen(view, running);
        view.refresh_agent_screen_state(cx);
        assert_eq!(view.agent_activity.status(), AgentStatus::Blocked);
        assert_eq!(view.sidebar_activity(), SidebarActivity::Attention);
        assert_eq!(view.runtime_task_state(), RuntimeTaskState::Attention);

        for _ in 0..8 {
            view.refresh_agent_screen_state(cx);
            assert_eq!(view.agent_activity.status(), AgentStatus::Working);
            assert_eq!(view.agent_activity.source(), AgentStatusSource::Process);
            assert_eq!(view.agent_activity.rule(), None);
            assert_eq!(view.sidebar_activity(), SidebarActivity::Running);
            assert_eq!(view.runtime_task_state(), RuntimeTaskState::Running);
        }
    });
}

#[gpui::test]
fn nested_agent_hooks_do_not_finish_or_replace_the_primary_turn(cx: &mut TestAppContext) {
    let (view, window, _) = open(cx);
    view.update(window, |view, cx| {
        let mut main = hook("primary", "UserPromptSubmit", 1);
        main.agent_pid = Some(100);
        view.handle_ai_hook(&main, cx);
        for (index, name) in
            ["SessionStart", "Stop", "PermissionRequest", "SessionEnd"].iter().enumerate()
        {
            let mut nested = hook("nested", name, index as u64 + 1);
            nested.agent_pid = Some(200);
            view.handle_ai_hook(&nested, cx);
            assert_eq!(view.agent_activity.status(), AgentStatus::Working, "nested {name}");
            assert_eq!(view.ai_session.as_ref().unwrap().session_id, "primary");
        }
    });
}

#[gpui::test]
fn shell_metadata_cannot_replace_a_hook_owned_agent_identity(cx: &mut TestAppContext) {
    let (view, window, _) = open(cx);
    view.update(window, |view, cx| {
        view.handle_ai_hook(&hook("hook-owned-identity", "UserPromptSubmit", 1), cx);
        view.suggest.last_committed = "cc --resume".into();
        for title in ["NEBULA|/project|main|node", "NEBULA|/project|main"] {
            view.process_event(TermEvent::Title(title.into()), cx);
            view.on_command_start(cx);
            assert_eq!(view.running_program.as_deref(), Some("claude"));
            assert_eq!(view.ai_session.as_ref().unwrap().session_id, "hook-owned-identity");
            assert_eq!(view.agent_activity.source(), AgentStatusSource::Hook);
            assert_eq!(view.agent_activity.status(), AgentStatus::Working);
        }
    });
}

#[gpui::test]
fn omp_message_redraw_keeps_its_session_until_the_process_exits(cx: &mut TestAppContext) {
    let (view, window, _) = open(cx);
    view.update(window, |view, cx| {
        view.session.as_mut().unwrap().shell_pid = 4242;
        view.suggest.suggest_env = crate::display::SuggestEnv::Local;
        let wire = br#"nebula-hook/1 source=omp pane=42
{"kind":"session-start","session_id":"omp-message-redraw"}"#;
        let mut event = crate::ai_hook::parse_remote_envelope(wire, Some(42)).unwrap();
        event.agent_pid = Some(100);
        assert!(view.handle_ai_hook(&event, cx));
        view.on_command_start(cx);
        view.process_event(
            TermEvent::CommandDone { exit_code: Some(0), empty_prompt_zone: true },
            cx,
        );
        assert_eq!(view.ai_session.as_ref().unwrap().session_id, "omp-message-redraw");
        assert!(view.agent_activity.hook_seen());

        let gone = crate::process_tree::ActivityEvidence {
            agent: None,
            primary_present: Some(false),
            child_present: false,
            busy: false,
        };
        view.apply_activity_evidence(view.command_started, 4242, Some(100), Ok(gone), cx);
        assert!(view.ai_session.is_none());
        assert!(view.running_program.is_none());
        assert!(!view.agent_activity.hook_seen());

        view.on_command_start(cx);
        let wire = br#"nebula-hook/1 source=omp pane=42
{"kind":"session-start","session_id":"omp-real-error"}"#;
        let next = crate::ai_hook::parse_remote_envelope(wire, Some(42)).unwrap();
        assert!(view.handle_ai_hook(&next, cx));
        view.process_event(
            TermEvent::CommandDone { exit_code: Some(1), empty_prompt_zone: false },
            cx,
        );
        assert!(view.ai_session.is_none());
        assert!(view.last_command_failed);
    });
}

#[gpui::test]
fn hookless_omp_keeps_its_task_title_until_shell_completion(cx: &mut TestAppContext) {
    let (view, window, _) = open(cx);
    view.update(window, |view, cx| {
        view.session.as_mut().unwrap().shell_pid = 4242;
        view.suggest.suggest_env = crate::display::SuggestEnv::Local;
        view.process_event(TermEvent::CwdReport("/tmp/ddlclock".into()), cx);
        view.suggest.last_committed = "omp".into();
        view.on_command_start(cx);
        view.process_event(TermEvent::Title("π > title fixture".into()), cx);
        let title = view.tab_label(cx);
        assert!(title.contains("title fixture"));
        view.suggest.last_committed = "a message typed into OMP".into();
        view.process_event(TermEvent::CommandStart, cx);
        view.process_event(
            TermEvent::CommandDone { exit_code: Some(0), empty_prompt_zone: true },
            cx,
        );
        assert_eq!(view.tab_label(cx), title);
        assert_eq!(view.running_program.as_deref(), Some("omp"));
        view.process_event(
            TermEvent::CommandDone { exit_code: Some(0), empty_prompt_zone: false },
            cx,
        );
        assert!(view.running_program.is_none());
        assert_eq!(view.tab_label(cx), "ddlclock");
    });
}

#[gpui::test]
fn command_end_clears_progress_and_stale_agent_state(cx: &mut TestAppContext) {
    let (view, window, _) = open(cx);
    view.update(window, |view, cx| {
        for code in [0, 1] {
            view.suggest.last_committed = "pi update --extensions".into();
            view.on_command_start(cx);
            view.process_event(TermEvent::Progress { state: 3, value: None }, cx);
            assert_eq!(view.sidebar_activity(), SidebarActivity::Running);
            view.process_event(
                TermEvent::CommandDone { exit_code: Some(code), empty_prompt_zone: false },
                cx,
            );
            screen(view, "◦ Working (1s • esc to interrupt)\n› Ask Codex to do anything");
            view.refresh_agent_screen_state(cx);
            assert_eq!(view.progress, crate::taskbar::TaskProgress::None);
            assert_eq!(view.agent_activity.status(), AgentStatus::Unknown);
            assert_eq!(
                view.sidebar_activity(),
                if code == 0 { SidebarActivity::Idle } else { SidebarActivity::CommandFailed }
            );
        }
    });
}

#[gpui::test]
fn failed_local_snapshot_does_not_finish_a_shell_builtin(cx: &mut TestAppContext) {
    let (view, window, _) = open(cx);
    view.update(window, |view, cx| {
        view.suggest.last_committed = "Start-Sleep -Seconds 30".into();
        view.suggest.suggest_env = crate::display::SuggestEnv::Local;
        view.on_command_start(cx);
        view.session.as_mut().unwrap().shell_pid = u32::MAX;
        view.command_started = Some(std::time::Instant::now() - std::time::Duration::from_secs(4));
        view.reconcile_shell_activity(cx);
        assert!(!view.command_running_disproved);
        assert_eq!(view.sidebar_activity(), SidebarActivity::Running);
    });
}

/// 无集成的嵌套交互 shell（Cygwin fish 等）没有 133;D 完成边；OSC 7 随它
/// 每次提示符渲染到达，必须充当「命令结束、回到提示符」的边，否则进入
/// fish 后每个 Enter 的弱推断标记都永远等不到完成（用户 10-10 报障）。
#[gpui::test]
fn cwd_report_finishes_a_command_inside_an_unintegrated_nested_shell(cx: &mut TestAppContext) {
    let (view, window, _) = open(cx);
    view.update(window, |view, cx| {
        // fish 提示符上的提交：commit_line 的弱推断路径（无 133;C 参与）。
        view.suggest.last_committed = "cd /cygdrive/d/project".into();
        view.mark_command_running();
        assert_eq!(view.sidebar_activity(), SidebarActivity::Running);
        // fish 画下一个提示符时的 OSC 7 上报：cwd 信号本身不是完成证据，
        // 只排程进程树探测，运行态当场必须维持。
        view.process_event(TermEvent::CwdReport("/cygdrive/d/project".into()), cx);
        assert!(view.command_running, "OSC 7 alone is a cwd signal, not completion");
        assert_eq!(view.cwd, "/cygdrive/d/project", "the report still updates the cwd");
        // 进程树只剩交互 shell（bash 根 + 接管的 fish）→ 回到提示符，清运行态。
        let at_prompt = vec![
            crate::process_tree::ProcessEntry {
                pid: 1,
                parent_pid: 0,
                depth: 0,
                executable: "bash.exe".into(),
            },
            crate::process_tree::ProcessEntry {
                pid: 2,
                parent_pid: 1,
                depth: 1,
                executable: "fish.exe".into(),
            },
        ];
        let started = view.command_started;
        view.apply_osc7_prompt_evidence(started, Ok(at_prompt), cx);
        assert!(!view.command_running);
        assert!(view.command_started.is_none());
        assert_eq!(view.sidebar_activity(), SidebarActivity::Idle);
        // 已被进程反证/完成的命令不受影响；hook 拥有的 agent 回合不走这条弱边。
        view.handle_ai_hook(&hook("osc7-not-mine", "UserPromptSubmit", 1), cx);
        view.mark_command_running();
        assert_eq!(view.sidebar_activity(), SidebarActivity::Running);
        view.process_event(TermEvent::CwdReport("/cygdrive/d/other".into()), cx);
        let started = view.command_started;
        view.apply_osc7_prompt_evidence(
            started,
            Ok(vec![crate::process_tree::ProcessEntry {
                pid: 1,
                parent_pid: 0,
                depth: 0,
                executable: "bash.exe".into(),
            }]),
            cx,
        );
        assert_eq!(
            view.sidebar_activity(),
            SidebarActivity::Running,
            "a hook-owned turn ignores the weak OSC 7 edge"
        );
    });
}

/// 运行中的命令自己发出的 OSC 7 不是完成证据（评审反例：
/// `bash -c 'printf "]7;file://localhost/tmp"; sleep 60'`）——
/// 进程树里 sleep 还在，弱推断的运行态必须保持。
#[gpui::test]
fn a_running_command_emitting_osc7_does_not_finish_itself(cx: &mut TestAppContext) {
    let (view, window, _) = open(cx);
    view.update(window, |view, cx| {
        view.suggest.last_committed = "bash -c 'printf osc7; sleep 60'".into();
        view.mark_command_running();
        assert_eq!(view.sidebar_activity(), SidebarActivity::Running);
        // 命令运行中上报了一个目录。
        view.process_event(TermEvent::CwdReport("/tmp".into()), cx);
        assert!(view.command_running, "the cwd report alone changes nothing");
        // 进程树：根 shell → bash -c → sleep —— 存在非 shell 子进程，否决。
        let command_running_tree = vec![
            crate::process_tree::ProcessEntry {
                pid: 1,
                parent_pid: 0,
                depth: 0,
                executable: "bash.exe".into(),
            },
            crate::process_tree::ProcessEntry {
                pid: 2,
                parent_pid: 1,
                depth: 1,
                executable: "bash.exe".into(),
            },
            crate::process_tree::ProcessEntry {
                pid: 3,
                parent_pid: 2,
                depth: 2,
                executable: "sleep.exe".into(),
            },
        ];
        let started = view.command_started;
        view.apply_osc7_prompt_evidence(started, Ok(command_running_tree), cx);
        assert!(view.command_running, "a live command child vetoes the prompt inference");
        assert_eq!(view.sidebar_activity(), SidebarActivity::Running);
        // sleep 退出后同样的上报才构成回到提示符的证据。
        let at_prompt = vec![
            crate::process_tree::ProcessEntry {
                pid: 1,
                parent_pid: 0,
                depth: 0,
                executable: "bash.exe".into(),
            },
            crate::process_tree::ProcessEntry {
                pid: 2,
                parent_pid: 1,
                depth: 1,
                executable: "fish.exe".into(),
            },
        ];
        let started = view.command_started;
        view.apply_osc7_prompt_evidence(started, Ok(at_prompt), cx);
        assert!(!view.command_running);
        assert_eq!(view.sidebar_activity(), SidebarActivity::Idle);
    });
}

#[gpui::test]
fn ssh_shell_prompt_return_clears_a_command_without_a_done_marker(cx: &mut TestAppContext) {
    let (view, window, _) = open(cx);
    view.update(window, |view, cx| {
        view.suggest.suggest_env =
            crate::display::SuggestEnv::Ssh { destination: "user@example.test".into() };
        view.suggest.last_committed = "sleep 30".into();
        view.suggest.pending_command_prompt = Some("user@host:~$".into());
        view.on_command_start(cx);
        screen(view, "quiet remote work");
        for _ in 0..6 {
            view.refresh_agent_screen_state(cx);
        }
        assert_eq!(view.sidebar_activity(), SidebarActivity::Running, "silence is not completion");
        screen(view, "user@host:~$ next command");
        view.refresh_agent_screen_state(cx);
        assert_eq!(
            view.sidebar_activity(),
            SidebarActivity::Running,
            "nonempty draft is not an empty prompt"
        );
        screen(view, "user@host:~$ ");
        view.refresh_agent_screen_state(cx);
        assert_eq!(view.sidebar_activity(), SidebarActivity::Idle);
        assert!(view.running_program.is_none());
        assert!(view.command_started.is_none());
    });
}

#[gpui::test]
fn ssh_clock_prompt_clears_codex_identity_after_exit_without_hooks(cx: &mut TestAppContext) {
    let (view, window, _) = open(cx);
    view.update(window, |view, cx| {
        view.ssh_destination = Some("dev@fixture".into());
        view.suggest.suggest_env =
            crate::display::SuggestEnv::Ssh { destination: "dev@fixture".into() };
        view.suggest.last_committed = "codex".into();
        view.suggest.pending_command_prompt = Some("[08:19:10] dev@fixture:~$".into());
        view.on_command_start(cx);
        assert_eq!(view.runtime_agent().unwrap().kind, "codex");
        screen(view, "[08:19:12] dev@other:~$ ");
        view.refresh_agent_screen_state(cx);
        assert!(view.runtime_agent().is_some());
        screen(view, "[08:19:13] dev@fixture:~$ ");
        view.refresh_agent_screen_state(cx);
        assert!(view.runtime_agent().is_none());
        assert_eq!(view.sidebar_activity(), SidebarActivity::Idle);
    });
}

/// SSH pane 里 agent 的两个会话周期：退出后再次启动，新 CLI 进程的
/// SessionStart 必须重新建立身份（图标/状态/摘要的输入），无论上一个会话的
/// 收尾事件是否完整到达（SessionEnd 在 bridge 通道上有真实丢失路径）。
#[gpui::test]
fn ssh_agent_second_launch_reestablishes_identity(cx: &mut TestAppContext) {
    let (view, window, _) = open(cx);
    view.update(window, |view, cx| {
        view.ssh_destination = Some("build@example.test".into());
        view.suggest.suggest_env =
            crate::display::SuggestEnv::Ssh { destination: "build@example.test".into() };

        // ---- 会话 1：用户键入 claude 回车（133;C + bridge SessionStart）----
        view.suggest.last_committed = "claude".into();
        view.process_event(TermEvent::CommandStart, cx);
        assert!(view.handle_ai_hook(&remote_hook("s1", "SessionStart", "100:1", 1), cx));
        assert!(view.handle_ai_hook(&remote_hook("s1", "UserPromptSubmit", "100:1", 2), cx));
        assert_eq!(view.running_program.as_deref(), Some("claude"));
        view.process_event(TermEvent::Title("✳ 修复登录跳转".into()), cx);
        assert_eq!(view.title, "✳ 修复登录跳转", "first session's title is live");
        assert_eq!(view.sidebar_activity(), SidebarActivity::Running);

        // ---- 退出：SessionEnd 丢失（bridge 忙/超时），只剩 133;D 收尾 ----
        view.process_event(
            TermEvent::CommandDone { exit_code: Some(0), empty_prompt_zone: false },
            cx,
        );
        assert_eq!(view.running_program, None, "command boundary clears identity");

        // ---- 会话 2：新 CLI 进程（process 换新、序号从 1 重来）----
        view.suggest.last_committed = "claude".into();
        view.process_event(TermEvent::CommandStart, cx);
        assert!(
            view.handle_ai_hook(&remote_hook("s2", "SessionStart", "200:9", 1), cx),
            "the second session's SessionStart must be accepted"
        );
        assert_eq!(view.running_program.as_deref(), Some("claude"));
        view.process_event(TermEvent::Title("✳ 继续修分页".into()), cx);
        assert_eq!(view.title, "✳ 继续修分页", "second session's title is live");
        assert!(
            view.handle_ai_hook(&remote_hook("s2", "UserPromptSubmit", "200:9", 2), cx),
            "the second session's turn hooks must be accepted"
        );
        assert_eq!(view.sidebar_activity(), SidebarActivity::Running);

        // ---- 变体：SessionEnd 完整到达的收尾同样不得卡住下一次进入 ----
        assert!(view.handle_ai_hook(&remote_hook("s2", "SessionEnd", "200:9", 3), cx));
        view.suggest.last_committed = "claude".into();
        view.process_event(TermEvent::CommandStart, cx);
        assert!(view.handle_ai_hook(&remote_hook("s3", "SessionStart", "300:4", 1), cx));
        assert_eq!(view.running_program.as_deref(), Some("claude"));
    });
}

/// CLI 2.x 底部 chrome 长到 5 个非空行的 idle 屏（ai_agents.rs 同源 fixture）：
/// ❯ 在自底向上第 6 行，prompt_idle 命中；❯ 后是 NBSP。
const CLAUDE_IDLE_SCREEN: &str = "╭─── Claude Code v2.1.286 ───╮\n\
                                   ────────────────────────────────────────────────────\n\
                                   ❯\u{a0}\n\
                                   ────────────────────────────────────────────────────\n\
                                   \x20 ⚠ Transcript saving is off — inherited session\n\
                                   \x20 🧠glm-5.3 | 📁Fleet | 🌿feature/left_tree*\n\
                                   \x20 ⏳5h 🟢 20% 2h7m | 📅MCP 13/1000\n\
                                   \x20 ⏵⏵ auto mode on (shift+tab to cycle)";

/// Working and idle screen layouts are deliberately different from Hook state.
const CLAUDE_WORKING_SCREEN: &str = "  ⎿  Running…\n\
                                     ✶ Moseying… (8m 42s · ↓ 18.3k tokens)\n\
                                     ────────────────────────────────────────\n\
                                     ❯ \n\
                                     ────────────────────────────────────────\n\
                                     \x20 ⏵⏵ bypass permissions on (shift+tab to cycle)\n\
                                     \x20 ↳ queued\n\
                                     \x20 ⏸ esc to interrupt · ? for shortcuts · ← for agents";

#[gpui::test]
fn remote_hook_states_are_not_rewritten_by_idle_or_working_screens(cx: &mut TestAppContext) {
    let (view, window, _) = open(cx);
    view.update(window, |view, cx| {
        view.ssh_destination = Some("build@example.test".into());
        view.suggest.suggest_env =
            crate::display::SuggestEnv::Ssh { destination: "build@example.test".into() };
        for (index, (event, expected)) in [
            ("UserPromptSubmit", AgentStatus::Working),
            ("PermissionRequest", AgentStatus::Blocked),
            ("PostToolUse", AgentStatus::Working),
            ("Stop", AgentStatus::Done),
        ]
        .into_iter()
        .enumerate()
        {
            view.handle_ai_hook(&hook("explicit-remote", event, index as u64 + 1), cx);
            view.agent_activity.backdate_activity_for_test(std::time::Duration::from_secs(3600));
            for text in [CLAUDE_IDLE_SCREEN, CLAUDE_WORKING_SCREEN] {
                screen(view, text);
                for _ in 0..4 {
                    view.refresh_agent_screen_state(cx);
                }
                assert_eq!(view.agent_activity.status(), expected);
                assert_eq!(view.agent_activity.source(), AgentStatusSource::Hook);
            }
            assert_eq!(view.running_program.as_deref(), Some("claude"));
        }
    });
}

#[gpui::test]
fn output_rule_source_does_not_turn_a_working_codex_into_attention(cx: &mut TestAppContext) {
    let (view, window, _) = open(cx);
    view.update(window, |view, cx| {
        view.running_program = Some("codex".into());
        screen(view, "  { contains = [\"(y/n)\"] },\n  { contains = [\"[y/n]\"] },\n]\n\n◦ Working (12m 36s • esc to interrupt)\n\n› Ask Codex to do anything");
        view.refresh_agent_screen_state(cx);
        assert_eq!(view.agent_activity.status(), AgentStatus::Working);
        assert_eq!(view.sidebar_activity(), SidebarActivity::Running);
    });
}

#[gpui::test]
fn ignored_idle_notification_does_not_reopen_the_hook_ordering_gate(cx: &mut TestAppContext) {
    let (view, window, _) = open(cx);
    view.update(window, |view, cx| {
        for name in ["UserPromptSubmit", "Stop", "Notification", "PostToolUse"] {
            let wire = format!("nebula-hook/1 source=claude\n{{\"hook_event_name\":\"{name}\",\"session_id\":\"idle-notification-order\"}}");
            let Some(event) = crate::ai_hook::parse_remote_envelope(wire.as_bytes(), Some(42))
            else {
                // An untyped notification is not a waiting signal and never reaches the view.
                assert_eq!(name, "Notification");
                continue;
            };
            view.handle_ai_hook(&event, cx);
            if name != "UserPromptSubmit" {
                assert_eq!(view.agent_activity.status(), AgentStatus::Done, "{name}");
            }
        }
    });
}

#[gpui::test]
fn ssh_bell_does_not_report_a_blocked_or_finished_command(cx: &mut TestAppContext) {
    let (view, window, _) = open(cx);
    view.update(window, |view, cx| {
        view.suggest.suggest_env =
            crate::display::SuggestEnv::Ssh { destination: "user@example.test".into() };
        view.suggest.last_committed = "sleep 30".into();
        view.on_command_start(cx);
        view.on_bell(cx);
        assert_eq!(view.sidebar_activity(), SidebarActivity::Running);
        assert!(!view.awaiting_input);
    });
}

#[gpui::test]
fn agent_shift_enter_reaches_pty_without_committing_shell_history(cx: &mut TestAppContext) {
    for (program, expected) in [("claude", b"\n".as_slice()), ("codebuddy", b"\x1b\r")] {
        let (view, window, receiver) = open(cx);
        window.update(|window, cx| {
            view.update(cx, |view, cx| {
                view.running_program = Some(program.into());
                view.suggest.last_committed = program.into();
                view.suggest.line_buf = "a multiline prompt".into();
                feed(view, b"\x1b[?9001h");
                view.on_key_down(
                    &KeyDownEvent {
                        keystroke: gpui::Keystroke::parse("shift-enter").unwrap(),
                        is_held: false,
                        prefer_character_input: false,
                    },
                    window,
                    cx,
                );
                assert_eq!(view.suggest.last_committed, program);
                assert!(
                    view.suggest.line_buf.is_empty(),
                    "multiline invalidates the single-line shadow"
                );
            });
        });
        let bytes: Vec<u8> = receiver
            .try_iter()
            .filter_map(|message| match message {
                Msg::Input(bytes) => Some(bytes.into_owned()),
                _ => None,
            })
            .flatten()
            .collect();
        assert_eq!(bytes, expected);
    }
}

#[gpui::test]
fn fullscreen_tui_keeps_running_state_without_spinning_the_badge(cx: &mut TestAppContext) {
    use crate::runtime_api::RuntimeTaskState;

    let (view, window, _) = open(cx);
    view.update(window, |view, cx| {
        view.mark_command_running();
        view.running_program = Some("lazygit".into());
        assert_eq!(view.sidebar_activity(), SidebarActivity::Running);

        // lazygit/btop 占据 alternate screen：在等人操作，不转圈（#805）。
        feed(view, b"\x1b[?1049h");
        assert_eq!(view.runtime_task_state(), RuntimeTaskState::Running);
        assert_eq!(view.sidebar_activity(), SidebarActivity::Idle);

        // 自报进度的全屏程序仍由 OSC 9;4 驱动 badge。
        view.progress = crate::taskbar::TaskProgress::Indeterminate;
        assert_eq!(view.sidebar_activity(), SidebarActivity::Running);
        view.progress = crate::taskbar::TaskProgress::None;

        // 未就绪的 SSH 连接是真正的等待。
        view.ssh_stage = Some(crate::ssh_session::SshStage::Authenticate);
        assert_eq!(view.sidebar_activity(), SidebarActivity::Running);
        view.ssh_stage = Some(crate::ssh_session::SshStage::Ready);
        assert_eq!(view.sidebar_activity(), SidebarActivity::Idle);

        // 全屏形态的 Agent 照常转圈。
        view.running_program = Some("opencode".into());
        assert_eq!(view.sidebar_activity(), SidebarActivity::Running);
        view.running_program = Some("lazygit".into());

        // 回到主屏（程序退出前的长尾输出）恢复 spinner。
        feed(view, b"\x1b[?1049l");
        assert_eq!(view.sidebar_activity(), SidebarActivity::Running);
    });
}

#[gpui::test]
fn fullscreen_multiplexer_keeps_spinning_for_hook_owned_work(cx: &mut TestAppContext) {
    for program in ["tmux", "screen"] {
        let (view, window, _) = open(cx);
        view.update(window, |view, cx| {
            view.mark_command_running();
            view.running_program = Some(program.into());
            feed(view, b"\x1b[?1049h");
            assert_eq!(view.sidebar_activity(), SidebarActivity::Idle, "{program}");

            let session = format!("inside-{program}");
            assert!(view.handle_ai_hook(&hook(&session, "UserPromptSubmit", 1), cx));
            assert_eq!(view.sidebar_activity(), SidebarActivity::Running, "{program}");

            // Hook ownership still wins when a process probe reports the multiplexer.
            view.running_program = Some(program.into());
            assert_eq!(view.sidebar_activity(), SidebarActivity::Running, "{program}");
        });
    }
}

#[gpui::test]
fn line_height_hot_apply_updates_grid_and_pointer_geometry(cx: &mut TestAppContext) {
    let (view, window, receiver) = open(cx);
    view.update(window, |view, cx| {
        view.grid_synced = true;
        let content = gpui::size(px(800.0), px(400.0));
        for multiplier in [1.0, 2.0, 0.5] {
            cx.global_mut::<Settings>().terminal_line_height = Some(multiplier);
            view.apply_settings(cx);
            let height = view.line_height_for_metrics(20.0, 1.0);
            view.set_layout(gpui::point(px(0.0), px(0.0)), px(10.0), height, content, 1.0, cx);
            assert_eq!(view.rows, (400.0 / height.as_f32()).floor() as usize);
            assert_eq!(view.line_height, height);
            let size = receiver
                .try_iter()
                .find_map(|message| match message {
                    Msg::ResizeGrid(size) => Some(size),
                    _ => None,
                })
                .expect("changed geometry must reach the terminal event loop");
            assert_eq!(size.num_lines as usize, view.rows);
            assert_eq!(size.num_cols as usize, view.cols);
            // This fixture has no I/O pump; consume its queued resize as the event loop does.
            view.session.as_ref().unwrap().term.lock().resize(size);
            let (point, _) = view.grid_point(gpui::point(px(15.0), height * 2.5));
            assert_eq!(point.line, pebrel_terminal::index::Line(2));
            assert_eq!(point.column, pebrel_terminal::index::Column(1));
            let term = view.session.as_ref().unwrap().term.lock();
            assert_eq!(term.screen_lines(), view.rows);
        }
    });
}

/// A restored Codex form ends with its live model footer; the multiplexer's
/// status line below it hides that anchor from whole-screen identity.
const CODEX_RESTORED_SCREEN: &str =
    "› Ask Codex to do anything\n\n  gpt-5.5 high · 74% left · ~/projects/nebula";
const MULTIPLEXER_STATUS: &str =
    "[cl2] 0:bash*                                   \"Issue\" 20:22 04-Nov-26";

fn launcher_pane(view: &mut TerminalView) {
    view.ssh_destination = Some("ops@example.test".into());
    view.suggest.suggest_env =
        crate::display::SuggestEnv::Ssh { destination: "ops@example.test".into() };
    // A launcher script exec'd the multiplexer; its name is not a known client.
    view.running_program = Some("mydev".into());
}

#[gpui::test]
fn an_unobserved_multiplexer_client_relays_the_agent_identity_on_screen(cx: &mut TestAppContext) {
    use std::sync::atomic::Ordering;

    let (view, window, _) = open(cx);
    view.update(window, |view, cx| {
        launcher_pane(view);
        screen(view, &format!("{CODEX_RESTORED_SCREEN}\n{MULTIPLEXER_STATUS}"));
        view.refresh_agent_screen_state(cx);
        assert_eq!(view.running_program.as_deref(), Some("mydev"), "no process evidence yet");

        // The remote PTY is owned by a multiplexer client whose server this
        // account cannot query, so no pane-scoped observation will arrive.
        view.session.as_ref().unwrap().multiplexer_client.store(true, Ordering::Relaxed);
        view.refresh_agent_screen_state(cx);
        assert_eq!(view.running_program.as_deref(), Some("codex"));

        screen(view, &format!("dev@host:~/projects/nebula$\n{MULTIPLEXER_STATUS}"));
        view.refresh_agent_screen_state(cx);
        assert_eq!(view.running_program.as_deref(), Some("codex"), "a redraw keeps the Agent");

        view.remote_activity.passthrough_missing =
            Some(std::time::Instant::now() - super::remote_activity::PASSTHROUGH_RELEASE);
        view.refresh_agent_screen_state(cx);
        assert_eq!(view.running_program.as_deref(), Some("mydev"), "the Agent left the pane");
        assert!(view.ai_session.is_none());

        screen(view, &format!("{CODEX_RESTORED_SCREEN}\n{MULTIPLEXER_STATUS}"));
        view.refresh_agent_screen_state(cx);
        assert_eq!(view.running_program.as_deref(), Some("codex"), "a later Agent is identified");
    });
}

#[gpui::test]
fn a_known_remote_pane_without_a_current_observation_keeps_outer_evidence(cx: &mut TestAppContext) {
    use std::sync::atomic::Ordering;

    let (view, window, _) = open(cx);
    view.update(window, |view, cx| {
        launcher_pane(view);
        let session = view.session.as_ref().unwrap();
        session.multiplexer_client.store(true, Ordering::Relaxed);
        *session.resume_target.lock().unwrap() = Some(crate::ssh_session::ResumeTarget::sample());
        assert!(!view.observing_tmux(), "a target alone is not an observation");
        screen(view, &format!("{MULTIPLEXER_STATUS}\n{CODEX_RESTORED_SCREEN}"));
        view.refresh_agent_screen_state(cx);
        assert_eq!(view.running_program.as_deref(), Some("codex"));
        assert_eq!(view.agent_activity.source(), AgentStatusSource::Screen);
    });
}

#[gpui::test]
fn interactive_ssh_login_keeps_running_without_a_permanent_spinner(cx: &mut TestAppContext) {
    use crate::runtime_api::RuntimeTaskState;

    for command in [
        "ssh user@example.test",
        "ssh -p 2222 user@example.test",
        r"C:\Windows\System32\OpenSSH\ssh.exe user@example.test",
        "pebrel ssh user@example.test",
    ] {
        let (view, window, _) = open(cx);
        view.update(window, |view, cx| {
            view.suggest.last_committed = command.into();
            view.on_command_start(cx);
            // 停在主屏的远端 shell（#857）：仍是运行中且关闭需确认，但不转圈。
            assert!(!view.term_mode().contains(TermMode::ALT_SCREEN));
            assert_eq!(view.runtime_task_state(), RuntimeTaskState::Running, "{command}");
            assert!(view.busy_process().is_some(), "{command}");
            assert_eq!(view.sidebar_activity(), SidebarActivity::Idle, "{command}");

            view.progress = crate::taskbar::TaskProgress::Indeterminate;
            assert_eq!(view.sidebar_activity(), SidebarActivity::Running);
            view.progress = crate::taskbar::TaskProgress::None;
            view.ssh_stage = Some(crate::ssh_session::SshStage::Authenticate);
            assert_eq!(view.sidebar_activity(), SidebarActivity::Running);
            view.ssh_stage = None;

            // A remote program reported by shell integration owns its own activity.
            view.running_program = Some("make".into());
            assert_eq!(view.sidebar_activity(), SidebarActivity::Running);
            view.running_program = Some("claude".into());
            view.agent_activity.begin_command(true);
            view.agent_activity.submitted();
            assert_eq!(view.sidebar_activity(), SidebarActivity::Running);

            view.finish_foreground_command(Some(0), cx);
            view.suggest.last_committed = "cargo test".into();
            view.on_command_start(cx);
            assert_eq!(view.sidebar_activity(), SidebarActivity::Running);
        });
    }
}

#[gpui::test]
fn ssh_remote_commands_and_noninteractive_modes_keep_their_spinner(cx: &mut TestAppContext) {
    for command in [
        "ssh example.test make",
        "ssh -T example.test",
        "ssh -N -L 8000:localhost:80 example.test",
        "ssh -G example.test",
        "ssh example.test && cargo test",
    ] {
        let (view, window, _) = open(cx);
        view.update(window, |view, cx| {
            view.suggest.last_committed = command.into();
            view.on_command_start(cx);
            assert_eq!(view.sidebar_activity(), SidebarActivity::Running, "{command}");
        });
    }
}

#[gpui::test]
fn ssh_login_classification_does_not_leak_into_the_next_pasted_command(cx: &mut TestAppContext) {
    for runtime_prompt in [false, true] {
        let (view, window, _) = open(cx);
        view.update(window, |view, cx| {
            view.suggest.suggest_env = crate::display::SuggestEnv::Local;
            if runtime_prompt {
                view.runtime_prompt("ssh user@example.test".into(), true, cx).unwrap();
            } else {
                // cmd.exe 没有 133;C：只有 Enter 这一个提交边界，也不能永久转圈。
                feed(view, b"C:\\work>ssh user@example.test");
                view.suggest.line_buf = "ssh user@example.test".into();
                view.commit_line(cx);
            }
            assert_eq!(view.suggest.last_committed, "ssh user@example.test");
            assert_eq!(view.runtime_task_state(), crate::runtime_api::RuntimeTaskState::Running);
            assert_eq!(view.sidebar_activity(), SidebarActivity::Idle);
            view.on_command_start(cx);
            assert_eq!(view.sidebar_activity(), SidebarActivity::Idle);

            view.finish_foreground_command(Some(0), cx);
            feed(view, b"\x1b[?2004h");
            view.runtime_paste("cargo test".into(), true, InputOrigin::Program, cx).unwrap();
            // 粘贴不刷新 `last_committed`；随后的 133;C 不能借旧行把新命令判成登录。
            assert_eq!(view.suggest.last_committed, "ssh user@example.test");
            assert_eq!(view.sidebar_activity(), SidebarActivity::Running);
            view.on_command_start(cx);
            assert_eq!(view.sidebar_activity(), SidebarActivity::Running);
        });
    }
}
