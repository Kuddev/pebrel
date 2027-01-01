//! GPUI adapter for the shared Agent lifecycle: route evidence, project effects.

use gpui::{Context, EventEmitter as _};
use pebrel_terminal::grid::Dimensions as _;
use pebrel_terminal::index::{Column, Line, Point};

use crate::ai_agents::{AgentKind, AgentStatus, AgentStatusSource};
use crate::ai_hook::{AiHookEvent, AiHookKind};

use super::{TerminalView, TerminalViewEvent, notifications};

#[test]
fn codex_lifecycle_group_is_not_a_resume_index_key_after_a_native_probe() {
    let mut hook = crate::ai_hook::parse_remote_envelope(
        b"nebula-hook/1 source=codex codex_hooks=full\n{\"hook_event_name\":\"SessionStart\",\"session_id\":\"runtime-group\"}",
        Some(42),
    ).unwrap();
    assert_eq!(resumable_hook_id(&hook, false), Some("runtime-group"));
    assert_eq!(resumable_hook_id(&hook, true), None);
    let id = "0199a213-c2a4-7cf5-8f6b-d746fbb6e86c";
    hook.session_file = Some("/sessions/conversation.jsonl".into());
    assert_eq!(resumable_hook_id(&hook, false), Some("runtime-group"));
    assert_eq!(resumable_hook_id(&hook, true), None);
    hook.session_file = Some(format!("/sessions/rollout-date-{id}.jsonl"));
    assert_eq!(resumable_hook_id(&hook, true), None);
    hook.session_id = Some(id.into());
    assert_eq!(resumable_hook_id(&hook, true), Some(id));
}

// A lifecycle-only Codex ID cannot replace an independently verified rollout
// or create a second, contradictory entry in the cross-project resume index.
fn resumable_hook_id(event: &AiHookEvent, from_probe: bool) -> Option<&str> {
    if from_probe && event.source == "codex" {
        // Legacy files with standalone IDs remain usable for cold restore,
        // but cannot override independent foreground rollout evidence.
        let id = crate::session::codex_rollout_id(event.session_file.as_deref()?)?;
        if event.session_id.as_deref() != Some(id) {
            return None;
        }
    }
    event.session_id.as_deref()
}

impl TerminalView {
    pub(super) fn observe_agent_title(
        &mut self,
        observed_at: std::time::Instant,
        cx: &mut Context<Self>,
    ) {
        if self.exited.is_none()
            && self.agent_activity.observe_native_title(
                self.running_program.as_deref(),
                &self.title,
                observed_at,
            )
        {
            self.confirmation.observe_waiting(self.agent_activity.status() == AgentStatus::Blocked);
            cx.emit(TerminalViewEvent::TitleChanged);
            cx.notify();
        }
    }

    /// Consume a process-verified checkpoint once, without turning it into a
    /// new hook. No answer, permission, notification, submission or delegation
    /// callback can be manufactured by reconnecting a controller.
    pub(super) fn restore_host_activity(
        &mut self,
        agent: &crate::ai_hook::lifecycle::AgentCheckpoint,
        cx: &mut Context<Self>,
    ) {
        if self.exited.is_some()
            || self.error.is_some()
            || self.pty_failed
            || self.ssh_destination.is_some()
            || !self.suggest.suggest_env.is_this_machine()
            || self.agent_activity.hook_seen()
            || self.pending_runtime_submit.is_some()
            || self.pending_shell_command.is_some()
            || self.recovery.preparing()
            || self.prompt_input_epoch != 0
        {
            return;
        }
        self.agent_activity = agent.lifecycle();
        self.command_child_observed = true;
        self.running_program = Some(agent.source.clone());
        self.last_command_failed = agent.failed;
        // A lifecycle-only ID is not a new resume target. Only restore an
        // already confirmed, matching identity from the saved workspace.
        if let Some(saved) = self.recovery.target.as_ref()
            && saved.source == agent.source
            && let Some(session_id) = saved.session_id.as_ref()
            && agent.session.as_ref() == Some(session_id)
        {
            self.ai_session = Some(crate::display::AiSessionIdentity {
                source: agent.source.clone(),
                session_id: session_id.clone(),
            });
        }
        self.confirmation.observe_waiting(self.agent_activity.status() == AgentStatus::Blocked);
        self.sync_program_progress(cx);
        self.observe_completion();
        cx.emit(TerminalViewEvent::TitleChanged);
        cx.notify();
    }

