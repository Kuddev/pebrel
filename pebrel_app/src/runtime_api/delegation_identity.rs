//! Identity checks shared by delegation submission and result delivery.
use std::collections::{HashMap, VecDeque};

use super::{
    HubState, MAX_PENDING_DELEGATIONS, PendingDelegation, RuntimeAgent, RuntimeDelegationCallback,
    RuntimeDelegationEndpoint, RuntimeSnapshot,
};

pub(super) fn enqueue(
    callbacks: &mut VecDeque<RuntimeDelegationCallback>,
    task: PendingDelegation,
    prompt: String,
) {
    if callbacks.len() >= MAX_PENDING_DELEGATIONS
        && let Some(dropped) = callbacks.pop_front()
    {
        log::warn!(
            "delegation callback dropped task_id={} reason=callback_capacity",
            dropped.task_id
        );
    }
    callbacks.push_back(RuntimeDelegationCallback {
        task_id: task.receipt.task_id,
        origin: task.receipt.origin,
        prompt,
    });
}

pub(super) fn reconcile(state: &mut HubState, snapshot: &RuntimeSnapshot) {
    let HubState { managed_agents, pending_delegations, pending_delegation_callbacks, .. } = state;
    // A PTY exit can republish the last live snapshot. The registry and pane
    // lifecycle must take precedence over its now stale agent projection.
    let resolve = |id| {
        let (window, pane) = snapshot.pane_target(None, id).ok()?;
        let agent = pane.agent.as_ref()?;
        if snapshot
            .pane_lifecycles
            .iter()
            .any(|exit| exit.window_id == window && exit.pane_id == id)
            || agent.agent_id.as_ref().is_some_and(|id| {
                !managed_agents.get(id).is_some_and(|registered| {
                    registered.active && Some(registered.generation) == agent.generation
                })
            })
        {
            return None;
        }
        Some(agent)
    };
    retain_live(pending_delegations, pending_delegation_callbacks, resolve, |endpoint| {
        let registered = managed_agents.get(endpoint.agent_id.as_ref()?)?;
        if registered.active && Some(registered.generation) == endpoint.generation {
            return None;
        }
        Some(match registered.closed_reason.as_deref() {
            Some("pane_closed") => "pane_closed",
            Some("pane_exited") => "pane_exited",
            Some("agent_exited") => "agent_exited",
            Some("agent_replaced") => "agent_replaced",
            _ => "agent_closed",
        })
    });
}

fn retain_live<'a>(
    pending: &mut HashMap<String, PendingDelegation>,
    callbacks: &mut VecDeque<RuntimeDelegationCallback>,
    mut resolve: impl FnMut(u64) -> Option<&'a RuntimeAgent>,
    closed_reason: impl Fn(&RuntimeDelegationEndpoint) -> Option<&'static str>,
) {
    // A completed result belongs to its caller even after the worker closes.
    let mut live = |endpoint: &RuntimeDelegationEndpoint| {
        resolve(endpoint.pane_id).is_some_and(|agent| matches(endpoint, agent))
    };
    callbacks.retain(|callback| live(&callback.origin));
    pending.retain(|_, task| live(&task.receipt.origin));
    for (_, task) in pending.extract_if(|_, task| !live(&task.receipt.target)) {
        if task.first_hook_sequence.is_none() {
            continue;
        }
        let Some(reason) = closed_reason(&task.receipt.target) else { continue };
        let prompt = format!(
            "[nebula {}] {} failed. reason={reason} output_missing=true worker_output=null",
            task.receipt.task_id, task.target_name
        );
        enqueue(callbacks, task, prompt);
    }
}

