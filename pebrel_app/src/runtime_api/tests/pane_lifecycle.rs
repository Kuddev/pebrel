use super::*;

#[test]
fn unrelated_exit_does_not_consume_a_pending_pane_move() {
    let (hub, worker) = delegation_hub(RuntimeTaskState::Running);
    let mut next = delegation_snapshot(
        RuntimeTaskState::Running,
        RuntimeTaskState::Running,
        Some("claude-session-1"),
    );
    let run = RuntimePaneRun { run_id: 51, phase: RuntimeRunPhase::Started };
    next.windows[0].tabs[1].panes[0].active_run = Some(run);
    let before = hub.publish(next.clone());
    let (_, _, receiver) = hub.subscribe();

    hub.move_panes_to_window(7, 8, &[4]);
    hub.record_pane_exited(7, 3);
    let exited = receiver.try_recv().unwrap();
    assert_eq!(exited.revision, before.revision + 1);
    assert_eq!(exited.windows, before.windows);
    assert_eq!(exited.pane_lifecycles.len(), 1);
    let exit = &exited.pane_lifecycles[0];
    assert_eq!((exit.window_id, exit.pane_id), (7, 3));
    assert_eq!(exit.event, RuntimePaneLifecycleKind::Exited);
    let in_transit = hub.active_agent(&worker.agent_id, Some(worker.generation)).unwrap();
    assert_eq!(in_transit.window_id, 8);

    let window = &mut next.windows[0];
    window.id = 8;
    window.focused_pane_id = Some(4);
    window.tabs.remove(0);
    window.tabs[0].index = 0;
    window.tabs[0].active = true;
    let moved = hub.publish(next);
    assert_eq!(moved.revision, exited.revision + 1);
    assert_eq!(moved.pane_lifecycles, exited.pane_lifecycles);
    let pane = moved.pane(Some(8), 4).unwrap();
    assert_eq!(pane.agent.as_ref().unwrap().agent_id.as_ref(), Some(&worker.agent_id));
    assert_eq!(pane.state_change_seq, before.pane(Some(7), 4).unwrap().state_change_seq);
    assert_eq!(pane.active_run, Some(run));
    assert!(hub.lock().completed_runs.is_empty());
    assert_eq!(receiver.try_recv().unwrap(), moved);
}

#[test]
fn close_does_not_retire_an_agent_awaiting_its_first_snapshot() {
    let hub = RuntimeHub::new();
    hub.publish(snapshot(RuntimeTaskState::Running));
    let worker = hub
        .register_agent("worker".into(), crate::ai_agents::AgentKind::Codex, 8, 3, None, None)
        .unwrap();
    let (_, _, receiver) = hub.subscribe();

    hub.record_pane_closed(7, 3);
    hub.record_pane_exited(7, 3);
    let closed = receiver.try_recv().unwrap();
    assert_eq!(closed.pane_lifecycles[0].event, RuntimePaneLifecycleKind::Closed);
    assert_eq!(hub.current().unwrap(), closed);
    assert!(matches!(receiver.try_recv(), Err(mpsc::TryRecvError::Empty)));
    assert!(hub.active_agent(&worker.agent_id, Some(worker.generation)).is_ok());
}