    pub fn handle_ai_hook(&mut self, event: &AiHookEvent, cx: &mut Context<Self>) -> bool {
        // The hook pump can win the race against the mailbox's first Wakeup.
        // Apply the baseline before evaluating a live edge in either ordering.
        self.accept_host_pid(cx);
        self.sync_remote_activity(cx);
        if self.ssh_destination.is_some() && event.remote_context != self.remote_activity.context {
            // Reject queued events from a previous pane/job/connection before
            // they can claim lifecycle ownership or advance the ordering gate.
            return false;
        }
        if let Some(client_pid) = event.client_pid
            && event.pane == Some(self.pane_id)
            && let Some(session) = &self.session
            && crate::process_tree::is_within_tree(client_pid, session.shell_pid) == Some(false)
        {
            log::warn!("ai_hook: pane={} rejected foreign client pid={client_pid}", self.pane_id);
            return false;
        }
        if !self.agent_activity.accepts_hook(event) {
            log::debug!("ai_hook: pane={} ignored hook outside the active lifecycle", self.pane_id);
            return true;
        }
        if !self.recovery.accepts_choice_event(event) {
            return false;
        }
        let resume_id = resumable_hook_id(event, self.ai_session_from_probe);
        let target = resume_id.map(|id| crate::session::AgentSession {
            launch_options: self
                .active_launch_options
                .as_ref()
                .and_then(|o| o.for_cli(&event.source)),
            codex_profile: if event.source == "codex" {
                self.active_codex_profile.clone()
            } else {
                None
            },
            permission_mode: (event.source == "claude")
                .then_some(event.permission_mode)
                .flatten()
                .map(|mode| mode.as_str().to_owned()),
            source: event.source.clone(),
            session_id: Some(id.to_owned()),
            session_file: event.session_file.clone(),
        });
        if target.as_ref().is_some_and(|target| !self.recovery.accepts(target)) {
            return false;
        }
        let verdict = crate::ai_hook::accept_for_pane(event, self.pane_id);
        if !verdict.accepted() {
            log::debug!(
                "ai_hook: pane={} source={} dropped {verdict:?}",
                self.pane_id,
                event.source
            );
            return false;
        }
        if event.source == "antigravity"
            && event.kind == AiHookKind::SessionStart
            && self.ai_session.as_ref().is_some_and(|previous| {
                previous.source == "antigravity"
                    && Some(previous.session_id.as_str()) != event.session_id.as_deref()
            })
        {
            self.title = "shell".into();
        }
        self.agent_activity.apply_hook(event);
        self.observe_agent_image_lifetime(event, cx);
        if matches!(
            event.kind,
            AiHookKind::SessionStart
                | AiHookKind::NeedsAttention
                | AiHookKind::PromptSubmit
                | AiHookKind::ToolComplete
                | AiHookKind::TurnDone
        ) {
            self.last_command_failed = event.kind == AiHookKind::TurnDone
                && event.active_background_tasks() == 0
                && matches!(
                    event.turn_outcome,
                    crate::ai_hook::AiTurnOutcome::Failed
                        | crate::ai_hook::AiTurnOutcome::Incomplete
                );
        }
        if let Some(session) = &self.session {
            session.term.lock().set_redraw_anchor_enabled(
                event.source == "pi" && event.kind != AiHookKind::SessionEnd,
            );
        }
        if event.kind != AiHookKind::SessionEnd
            && let Some(target) = target
        {
            let previous = self.recovery.target.clone();
            self.recovery.confirm(target);
            if previous != self.recovery.target {
                cx.emit(TerminalViewEvent::SessionIdentityChanged);
            }
        }

        // Only the owner may publish answers or replace the resumable identity.
        if self.ssh_destination.is_none()
            && self.exited.is_none()
            && self.answers.observe(event, self.pane_id)
            && let Some(reader) = &self.answer_reader
        {
            reader.update(cx, |reader, cx| reader.answer_arrived(cx));
        }
        if event.kind == AiHookKind::NeedsAttention
            && let Some(reader) = &self.answer_reader
        {
            reader.update(cx, |reader, cx| reader.needs_attention(cx));
        }
        if let Some(id) = resume_id
            && let Err(error) =
                crate::ai_sessions::record_hook_session(&event.source, id, &self.cwd, None)
        {
            log::warn!("agent session index: could not record {} {id}: {error}", event.source);
        }
        if event.kind == AiHookKind::SessionEnd {
            self.clear_foreground_agent_state(cx);
        } else {
            self.command_child_observed = true;
            self.running_program = Some(event.source.clone());
            if let Some(id) = resume_id {
                self.ai_session_from_probe = false;
                self.ai_session = Some(crate::display::AiSessionIdentity {
                    source: event.source.clone(),
                    session_id: id.to_owned(),
                });
            }
        }
        self.sync_program_progress(cx);
        self.observe_completion();
        let status = self.agent_activity.status();
        self.confirmation.observe_waiting(status == AgentStatus::Blocked);
        if event.kind == AiHookKind::NeedsAttention {
            let request = event
                .event_id
                .clone()
                .unwrap_or_else(|| format!("{}:{}", event.source, event.received_sequence));
            self.confirmation.set_provider_request(Some(&request));
            if let Some(mut attention) = event.attention.clone() {
                attention.pane_id = Some(self.pane_id);
                cx.emit(TerminalViewEvent::AiAttention(attention));
            } else {
                cx.emit(TerminalViewEvent::Notification(crate::notify::Notification::AiTurn {
                    program: event.source.clone(),
                    message: event.message.clone(),
                    attention: true,
                }));
            }
        } else if event.kind == AiHookKind::TurnDone
            && status != AgentStatus::Blocked
            && let Some(notification) =
                crate::notify::Notification::from_ai_hook(event, event.message.clone(), false)
        {
            cx.emit(TerminalViewEvent::Notification(notification));
        }
        // An unaddressed native hook can update the focused pane, but cannot
        // identify a delegated worker. The OSC parser supplies its receiving pane.
        if event.kind == AiHookKind::TurnDone
            && status != AgentStatus::Blocked
            && event.pane == Some(self.pane_id)
        {
            cx.emit(TerminalViewEvent::AiTurnDone(std::sync::Arc::new(event.clone())));
        }
        cx.emit(TerminalViewEvent::TitleChanged);
        cx.notify();
        true
    }

