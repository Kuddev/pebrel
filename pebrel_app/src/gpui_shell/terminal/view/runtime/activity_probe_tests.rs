use super::*;
use crate::ai_agents::AgentStatus;
use crate::gpui_shell::terminal::view::startup_tests::{feed, open};
use gpui::TestAppContext;
use pebrel_terminal::event::Event;

fn attached_shell(view: &mut TerminalView) {
    view.suggest.suggest_env = crate::display::SuggestEnv::Local;
    view.attached_snapshot = true;
    view.session.as_mut().unwrap().shell_pid = 4242;
}

fn snapshot(agent: Option<&str>) -> ActivityEvidence {
    ActivityEvidence {
        agent: agent.map(str::to_owned),
        primary_present: None,
        child_present: agent.is_some(),
        busy: agent.is_some(),
    }
}

#[gpui::test]
fn a_hosted_wait_or_result_is_applied_once_without_replaying_a_provider_event(
    cx: &mut TestAppContext,
) {
    use crate::ai_hook::lifecycle::HostedAgent;
    use std::sync::atomic::Ordering;
    for (index, (event_name, expected)) in
        [("PermissionRequest", RuntimeTaskState::Attention), ("Stop", RuntimeTaskState::Finished)]
            .into_iter()
            .enumerate()
    {
        let (view, window, receiver) = open(cx);
        let _subscription = window.update(|_, cx| {
            cx.subscribe(&view, |_, event, _| {
                assert!(!matches!(
                    event,
                    TerminalViewEvent::Notification(_)
                        | TerminalViewEvent::AiAttention(_)
                        | TerminalViewEvent::AiTurnDone(_)
                        | TerminalViewEvent::UserInput(_)
                        | TerminalViewEvent::SessionIdentityChanged
                ));
            })
        });
        view.update(window, |view, cx| {
            attached_shell(view);
            let wire = format!("pebrel-hook/1 source=claude\n{{\"hook_event_name\":\"{event_name}\",\"session_id\":\"hosted-{index}\"}}");
            let mut event = crate::ai_hook::parse_remote_envelope(wire.as_bytes(), Some(view.pane_id)).unwrap();
            event.agent_pid = Some(9923);
            let mut host = HostedAgent::default();
            assert!(host.observe(&event));
            let pending = view.session.as_mut().unwrap().test_pending_host_pid();
            assert!(pending.agent.set(Box::new(host.checkpoint().unwrap())).is_ok());
            pending.pid.store(4242, Ordering::Release);
            view.process_event(Event::Wakeup, cx);
            assert_eq!(view.runtime_task_state(), expected);
            assert!(view.agent_activity.hook_seen());
            assert_eq!(view.running_program.as_deref(), Some("claude"));
            assert_eq!(view.agent_activity.primary_pid(), Some(9923));
            assert!(view.ai_session.is_none(), "no new durable identity from checkpoint");
            assert!(view.activity_probe.is_none());
            view.mark_command_running();
            assert!(view.attached_snapshot, "a new prompt still belongs to this agent");
            view.agent_activity.submitted();
            view.process_event(Event::Wakeup, cx);
            assert_eq!(view.runtime_task_state(), RuntimeTaskState::Running);
            assert!(receiver.try_recv().is_err());
        });
        window.run_until_parked();
    }
}

#[gpui::test]
fn only_an_attached_host_starts_discovery_on_pid_publication(cx: &mut TestAppContext) {
    use std::sync::atomic::Ordering;

    for attached in [false, true] {
        let (view, window, receiver) = open(cx);
        view.update(window, |view, cx| {
            view.suggest.suggest_env = crate::display::SuggestEnv::Local;
            view.attached_snapshot = attached;
            let pid = view.session.as_mut().unwrap().test_pending_host_pid();
            view.process_event(Event::Wakeup, cx);
            view.refresh_agent_screen_state(cx);
            assert!(view.activity_probe.is_none());
            assert!(view.last_process_probe.is_none());

            // Exercise the real cached snapshot with a deliberately missing PID.
            pid.pid.store(u32::MAX, Ordering::Release);
            view.process_event(Event::Wakeup, cx);
            assert_eq!(view.activity_probe.is_some(), attached);
            assert_eq!(view.last_process_probe.is_some(), attached);
        });
        window.run_until_parked();
        window.executor().advance_clock(std::time::Duration::from_millis(301));
        window.run_until_parked();
        view.update(window, |view, cx| {
            assert!(view.activity_probe.is_none());
            view.process_event(Event::Wakeup, cx);
            view.refresh_agent_screen_state(cx);
            assert!(view.activity_probe.is_none());
            assert!(view.runtime_chat_agent().is_none());
            assert!(!view.command_running);
            assert!(view.command_started.is_none());
            assert!(receiver.try_recv().is_err());
        });
    }
}

