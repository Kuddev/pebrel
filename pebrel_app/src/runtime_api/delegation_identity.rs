//! Identity checks shared by delegation submission and result delivery.
use super::{RuntimeAgent, RuntimeDelegationEndpoint};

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