    /// Check shell boundaries first; only an integration lacking lifecycle
    /// authority may then consume a screen observation. Missing matches cannot
    /// establish completion.
    pub fn refresh_agent_screen_state(&mut self, cx: &mut Context<Self>) {
        if self.exited.is_some()
            || matches!(self.ssh_stage, Some(crate::ssh_session::SshStage::Failed(_)))
        {
            return;
        }
        let remote_activity = self.sync_remote_activity(cx);
        self.flush_pending_runtime_submit(cx);
        self.flush_pending_shell_command(cx);
        if self.observing_tmux() {
            if let Some(observation) = remote_activity
                && self.remote_activity.sample_at != Some(observation.observed_at)
            {
                self.remote_activity.sample_at = Some(observation.observed_at);
                self.observe_agent_screen(&observation.screen, cx);
            }
            return;
        }
        self.reconcile_shell_activity(cx);
        self.on_native_cmd_prompt(cx);
        self.probe_missing_ai_session(cx);
        let Some(session) = &self.session else { return };
        let screen_allowed =
            self.effective_program_status().is_none() && self.agent_activity.allows_screen();
        let need_screen = screen_allowed
            // Until a fresh command, the restored grid can refine a live
            // identity but cannot establish one from historical output.
            && (!self.attached_snapshot
                || self.running_program.as_deref().and_then(AgentKind::parse).is_some())
            && notifications::needs_agent_screen(
                self.running_program.as_deref(),
                self.screen_passthrough(),
            );
        let check_prompt = !self.native_prompt_seen
            && (self.command_running || self.running_program.is_some())
            && self.suggest.pending_command_prompt.is_some();
        if screen_allowed && !need_screen {
            // A known non-agent must not retain evidence from a previous
            // wrapper. Do not feed synthetic empty text to a later observer.
            self.remote_activity.passthrough = None;
            self.remote_activity.passthrough_missing = None;
            self.agent_activity.reset_screen_samples();
        }
        if !need_screen && !check_prompt {
            return;
        }
        let (prompt_restored, screen) = {
            let term = session.term.lock();
            let lines = term.screen_lines();
            if lines == 0 || term.columns() == 0 {
                return;
            }
            let prompt_restored = check_prompt
                && self.suggest.pending_command_prompt.as_deref().is_some_and(|expected| {
                    crate::display::nebula_shell_prompt_restored_from_raw_grid(
                        &term,
                        expected,
                        &self.suggest.suggest_env,
                    )
                });
            let screen = need_screen.then(|| {
                let start = Point::new(Line((lines - lines.min(24)) as i32), Column(0));
                let end =
                    Point::new(Line(lines as i32 - 1), Column(term.columns().saturating_sub(1)));
                term.bounds_to_string(start, end)
            });
            (prompt_restored, screen)
        };
        if prompt_restored
            && !self.native_prompt_seen
            && self.pending_runtime_submit.is_none()
            && self.pending_shell_command.is_none()
            && !self.recovery.preparing()
        {
            if self.suggest.suggest_env.is_this_machine() {
                self.probe_restored_prompt(cx);
            } else {
                self.finish_foreground_command(None, cx);
            }
            return;
        }
        if let Some(screen) = screen {
            self.observe_agent_screen(&screen, cx);
        }
    }