#[gpui::test]
fn failed_attachment_snapshot_retries_once_without_waking_the_shell(cx: &mut TestAppContext) {
    let (view, window, input) = open(cx);
    let attempts = Arc::new(std::sync::atomic::AtomicUsize::new(0));
    let count = attempts.clone();
    view.update(window, |view, cx| {
        attached_shell(view);
        view.probe_shell_activity(
            move |_, _| {
                if count.fetch_add(1, std::sync::atomic::Ordering::Relaxed) == 0 {
                    Err("snapshot temporarily unavailable".into())
                } else {
                    Ok(snapshot(Some("pi")))
                }
            },
            cx,
        );
    });
    window.run_until_parked();
    window.executor().advance_clock(std::time::Duration::from_millis(310));
    window.run_until_parked();
    assert_eq!(attempts.load(std::sync::atomic::Ordering::Relaxed), 2);
    view.update(window, |view, _| {
        assert_eq!(view.runtime_chat_agent().unwrap().kind, "pi");
        assert!(input.try_recv().is_err());
    });
}

#[gpui::test]
fn quiet_attached_agents_are_identified_and_rechecked_without_submitting(cx: &mut TestAppContext) {
    for agent in ["claude", "pi"] {
        let (view, window, receiver) = open(cx);
        let _subscription = window.update(|_, cx| {
            cx.subscribe(&view, |_, event, _| {
                assert!(!matches!(
                    event,
                    TerminalViewEvent::Notification(_)
                        | TerminalViewEvent::AiAttention(_)
                        | TerminalViewEvent::AiTurnDone(_)
                        | TerminalViewEvent::UserInput(_)
                ));
            })
        });
        view.update(window, |view, cx| {
            attached_shell(view);
            view.probe_shell_activity(
                move |pid, primary| {
                    assert_eq!((pid, primary), (4242, None));
                    Ok(snapshot(Some(agent)))
                },
                cx,
            );
            assert!(view.activity_probe.is_some());
            assert!(view.runtime_chat_agent().is_none());
            view.refresh_agent_screen_state(cx);
        });
        window.run_until_parked();
        view.update(window, |view, cx| {
            assert_eq!(view.runtime_chat_agent().unwrap().kind, agent);
            assert_eq!(view.agent_activity.source(), crate::ai_agents::AgentStatusSource::Process);
            assert_eq!(view.agent_activity.status(), AgentStatus::Unknown);
            assert!(view.command_child_observed);
            assert!(!view.command_running);
            assert!(view.command_started.is_none());
            assert!(view.ai_session.is_none());
            assert!(receiver.try_recv().is_err());
            view.last_process_probe =
                Some(std::time::Instant::now() - std::time::Duration::from_secs(3));
            view.probe_shell_activity(|_, _| Ok(snapshot(None)), cx);
            assert!(view.activity_probe.is_some());
        });
        window.run_until_parked();
        view.update(window, |view, cx| {
            view.refresh_agent_screen_state(cx);
            assert!(view.runtime_chat_agent().is_none());
            assert!(receiver.try_recv().is_err());
        });
    }
}

#[gpui::test]
fn attached_shell_history_cannot_supply_a_chat_target(cx: &mut TestAppContext) {
    let (view, window, receiver) = open(cx);
    view.update(window, |view, cx| {
        attached_shell(view);
        view.attach_agent(crate::session::AgentSession {
            source: "codex".into(),
            session_id: Some("saved-thread".into()),
            session_file: None,
            codex_profile: None,
            permission_mode: None,
            launch_options: None,
        });
        view.process_event(Event::Title("PEBREL|/repo|main|codex".into()), cx);
        assert!(view.running_program.is_none(), "restored titles are not foreground evidence");
        feed(view, b"OpenAI Codex\r\n\x1b]133;A\x07user@host:~$ ");
        assert!(crate::ai_agents::identify(&view.runtime_screen_snapshot().unwrap()).is_some());
        view.probe_shell_activity(|_, _| Ok(snapshot(None)), cx);
        view.refresh_agent_screen_state(cx);
        assert!(view.runtime_chat_agent().is_none());
    });
    window.run_until_parked();
    view.update(window, |view, cx| {
        view.refresh_agent_screen_state(cx);
        assert!(view.runtime_chat_agent().is_none());
        assert!(view.running_program.is_none());
        assert_eq!(view.session_agent().unwrap().session_id.as_deref(), Some("saved-thread"));
        assert!(receiver.try_recv().is_err());
    });
}

