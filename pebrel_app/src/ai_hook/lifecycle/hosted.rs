//! Current native lifecycle at a Session Host handoff, never a log of hooks.
//! Only the controller receives these facts. No prompt text, answers, command
//! arguments, permission grants or provider request handles cross this boundary.
use serde::{Deserialize, Serialize};

use super::{AgentActivity, AgentStatus, AgentStatusSource, AttentionKind, HookCoverage, Owner};
use crate::ai_hook::{AiHookEvent, AiHookKind, AiTurnOutcome};

#[derive(Clone, Serialize, Deserialize)]
pub(crate) struct AgentCheckpoint {
    pane: u64,
    pid: u32,
    pub(crate) source: String,
    pub(crate) session: Option<String>,
    bridge: Option<String>,
    status: AgentStatus,
    coverage: HookCoverage,
    attention: AttentionKind,
    question: Option<AttentionKind>,
    native_codex: bool,
    turn: Option<String>,
    prompts: std::collections::VecDeque<String>,
    observed: bool,
    armed: bool,
    pub(crate) failed: bool,
}

fn supported(source: &str) -> bool {
    matches!(source, "codex" | "claude" | "pi" | "omp")
}

/// Lazily allocated only for a verified native Agent. The Host and the UI
/// use the same acceptance, ownership and turn rules in separate processes.
#[derive(Default)]
pub(crate) struct HostedAgent {
    pane: u64,
    lifecycle: AgentActivity,
    failed: bool,
}

impl HostedAgent {
    pub(crate) fn eligible(event: &AiHookEvent, shell: u32) -> bool {
        supported(&event.source)
            && event.remote_process.is_none()
            && event
                .agent_pid
                .is_some_and(|pid| crate::process_tree::is_within_tree(pid, shell) == Some(true))
    }

    /// `false` means a proven duplicate or out-of-order delivery. A local
    /// owner mismatch is not a global veto: let the live UI arbitrate it.
    pub(crate) fn observe(&mut self, event: &AiHookEvent) -> bool {
        let Some(pane) = event.pane else { return true };
        if !supported(&event.source) || event.agent_pid.is_none() {
            return true;
        }
        if !self.lifecycle.accepts_hook(event) {
            // The new UI may already have submitted its next prompt. An old
            // completion for the exact same owner and turn must never end it.
            return !(self.lifecycle.duplicate_completion(event)
                && self.lifecycle.primary_pid() == event.agent_pid
                && self.lifecycle.primary_session() == event.session_id.as_deref()
                && self
                    .lifecycle
                    .owner
                    .as_ref()
                    .is_some_and(|owner| owner.source == event.source));
        }
        if !crate::ai_hook::accept_for_pane(event, pane).accepted() {
            return false;
        }
        self.pane = pane;
        self.lifecycle.apply_hook(event);
        self.lifecycle.task_title = None;
        self.failed = event.kind == AiHookKind::TurnDone
            && event.active_background_tasks() == 0
            && matches!(event.turn_outcome, AiTurnOutcome::Failed | AiTurnOutcome::Incomplete);
        true
    }

    pub(crate) fn begin_command(&mut self) {
        if !self.lifecycle.hook_seen() {
            self.lifecycle.begin_command(false);
        }
    }

    pub(crate) fn end_command(&mut self, empty_prompt_zone: bool) {
        if empty_prompt_zone && self.lifecycle.owner.as_ref().is_some_and(|o| o.source == "omp") {
            return;
        }
        self.lifecycle.command_finished();
    }

    pub(crate) fn checkpoint(&self) -> Option<AgentCheckpoint> {
        let active = &self.lifecycle;
        let owner = active.owner.as_ref()?;
        Some(AgentCheckpoint {
            pane: self.pane,
            pid: owner.pid?,
            source: owner.source.clone(),
            session: owner.session.clone(),
            bridge: owner.bridge_instance.clone(),
            status: active.status,
            coverage: active.coverage,
            attention: active.attention_kind,
            question: active.pending_question,
            native_codex: active.native_codex,
            turn: active.turn_id.clone(),
            prompts: active.claude_prompts.clone(),
            observed: active.turn_observed,
            armed: active.screen_armed,
            failed: self.failed,
        })
    }
}

impl AgentCheckpoint {
    /// Called by the mirror reader, never the GPUI thread. A saved title or a
    /// hook from an exited process cannot make a shell eligible for Agent input.
    pub(crate) fn live_in(&self, pane: u64, shell: u32) -> bool {
        self.pane == pane
            && self.pid != 0
            && shell != 0
            && supported(&self.source)
            && self.prompts.len() <= super::MAX_CLAUDE_PROMPTS
            && self.coverage != HookCoverage::None
            && crate::process_tree::attached_activity_evidence(shell, Some(self.pid)).is_ok_and(
                |e| e.primary_present == Some(true) && e.agent.as_ref() == Some(&self.source),
            )
    }

    pub(crate) fn lifecycle(&self) -> AgentActivity {
        AgentActivity {
            owner: Some(Owner {
                source: self.source.clone(),
                session: self.session.clone(),
                pid: Some(self.pid),
                bridge_instance: self.bridge.clone(),
                remote_process: None,
                antigravity_lease: None,
            }),
            status: self.status,
            source: AgentStatusSource::Hook,
            coverage: self.coverage,
            attention_kind: self.attention,
            pending_question: self.question,
            native_codex: self.native_codex,
            turn_id: self.turn.clone(),
            claude_prompts: self.prompts.clone(),
            turn_observed: self.observed,
            screen_armed: self.armed,
            last_activity_at: Some(std::time::Instant::now()),
            ..AgentActivity::default()
        }
    }
}