    fn observe_agent_screen(&mut self, screen: &str, cx: &mut Context<Self>) {
        let passthrough = self.screen_passthrough();
        let (screen, detected) = if passthrough {
            super::remote_activity::passthrough_identity(screen)
        } else {
            // The shell boundary owns the lifecycle again once the relay is gone.
            self.remote_activity.passthrough = None;
            self.remote_activity.passthrough_missing = None;
            let detected = notifications::screen_identity_allowed(self.running_program.as_deref())
                .then(|| crate::ai_agents::identify(screen))
                .flatten();
            (screen, detected)
        };
        if passthrough && self.release_passthrough_agent(detected, cx) {
            return;
        }
        let Some(program) =
            notifications::screen_program(self.running_program.as_deref(), detected, passthrough)
        else {
            self.agent_activity.reset_screen_samples();
            return;
        };
        if self.running_program.as_deref() != Some(program.as_str()) {
            if passthrough && self.running_program.as_deref().and_then(AgentKind::parse).is_none() {
                self.remote_activity.passthrough = Some(self.running_program.clone());
                self.remote_activity.passthrough_missing = None;
            }
            self.running_program = Some(program.clone());
            self.agent_activity.identify(AgentStatusSource::Screen);
            cx.emit(TerminalViewEvent::TitleChanged);
            cx.notify();
        }
        // Explicit lifecycle signals retain authority on local and remote panes.
        // Silence or a familiar screen form cannot rewrite a reported state.
        if self.effective_program_status().is_some() || !self.agent_activity.allows_screen() {
            return;
        }
        let previous = self.agent_activity.status();
        if !self.agent_activity.observe_screen(crate::ai_agents::detect(&program, screen)) {
            return;
        }
        let next = self.agent_activity.status();
        self.confirmation.observe_waiting(next == AgentStatus::Blocked);
        if let Some(attention) =
            notifications::screen_notification(previous, next, self.agent_activity.hook_seen())
        {
            cx.emit(TerminalViewEvent::Notification(crate::notify::Notification::AiTurn {
                program: program.clone(),
                message: None,
                attention,
            }));
        }
        log::debug!(
            "agent screen: pane={} {previous:?}->{next:?} rule={:?}",
            self.pane_id,
            self.agent_activity.rule()
        );
        cx.emit(TerminalViewEvent::TitleChanged);
        cx.notify();
    }
}
