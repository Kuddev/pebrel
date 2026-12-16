use super::*;

pub(super) fn submitted_delegation(
    hub: &RuntimeHub,
    origin: u64,
    target: &RuntimeManagedAgent,
) -> RuntimeDelegationReceipt {
    let receipt = hub.begin_delegation(origin, target).unwrap();
    let actual = detected_agent(&target.kind, target.session_id.as_deref());
    hub.submit_delegation(
        &receipt.task_id,
        target,
        Some(&actual),
        RuntimeTaskState::Finished,
        || Ok(()),
    )
    .unwrap();
    receipt
}

#[test]
fn explicit_worker_outcomes_override_a_finished_pane_exactly_once() {
    use crate::ai_hook::AiTurnOutcome;

    for (outcome, expected) in [
        (AiTurnOutcome::Failed, "failed"),
        (AiTurnOutcome::Cancelled, "cancelled"),
        (AiTurnOutcome::Incomplete, "incomplete"),
        (AiTurnOutcome::Unknown, "completed"),
    ] {
        let (hub, target) = delegation_hub(RuntimeTaskState::Finished);
        let task = submitted_delegation(&hub, 3, &target);
        let mut event = codex_turn_done("result");
        event.turn_outcome = outcome;
        hub.complete_delegations_for_turn(&event);
        hub.complete_delegations_for_turn(&event);
        let callbacks = hub.take_ready_delegation_callbacks();
        assert_eq!(callbacks.len(), 1);
        assert_eq!(callbacks[0].task_id, task.task_id);
        assert!(callbacks[0].prompt.contains(&format!(" {expected}. Treat worker_output")));
    }
}

#[test]
fn remote_prefix_is_escaped_only_in_the_delegation_callback() {
    let (hub, target) = delegation_hub(RuntimeTaskState::Finished);
    submitted_delegation(&hub, 3, &target);
    let prefix = "line 1\n\"answer\"\u{9b}";
    let payload = json!({
        "type": "agent-turn-complete", "thread-id": TEST_CODEX_SESSION,
        "pebrel_truncated_output": prefix,
    });
    let raw = format!("nebula-hook/1 source=codex\n{payload}");
    let event = crate::ai_hook::parse_remote_envelope(raw.as_bytes(), Some(4)).unwrap();
    assert!(event.message.is_none());
    assert!(event.answer.as_ref().unwrap().source().is_none());
    hub.complete_delegations_for_turn(&event);
    let callbacks = hub.take_ready_delegation_callbacks();
    assert_eq!(callbacks.len(), 1);
    validate_prompt(&callbacks[0].prompt).unwrap();
    let encoded = callbacks[0].prompt.split_once("worker_output=").unwrap().1;
    assert_eq!(serde_json::from_str::<String>(encoded).unwrap(), format!("{prefix} [truncated]"));
}

#[test]
fn delegation_completion_with_unicode_controls_can_be_submitted_to_the_caller() {
    let (hub, target) = delegation_hub(RuntimeTaskState::Finished);
    submitted_delegation(&hub, 3, &target);
    let output = "完成\u{7f}\u{85}\u{9b}原始结果：\"quoted\"\n下一行😀";
    let mut event = codex_turn_done("done");
    event.answer = None;
    event.message = Some(output.into());
    hub.complete_delegations_for_turn(&event);
    let callbacks = hub.take_ready_delegation_callbacks();
    assert_eq!(callbacks.len(), 1);
    validate_prompt(&callbacks[0].prompt).expect("completion must pass the terminal input guard");
    let encoded = callbacks[0].prompt.split_once("worker_output=").unwrap().1;
    assert_eq!(serde_json::from_str::<String>(encoded).unwrap(), output);
    assert!(hub.take_ready_delegation_callbacks().is_empty());
}

