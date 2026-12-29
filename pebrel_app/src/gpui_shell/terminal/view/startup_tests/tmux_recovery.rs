use super::super::runtime::codex_checkpoint::LocalTmuxState;
use super::*;
use crate::ssh_session::{LocalProbeOutcome, ResumeTarget};

#[gpui::test]
fn timed_out_probe_preserves_previously_verified_local_tmux_attachment(cx: &mut TestAppContext) {
    let (view, window, _) = open(cx);
    view.update(window, |view, _| {
        let verified = ResumeTarget::sample();
        view.local_tmux_target = Some(LocalTmuxState::Confirmed(verified.clone()));
        assert!(view.has_active_tmux());

        // Timeout, spawn failure, or ambiguity must not erase a verified attachment.
        view.apply_local_tmux_probe_outcome(LocalProbeOutcome::Inconclusive);
        assert_eq!(view.local_tmux_target, Some(LocalTmuxState::Confirmed(verified)));
        assert!(view.has_active_tmux());

        // Only a confirmed detachment clears a confirmed attachment.
        view.apply_local_tmux_probe_outcome(LocalProbeOutcome::Detached);
        assert_eq!(view.local_tmux_target, None);
        assert!(!view.has_active_tmux());
    });
}

#[gpui::test]
fn pending_attach_is_not_cleared_by_detached_until_confirmed(cx: &mut TestAppContext) {
    let (view, window, _) = open(cx);
    view.update(window, |view, _| {
        let queued = ResumeTarget::sample();
        view.local_tmux_target = Some(LocalTmuxState::Pending(queued.clone()));
        assert!(view.has_active_tmux());

        // A queued attach may not have started its tmux client yet, so Detached
        // and Inconclusive probes must preserve it.
        view.apply_local_tmux_probe_outcome(LocalProbeOutcome::Detached);
        assert_eq!(view.local_tmux_target, Some(LocalTmuxState::Pending(queued.clone())));
        view.apply_local_tmux_probe_outcome(LocalProbeOutcome::Inconclusive);
        assert_eq!(view.local_tmux_target, Some(LocalTmuxState::Pending(queued.clone())));

        // Once a live probe confirms it, Detached can clear it.
        view.apply_local_tmux_probe_outcome(LocalProbeOutcome::Attached(queued.clone()));
        assert_eq!(view.local_tmux_target, Some(LocalTmuxState::Confirmed(queued)));
        view.apply_local_tmux_probe_outcome(LocalProbeOutcome::Detached);
        assert_eq!(view.local_tmux_target, None);
    });
}

#[gpui::test]
fn live_conversation_remains_readable_while_tmux_is_active(cx: &mut TestAppContext) {
    let (view, window, _) = open(cx);
    view.update(window, |view, _| {
        let transcript = if !crate::platform::CAPABILITIES.local_posix_probe {
            r"C:\sessions\claude-live.jsonl".to_owned()
        } else {
            "/home/user/.claude/projects/claude-live.jsonl".to_owned()
        };
        let saved = crate::session::AgentSession {
            launch_options: None,
            codex_profile: None,
            permission_mode: None,
            source: "claude".into(),
            session_id: Some("claude-live".into()),
            session_file: Some(transcript.clone()),
        };
        view.recovery.target = Some(saved.clone());
        view.ai_session = Some(crate::display::AiSessionIdentity {
            source: "claude".into(),
            session_id: "claude-live".into(),
        });
        view.exec_context = Some(crate::runtime_exec::PaneExecContext::from_pty_options(
            &pebrel_terminal::tty::Options::default(),
        ));
        view.local_tmux_target = Some(LocalTmuxState::Confirmed(ResumeTarget::sample()));

        // Persistence uses has_active_tmux() to skip saving the inner agent,
        // while live conversation reading still sees session_agent() and the transcript path.
        assert!(view.has_active_tmux());
        assert_eq!(view.session_agent(), Some(saved));
        assert_eq!(view.session_agent().and_then(|agent| agent.session_file), Some(transcript));
    });
}