pub(super) fn matches(endpoint: &RuntimeDelegationEndpoint, agent: &RuntimeAgent) -> bool {
    if let (Some(expected_id), Some(expected_generation)) =
        (endpoint.agent_id.as_deref(), endpoint.generation)
    {
        return agent.agent_id.as_deref() == Some(expected_id)
            && agent.generation == Some(expected_generation)
            && agent.kind == endpoint.kind
            && endpoint
                .session_id
                .as_ref()
                .is_none_or(|session| agent.session_id.as_ref() == Some(session));
    }
    endpoint.kind == agent.kind
        && endpoint.session_id.is_some()
        && endpoint.session_id == agent.session_id
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn closed_or_replaced_delegation_endpoints_release_the_worker() {
        use super::super::RuntimeDelegationReceipt;
        let origin: RuntimeAgent = serde_json::from_value(serde_json::json!({
            "kind":"claude", "display_name":"Claude", "session_id":"origin",
            "state_source":"hook", "hook_seen":true
        }))
        .unwrap();
        let target: RuntimeAgent = serde_json::from_value(serde_json::json!({
            "agent_id":"worker", "generation":1, "kind":"codex", "display_name":"Codex",
            "session_id":"target", "state_source":"hook", "hook_seen":true
        }))
        .unwrap();
        let endpoint = |pane_id, agent: &RuntimeAgent| RuntimeDelegationEndpoint {
            window_id: 1,
            pane_id,
            agent_id: agent.agent_id.clone(),
            generation: agent.generation,
            kind: agent.kind.clone(),
            session_id: agent.session_id.clone(),
        };
        let task = || PendingDelegation {
            receipt: RuntimeDelegationReceipt {
                task_id: "task".into(),
                origin: endpoint(1, &origin),
                target: endpoint(2, &target),
                status: "submitted".into(),
            },
            target_name: "worker".into(),
            first_hook_sequence: Some(1),
        };
        let mut pending = std::collections::HashMap::from([("task".into(), task())]);
        let mut callbacks = std::collections::VecDeque::new();
        let no_close = |_: &RuntimeDelegationEndpoint| None;
        retain_live(
            &mut pending,
            &mut callbacks,
            |pane| {
                if pane == 1 { Some(&origin) } else { Some(&target) }
            },
            no_close,
        );
        assert_eq!(pending.len(), 1);
        retain_live(&mut pending, &mut callbacks, |pane| (pane == 1).then_some(&origin), no_close);
        assert!(pending.is_empty(), "closed worker must release its task slot");
        pending.insert("task".into(), task());
        let mut replacement = target.clone();
        replacement.session_id = Some("replacement".into());
        retain_live(
            &mut pending,
            &mut callbacks,
            |pane| {
                if pane == 1 { Some(&origin) } else { Some(&replacement) }
            },
            no_close,
        );
        assert!(pending.is_empty(), "a new conversation must accept a new delegation");
        pending.insert("task".into(), task());
        retain_live(&mut pending, &mut callbacks, |pane| (pane == 2).then_some(&target), no_close);
        assert!(pending.is_empty(), "closed caller cannot receive the result");
        assert!(callbacks.is_empty(), "a missing projection alone is not a confirmed worker exit");
    }

    #[test]
    fn a_managed_agent_cannot_receive_callbacks_for_its_replaced_conversation() {
        let mut agent: RuntimeAgent = serde_json::from_value(serde_json::json!({
            "agent_id":"caller", "generation":7, "kind":"claude", "display_name":"Claude",
            "session_id":"new-conversation", "state_source":"hook", "hook_seen":true
        }))
        .unwrap();
        let mut expected = RuntimeDelegationEndpoint {
            window_id: 1,
            pane_id: 2,
            agent_id: Some("caller".into()),
            generation: Some(7),
            kind: "claude".into(),
            session_id: Some("original-conversation".into()),
        };
        assert!(!matches(&expected, &agent));
        agent.session_id = expected.session_id.clone();
        assert!(matches(&expected, &agent));
        agent.generation = Some(8);
        assert!(!matches(&expected, &agent));
        agent.generation = Some(7);
        expected.session_id = None;
        assert!(matches(&expected, &agent), "a newly registered identity can gain its provider ID");
        agent.kind = "codex".into();
        assert!(!matches(&expected, &agent));
    }
}
