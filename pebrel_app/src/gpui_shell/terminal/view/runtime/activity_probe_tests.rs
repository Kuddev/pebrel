use super::*;
use crate::ai_agents::AgentStatus;
use crate::gpui_shell::terminal::view::startup_tests::open;
use gpui::TestAppContext;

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
    use crate::gpui_shell::terminal::view::startup_tests::feed;
    use pebrel_terminal::event::Event;
    use pebrel_terminal::event_loop::Msg;
    use std::time::{Duration, Instant};

    let (view, window, receiver) = open(cx);
    view.update(window, |view, cx| {
        view.session.as_mut().unwrap().shell_pid = 4242;
        view.suggest.suggest_env = crate::display::SuggestEnv::Local;
        let saved = crate::session::AgentSession {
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
        assert!(!view.activity_probe_pending);
        let empty = crate::process_tree::ActivityEvidence {
            agent: None,
            primary_present: None,
            child_present: false,
            busy: false,
        };
        view.apply_activity_evidence(started, 4242, None, Ok(empty), cx);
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
        let empty = crate::process_tree::ActivityEvidence {
            agent: None,
            primary_present: None,
            child_present: false,
            busy: false,
        };
        view.apply_activity_evidence(started, 4242, None, Ok(empty), cx);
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
        let exited = crate::process_tree::ActivityEvidence {
            agent: None,
            primary_present: None,
            child_present: false,
            busy: false,
        };
        view.apply_activity_evidence(started, 4242, None, Ok(exited), cx);
        assert!(view.running_program.is_none());
        assert!(view.can_retry_recovery());
        assert_eq!(view.session_agent(), Some(saved.clone()));

        // 5. Negative control: an unintegrated shell that never spawns a child
        // still finishes once the 30s cold-recovery grace elapses.
        view.restore_agent(saved.clone(), cx);
        feed(view, b"\x1b]133;A\x07user@host:~$ ");
        view.flush_pending_shell_command(cx);
        feed(view, b"agy --conversation cold-99");
        view.flush_pending_runtime_submit(cx);
        let started = view.command_started;
        view.runtime_submit_sent_at =
            Some(Instant::now() - COLD_RECOVERY_AGENT_EXIT_GRACE - Duration::from_secs(1));
        let never_spawned = crate::process_tree::ActivityEvidence {
            agent: None,
            primary_present: None,
            child_present: false,
            busy: false,
        };
        view.apply_activity_evidence(started, 4242, None, Ok(never_spawned), cx);
        assert!(view.running_program.is_none());
        assert!(view.can_retry_recovery());

        // 6. Fast explicit shell completion (`CommandDone`) after Enter still
        // finishes immediately inside the 30s grace window.
        view.restore_agent(saved, cx);
        feed(view, b"\x1b]133;A\x07user@host:~$ ");
        view.flush_pending_shell_command(cx);
        feed(view, b"agy --conversation cold-99");
        view.flush_pending_runtime_submit(cx);
        view.process_event(Event::CommandDone { exit_code: Some(1), empty_prompt_zone: false }, cx);
        assert!(view.running_program.is_none());
        assert!(view.can_retry_recovery());
    });
}