#[test]
fn deferred_callbacks_keep_order_while_other_callers_receive_results() {
    let (hub, target) = delegation_hub(RuntimeTaskState::Running);
    let mut snapshot = delegation_snapshot(
        RuntimeTaskState::Running,
        RuntimeTaskState::Finished,
        Some("claude-session-1"),
    );
    let callers = &mut snapshot.windows[0].tabs[0].panes;
    let mut other = callers[0].clone();
    other.id = 5;
    other.task_state = RuntimeTaskState::Idle;
    other.agent = Some(detected_agent("claude", Some("claude-session-2")));
    callers.push(other);
    hub.publish(snapshot.clone());

    let tasks = [3, 5, 3].map(|caller| {
        let task = submitted_delegation(&hub, caller, &target);
        hub.complete_delegations_for_turn(&codex_turn_done("result"));
        task.task_id
    });
    let ready = hub.take_ready_delegation_callbacks();
    assert_eq!(ready.len(), 1);
    assert_eq!(ready[0].task_id, tasks[1]);
    assert!(hub.take_ready_delegation_callbacks().is_empty());

    snapshot.windows[0].tabs[0].panes[0].task_state = RuntimeTaskState::Finished;
    hub.publish(snapshot);
    let ready = hub.take_ready_delegation_callbacks();
    assert_eq!(ready.len(), 2);
    assert_eq!(ready[0].task_id, tasks[0]);
    assert_eq!(ready[1].task_id, tasks[2]);
    assert!(!hub.has_delegation_work());
}

#[test]
fn a_window_local_pane_id_must_not_resolve_to_an_arbitrary_caller() {
    let mut snapshot = snapshot(RuntimeTaskState::Finished);
    let mut other = snapshot.windows[0].clone();
    other.id = 8;
    snapshot.windows.push(other);
    assert_eq!(snapshot.pane_target(None, 3).unwrap_err().code, "ambiguous_target");
    assert_eq!(snapshot.pane_target(Some(8), 3).unwrap().0, 8);
    assert_eq!(snapshot.pane_target(Some(9), 3).unwrap_err().code, "target_not_found");
}

#[test]
fn queued_completion_is_retired_when_the_origin_closes_or_changes_conversation() {
    for closed in [false, true] {
        let (hub, target) = delegation_hub(RuntimeTaskState::Running);
        submitted_delegation(&hub, 3, &target);
        hub.complete_delegations_for_turn(&codex_turn_done("old conversation result"));
        assert!(hub.has_pending_delegation_callbacks());

        let mut replaced = delegation_snapshot(
            RuntimeTaskState::Running,
            RuntimeTaskState::Finished,
            Some("another-claude-session"),
        );
        if closed {
            replaced.windows[0].tabs.remove(0);
        }
        hub.publish(replaced);
        assert!(!hub.has_delegation_work(), "an invalid caller must retire its queued result");

        hub.publish(delegation_snapshot(
            RuntimeTaskState::Finished,
            RuntimeTaskState::Finished,
            Some("claude-session-1"),
        ));
        assert!(hub.take_ready_delegation_callbacks().is_empty());
    }
}

#[test]
fn worker_loss_reports_one_failure_to_the_original_caller() {
    for reason in ["pane_closed", "pane_exited", "agent_replaced", "agent_exited", "agent_closed"] {
        let (hub, target) = delegation_hub(RuntimeTaskState::Finished);
        let receipt = submitted_delegation(&hub, 3, &target);
        let mut snapshot = delegation_snapshot(
            RuntimeTaskState::Finished,
            RuntimeTaskState::Running,
            Some("claude-session-1"),
        );
        match reason {
            "pane_exited" => hub.record_pane_exited(7, 4),
            "agent_closed" => hub.close_agent(&target.agent_id, "untrusted\nreason"),
            _ => {
                match reason {
                    "pane_closed" => {
                        snapshot.windows[0].tabs.remove(1);
                    },
                    "agent_replaced" => {
                        snapshot.windows[0].tabs[1].panes[0].agent =
                            Some(detected_agent("codex", Some("replacement")));
                    },
                    _ => snapshot.windows[0].tabs[1].panes[0].agent = None,
                }
                hub.publish(snapshot);
            },
        }
        hub.complete_delegations_for_turn(&codex_turn_done("late answer"));
        hub.record_pane_exited(7, 4);
        let callbacks = hub.take_ready_delegation_callbacks();
        assert_eq!(callbacks.len(), 1, "{reason}");
        let callback = &callbacks[0];
        assert_eq!(callback.task_id, receipt.task_id);
        assert_eq!(callback.origin, receipt.origin);
        assert!(callback.prompt.contains(&format!("failed. reason={reason} ")));
        assert!(callback.prompt.ends_with("worker_output=null"));
        validate_prompt(&callback.prompt).unwrap();
        assert!(!hub.has_delegation_work());
    }
}

