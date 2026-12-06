//! Identity checks shared by delegation submission and result delivery.
use super::{
    PendingDelegation, RuntimeAgent, RuntimeDelegationCallback, RuntimeDelegationEndpoint,
};

pub(super) fn retain_live<'a>(
    pending: &mut std::collections::HashMap<String, PendingDelegation>,
    callbacks: &mut std::collections::VecDeque<RuntimeDelegationCallback>,
    mut resolve: impl FnMut(u64) -> Option<&'a RuntimeAgent>,
) {
    pending.retain(|_, task| {
        [&task.receipt.origin, &task.receipt.target]
            .into_iter()
            .all(|endpoint| resolve(endpoint.pane_id).is_some_and(|agent| matches(endpoint, agent)))
    });
    // A completed result belongs to its caller even after the worker closes.
    callbacks.retain(|callback| {
        resolve(callback.origin.pane_id).is_some_and(|agent| matches(&callback.origin, agent))
    });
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
        retain_live(&mut pending, &mut callbacks, |pane| {
            if pane == 1 { Some(&origin) } else { Some(&target) }
        });
        assert_eq!(pending.len(), 1);
        retain_live(&mut pending, &mut callbacks, |pane| (pane == 1).then_some(&origin));
        assert!(pending.is_empty(), "closed worker must release its task slot");
        pending.insert("task".into(), task());
        let mut replacement = target.clone();
        replacement.session_id = Some("replacement".into());
        retain_live(&mut pending, &mut callbacks, |pane| {
            if pane == 1 { Some(&origin) } else { Some(&replacement) }
        });
        assert!(pending.is_empty(), "a new conversation must accept a new delegation");
        pending.insert("task".into(), task());
        retain_live(&mut pending, &mut callbacks, |pane| (pane == 2).then_some(&target));
        assert!(pending.is_empty(), "closed caller cannot receive the result");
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