#[gpui::test]
fn attachment_results_cannot_cross_a_command_session_or_exit(cx: &mut TestAppContext) {
    for change in ["command done", "new command", "epoch", "pid", "pid reuse", "exit", "input"] {
        let (view, window, _) = open(cx);
        view.update(window, |view, cx| {
            attached_shell(view);
            view.probe_shell_activity(|_, _| Ok(snapshot(Some("claude"))), cx);
            assert!(view.activity_probe.is_some());
            match change {
                "command done" => view.finish_foreground_command(None, cx),
                "new command" => view.process_event(Event::CommandStart, cx),
                "epoch" => view.invalidate_ai_session_probe(),
                "pid" => view.session.as_mut().unwrap().shell_pid = 4243,
                "pid reuse" => {
                    view.session = Some(crate::gpui_shell::terminal::session::test_session().0);
                    view.session.as_mut().unwrap().shell_pid = 4242;
                },
                "exit" => view.process_event(Event::Exit, cx),
                "input" => view.write_input(vec![3], cx),
                _ => unreachable!(),
            }
        });
        window.run_until_parked();
        view.update(window, |view, _| {
            assert!(view.activity_probe.is_none());
            assert!(view.runtime_chat_agent().is_none(), "{change}");
            assert!(!view.command_child_observed, "{change}");
        });
    }
}

#[gpui::test]
fn an_inflight_attachment_cannot_finish_a_hydrated_agent_without_a_pid(cx: &mut TestAppContext) {
    for recheck in [false, true] {
        let (view, window, _) = open(cx);
        view.update(window, |view, cx| {
            attached_shell(view);
            if recheck {
                view.last_process_probe =
                    Some(std::time::Instant::now() - std::time::Duration::from_secs(3));
                view.running_program = Some("claude".into());
                view.command_child_observed = true;
            }
            view.probe_shell_activity(|_, _| Ok(snapshot(None)), cx);
            assert!(view.activity_probe.is_some());
            let event = crate::ai_hook::parse_remote_envelope(
                b"nebula-hook/1 source=claude pane=42\n{\"hook_event_name\":\"UserPromptSubmit\",\"session_id\":\"attached-owner\"}",
                Some(42),
            ).unwrap();
            view.agent_activity.apply_hook(&event);
            view.running_program = Some("claude".into());
            view.command_child_observed = true;
        });
        window.run_until_parked();
        view.update(window, |view, _| {
            assert_eq!(view.runtime_chat_agent().unwrap().kind, "claude");
            assert_eq!(view.agent_activity.status(), AgentStatus::Working);
        });
    }
}

#[gpui::test]
fn a_hook_owner_arriving_during_a_probe_invalidates_old_process_evidence(cx: &mut TestAppContext) {
    let (view, window, _) = open(cx);
    view.update(window, |view, cx| {
        let started = Some(std::time::Instant::now());
        view.command_started = started;
        view.session.as_mut().unwrap().shell_pid = 4242;
        // The probe started without a known agent; a real hook then identifies it.
        let mut event = crate::ai_hook::parse_remote_envelope(
            b"nebula-hook/1 source=claude pane=42\n{\"hook_event_name\":\"UserPromptSubmit\",\"session_id\":\"probe-owner\"}", Some(42)
        ).unwrap();
        event.agent_pid = Some(100);
        view.agent_activity.apply_hook(&event);
        view.running_program = Some("claude".into());
        assert_eq!(view.agent_activity.primary_pid(), Some(100));
        view.apply_activity_evidence(started, 4242, None, Ok(crate::process_tree::ActivityEvidence {
            agent: None, primary_present: None, child_present: false, busy: false,
        }), cx);
        assert_eq!(view.running_program.as_deref(), Some("claude"));
        assert_eq!(view.agent_activity.status(), AgentStatus::Working);
        // Evidence for the current owner still establishes a real process exit.
        view.apply_activity_evidence(started, 4242, Some(100), Ok(crate::process_tree::ActivityEvidence {
            agent: None, primary_present: Some(false), child_present: false, busy: false,
        }), cx);
        assert!(view.running_program.is_none());
    });
}