#[test]
fn worker_exit_waits_for_the_caller_and_cannot_cross_a_session_change() {
    for replaced in [true, false] {
        let (hub, target) = delegation_hub(RuntimeTaskState::Running);
        submitted_delegation(&hub, 3, &target);
        hub.record_pane_exited(7, 4);
        assert!(hub.take_ready_delegation_callbacks().is_empty());
        assert!(hub.has_pending_delegation_callbacks());
        let session = if replaced { "other" } else { "claude-session-1" };
        let mut next =
            delegation_snapshot(RuntimeTaskState::Finished, RuntimeTaskState::Idle, Some(session));
        next.windows[0].tabs.remove(1);
        hub.publish(next);
        assert_eq!(hub.take_ready_delegation_callbacks().len(), usize::from(!replaced));
        assert!(!hub.has_delegation_work());
    }
}

#[test]
fn worker_exit_does_not_report_an_unsubmitted_or_failed_write() {
    for writing in [true, false] {
        let (hub, target) = delegation_hub(RuntimeTaskState::Finished);
        let receipt = hub.begin_delegation(3, &target).unwrap();
        if writing {
            let actual = detected_agent("codex", Some(TEST_CODEX_SESSION));
            let result = hub.submit_delegation(
                &receipt.task_id,
                &target,
                Some(&actual),
                RuntimeTaskState::Finished,
                || {
                    hub.record_pane_exited(7, 4);
                    Err(ApiError::new("input_failed", "worker exited"))
                },
            );
            assert_eq!(result.unwrap_err().code, "input_failed");
        } else {
            hub.record_pane_exited(7, 4);
        }
        assert!(!hub.has_delegation_work());
    }
}

#[test]
fn queued_completion_survives_worker_close_and_origin_window_move() {
    let (hub, target) = delegation_hub(RuntimeTaskState::Running);
    let receipt = submitted_delegation(&hub, 3, &target);
    hub.complete_delegations_for_turn(&codex_turn_done("finished before worker closed"));
    let mut next = delegation_snapshot(
        RuntimeTaskState::Running,
        RuntimeTaskState::Finished,
        Some("claude-session-1"),
    );
    next.windows[0].tabs.remove(1);
    hub.move_panes_to_window(7, 8, &[3]);
    next.windows[0].id = 8;
    hub.publish(next.clone());
    assert!(hub.take_ready_delegation_callbacks().is_empty());
    assert!(hub.has_pending_delegation_callbacks());

    next.windows[0].tabs[0].panes[0].task_state = RuntimeTaskState::Finished;
    hub.publish(next);
    let callbacks = hub.take_ready_delegation_callbacks();
    assert_eq!(callbacks.len(), 1);
    assert_eq!(callbacks[0].task_id, receipt.task_id);
    assert!(callbacks[0].prompt.contains("finished before worker closed"));
}

#[test]
fn only_completions_received_after_submission_own_the_delegated_task() {
    let (hub, target) = delegation_hub(RuntimeTaskState::Finished);
    let receipt = hub.begin_delegation(3, &target).unwrap();
    let before_submission = codex_turn_done("old turn");
    hub.complete_delegations_for_turn(&before_submission);
    assert!(hub.take_ready_delegation_callbacks().is_empty());

    let actual = detected_agent("codex", Some(TEST_CODEX_SESSION));
    hub.submit_delegation(
        &receipt.task_id,
        &target,
        Some(&actual),
        RuntimeTaskState::Finished,
        || Ok(()),
    )
    .unwrap();
    // A timeout in the transport thread can race an accepted UI write.
    hub.cancel_unsubmitted_delegation(&receipt.task_id);
    hub.complete_delegations_for_turn(&before_submission);
    assert!(hub.take_ready_delegation_callbacks().is_empty());
    hub.complete_delegations_for_turn(&codex_turn_done("delegated answer"));
    let callbacks = hub.take_ready_delegation_callbacks();
    assert_eq!(callbacks.len(), 1);
    assert_eq!(callbacks[0].task_id, receipt.task_id);
    assert!(callbacks[0].prompt.ends_with("worker_output=\"delegated answer\""));
}

#[test]
fn a_late_worker_session_id_rejects_another_conversations_result() {
    for reports_id in [true, false] {
        let hub = RuntimeHub::new();
        let target = hub
            .register_agent("worker".into(), crate::ai_agents::AgentKind::Codex, 7, 4, None, None)
            .unwrap();
        let ready = delegation_snapshot(
            RuntimeTaskState::Finished,
            RuntimeTaskState::Finished,
            Some("caller"),
        );
        let mut launching = ready.clone();
        launching.windows[0].tabs[1].panes[0].agent = Some(detected_agent("codex", None));
        hub.publish(launching);
        let receipt = submitted_delegation(&hub, 3, &target);
        assert!(receipt.target.session_id.is_none());
        hub.publish(ready);

        let mut stale = codex_turn_done("old answer");
        stale.session_id = Some("previous-session".into());
        hub.complete_delegations_for_turn(&stale);
        assert!(hub.take_ready_delegation_callbacks().is_empty());

        let mut done = codex_turn_done("current answer");
        if !reports_id {
            done.session_id = None;
        }
        hub.complete_delegations_for_turn(&done);
        hub.complete_delegations_for_turn(&done);
        let callbacks = hub.take_ready_delegation_callbacks();
        assert_eq!(callbacks.len(), 1);
        assert_eq!(callbacks[0].task_id, receipt.task_id);
        assert!(callbacks[0].prompt.ends_with("worker_output=\"current answer\""));
    }
}

#[test]
fn delegation_checks_worker_state_at_registration_and_at_the_write() {
    let (hub, target) = delegation_hub(RuntimeTaskState::Finished);
    let actual = detected_agent("codex", Some(TEST_CODEX_SESSION));
    for state in [
        RuntimeTaskState::Running,
        RuntimeTaskState::WaitingInput,
        RuntimeTaskState::Attention,
        RuntimeTaskState::Failed,
    ] {
        hub.publish(delegation_snapshot(
            RuntimeTaskState::Finished,
            state,
            Some("claude-session-1"),
        ));
        assert_eq!(hub.begin_delegation(3, &target).unwrap_err().code, "target_busy");
    }
    hub.publish(delegation_snapshot(
        RuntimeTaskState::Finished,
        RuntimeTaskState::Finished,
        Some("claude-session-1"),
    ));
    let receipt = hub.begin_delegation(3, &target).unwrap();
    let submit = |state, agent: Option<&RuntimeAgent>| {
        hub.submit_delegation(&receipt.task_id, &target, agent, state, || {
            panic!("unexpected write")
        })
    };
    assert_eq!(submit(RuntimeTaskState::Running, Some(&actual)).unwrap_err().code, "target_busy");
    let replaced = detected_agent("codex", Some("another-session"));
    assert_eq!(
        submit(RuntimeTaskState::Finished, Some(&replaced)).unwrap_err().code,
        "agent_identity_mismatch"
    );
    assert_eq!(
        submit(RuntimeTaskState::Finished, None).unwrap_err().code,
        "agent_identity_mismatch"
    );
    hub.cancel_unsubmitted_delegation(&receipt.task_id);
    assert_eq!(
        submit(RuntimeTaskState::Finished, Some(&actual)).unwrap_err().code,
        "delegation_not_pending"
    );
}

#[test]
fn failed_delegation_input_releases_the_worker() {
    let (hub, target) = delegation_hub(RuntimeTaskState::Finished);
    let actual = detected_agent("codex", Some(TEST_CODEX_SESSION));
    let receipt = hub.begin_delegation(3, &target).unwrap();
    let error = hub
        .submit_delegation(
            &receipt.task_id,
            &target,
            Some(&actual),
            RuntimeTaskState::Finished,
            || Err(ApiError::new("input_in_progress", "pending input")),
        )
        .unwrap_err();
    assert_eq!(error.code, "input_in_progress");
    assert!(hub.begin_delegation(3, &target).is_ok());
    hub.complete_delegations_for_turn(&codex_turn_done("prior task"));
    assert!(hub.take_ready_delegation_callbacks().is_empty());
}

#[test]
fn local_commands_never_reserve_a_worker_or_start_a_delegated_launch() {
    let (hub, target) = delegation_hub(RuntimeTaskState::Finished);
    let sink = EventSink::Callback(Arc::new(|_| panic!("local command was dispatched")));
    let error =
        super::super::agent_api::delegate_task(3, None, &target, "/model".into(), &sink, &hub)
            .unwrap_err();
    assert_eq!(error.code, "invalid_params");
    assert!(!hub.has_delegation_work());
    let mut launch = json!({
        "steps": [{
            "id": "worker", "op": "agent_launch",
            "target": {"window_id": 7, "pane_id": 4},
            "name": "worker", "kind": "claude", "initial_prompt": "/clear",
            "origin_pane_id": 3
        }]
    });
    let error = super::super::orchestrate::validate_params(&launch).unwrap_err();
    assert_eq!(error.code, "invalid_params");
    assert!(error.message.contains("model turn"));
    launch["steps"][0]["initial_prompt"] = json!("/compact");
    super::super::orchestrate::validate_params(&launch).unwrap();
    launch["steps"][0]["initial_prompt"] = json!("/clear");
    launch["steps"][0].as_object_mut().unwrap().remove("origin_pane_id");
    super::super::orchestrate::validate_params(&launch).unwrap();
}