#[gpui::test]
fn pending_runtime_submit_and_cold_recovery_survive_early_process_absence(cx: &mut TestAppContext) {
    use pebrel_terminal::event_loop::Msg;
    use std::time::{Duration, Instant};

    let (view, window, receiver) = open(cx);
    view.update(window, |view, cx| {
        let empty = || crate::process_tree::ActivityEvidence {
            agent: None,
            primary_present: None,
            child_present: false,
            busy: false,
        };
        let submit_saved = |view: &mut TerminalView,
                            saved: crate::session::AgentSession,
                            cx: &mut Context<TerminalView>| {
            view.restore_agent(saved, cx);
            feed(view, b"\x1b]133;A\x07user@host:~$ ");
            view.flush_pending_shell_command(cx);
            feed(view, b"agy --conversation cold-99");
            view.flush_pending_runtime_submit(cx);
        };
        view.session.as_mut().unwrap().shell_pid = 4242;
        view.suggest.suggest_env = crate::display::SuggestEnv::Local;
        let saved = crate::session::AgentSession {
            launch_options: None,
            codex_profile: None,
            permission_mode: None,
            source: "antigravity".into(),
            session_id: Some("cold-99".into()),
            session_file: None,
        };
        view.restore_agent(saved.clone(), cx);
        feed(view, b"\x1b]133;A\x07user@host:~$ ");
        view.flush_pending_shell_command(cx);
        assert!(receiver.try_recv().is_ok(), "command text was written without Enter");
        assert!(view.pending_runtime_submit.is_some());
        assert_eq!(view.running_program.as_deref(), Some("antigravity"));

        // 1. Even after 4s while echo is still pending, process absence must
        // neither schedule reconciliation nor wipe the deferred Enter barrier.
        let started = Some(Instant::now() - Duration::from_secs(4));
        view.command_started = started;
        view.reconcile_shell_activity(cx);
        assert!(view.activity_probe.is_none());
        view.apply_activity_evidence(started, 4242, None, Ok(empty()), cx);
        assert!(view.pending_runtime_submit.is_some(), "deferred Enter must stay armed");
        assert_eq!(view.running_program.as_deref(), Some("antigravity"));
        assert_eq!(view.session_agent(), Some(saved.clone()));
        assert!(!view.can_retry_recovery(), "pending submit must not mark recovery failed");

        // 2. Echo arrives -> Enter is transmitted and `runtime_submit_sent_at`
        // starts the cold-recovery grace window from the real submit instant.
        feed(view, b"agy --conversation cold-99");
        view.flush_pending_runtime_submit(cx);
        assert!(view.pending_runtime_submit.is_none());
        assert!(
            matches!(receiver.try_recv().unwrap(), Msg::Input(bytes) if bytes.as_ref() == b"\r")
        );
        assert!(view.runtime_submit_sent_at.is_some());

        // 3. Under 20-tab cold boot, shells can take 10-17s before spawning the CLI.
        // An empty probe at 15s (< 30s cold-recovery grace) must not prematurely
        // declare the recovery exited.
        view.runtime_submit_sent_at = Some(Instant::now() - Duration::from_secs(15));
        view.apply_activity_evidence(started, 4242, None, Ok(empty()), cx);
        assert_eq!(view.running_program.as_deref(), Some("antigravity"));
        assert_eq!(view.session_agent(), Some(saved.clone()));
        assert!(view.recovery_pending());

        // 4. Once a probe observes the spawned CLI process, a later absence
        // establishes exit immediately without waiting for the 30s grace.
        let running = crate::process_tree::ActivityEvidence {
            agent: Some("antigravity".into()),
            primary_present: None,
            child_present: true,
            busy: true,
        };
        view.apply_activity_evidence(started, 4242, None, Ok(running), cx);
        assert!(view.command_child_observed);
        view.apply_activity_evidence(started, 4242, None, Ok(empty()), cx);
        assert!(view.running_program.is_none());
        assert!(view.can_retry_recovery());
        assert_eq!(view.session_agent(), Some(saved.clone()));

        // 5. Negative control: an unintegrated shell that never spawns a child
        // still finishes once the 30s cold-recovery grace elapses.
        submit_saved(view, saved.clone(), cx);
        let started = view.command_started;
        view.runtime_submit_sent_at =
            Some(Instant::now() - COLD_RECOVERY_AGENT_EXIT_GRACE - Duration::from_secs(1));
        view.apply_activity_evidence(started, 4242, None, Ok(empty()), cx);
        assert!(view.running_program.is_none());
        assert!(view.can_retry_recovery());

        // 6. Fast explicit shell completion (`CommandDone`) after Enter still
        // finishes immediately inside the 30s grace window.
        submit_saved(view, saved, cx);
        view.process_event(Event::CommandDone { exit_code: Some(1), empty_prompt_zone: false }, cx);
        assert!(view.running_program.is_none());
        assert!(view.can_retry_recovery());
    });
}