#[test]
fn orchestrated_first_task_returns_to_its_original_agent_once() {
    for failure in ["none", "origin_replaced", "write_failed"] {
        let hub = RuntimeHub::new();
        let mut initial = delegation_snapshot(
            RuntimeTaskState::Running,
            RuntimeTaskState::Idle,
            Some("claude-session-1"),
        );
        initial.windows[0].tabs[1].panes[0].agent = None;
        initial.windows[0].tabs[1].panes[0].running_program = None;
        hub.publish(initial);
        let worker_hub = hub.clone();
        let sink = EventSink::Callback(Arc::new(move |callback| {
            let RuntimeCallback::Control(dispatch) = callback else { return };
            match &dispatch.command {
                RuntimeCommand::AgentStart { pane_id: Some(pane_id), name, kind, .. } => {
                    let agent = worker_hub
                        .register_agent(
                            name.clone(),
                            *kind,
                            7,
                            *pane_id,
                            Some(TEST_CODEX_SESSION.into()),
                            None,
                        )
                        .unwrap();
                    let origin = if failure == "origin_replaced" {
                        "another-claude"
                    } else {
                        "claude-session-1"
                    };
                    worker_hub.publish(delegation_snapshot(
                        RuntimeTaskState::Running,
                        RuntimeTaskState::Idle,
                        Some(origin),
                    ));
                    dispatch.respond(Ok(
                        json!({"action": {"agent": agent, "window_id": 7, "pane_id": pane_id}}),
                    ));
                },
                RuntimeCommand::DelegationPrompt { agent, generation, task_id, text } => {
                    assert_eq!(text, "first delegated task");
                    let target = worker_hub.active_agent(agent, *generation).unwrap();
                    let actual = detected_agent("codex", Some(TEST_CODEX_SESSION));
                    let result = worker_hub.submit_delegation(
                        task_id,
                        &target,
                        Some(&actual),
                        RuntimeTaskState::Idle,
                        || {
                            if failure == "write_failed" {
                                Err(ApiError::new("input_in_progress", "fixture busy"))
                            } else {
                                Ok(())
                            }
                        },
                    );
                    dispatch.respond(result.map(|_| json!({"action": {"submitted": true}})));
                },
                RuntimeCommand::ReadPane { .. } => {
                    dispatch.respond(Ok(json!({"action": {"text": "", "returned_lines": 0}})));
                },
                command => panic!("unexpected unowned submission: {command:?}"),
            }
        }));
        let receipt = super::super::orchestrate::execute_for_test(
            &json!({
                "steps": [{
                    "id": "worker", "op": "agent_launch",
                    "target": {"window_id": 7, "pane_id": 4},
                    "name": "worker", "kind": "codex", "initial_prompt": "first delegated task",
                    "origin_pane_id": 3
                }]
            }),
            &sink,
            &hub,
        )
        .unwrap();
        if failure != "none" {
            assert_eq!(receipt["ok"], false);
            assert_eq!(
                receipt["steps"][0]["error"]["code"],
                if failure == "origin_replaced" {
                    "origin_identity_changed"
                } else {
                    "input_in_progress"
                }
            );
            assert!(hub.lock().pending_delegations.is_empty());
            continue;
        }
        assert_eq!(receipt["ok"], true);
        let delegation = &receipt["steps"][0]["action"]["delegation"];
        assert_eq!(delegation["origin"]["session_id"], "claude-session-1");
        assert_eq!(delegation["status"], "submitted");
        hub.complete_delegations_for_turn(&codex_turn_done("first task answer"));
        assert!(
            hub.take_ready_delegation_callbacks().is_empty(),
            "wait for the original caller to settle"
        );
        hub.publish(delegation_snapshot(
            RuntimeTaskState::Finished,
            RuntimeTaskState::Finished,
            Some("claude-session-1"),
        ));
        let callbacks = hub.take_ready_delegation_callbacks();
        assert_eq!(callbacks.len(), 1);
        assert_eq!(callbacks[0].task_id, delegation["task_id"].as_str().unwrap());
        assert!(callbacks[0].prompt.contains("first task answer"));
        hub.complete_delegations_for_turn(&codex_turn_done("repeated completion"));
        assert!(hub.take_ready_delegation_callbacks().is_empty());
    }
}
