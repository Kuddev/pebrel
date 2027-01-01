use pebrel_terminal::event::VoidListener;
use pebrel_terminal::event_loop::StreamProcessor;
use pebrel_terminal::index::Point;

use super::super::transport::status;
use super::*;

fn pane() -> (Arc<Pane>, mpsc::Receiver<Msg>) {
    let size = WindowSize { num_cols: 16, num_lines: 2, cell_width: 8, cell_height: 16 };
    let publisher = Publisher::new(size);
    let (tx, rx) = EventLoopSender::standalone().unwrap();
    assert!(publisher.input.set(tx).is_ok());
    let term = Arc::new(FairMutex::new(Term::new(Default::default(), &size, publisher.clone())));
    (Arc::new(Pane { pid: 42, term, publisher }), rx)
}

fn feed(pane: &Pane, parser: &mut StreamProcessor, bytes: &[u8]) {
    let mut term = pane.term.lock();
    parser.feed(&mut term, &pane.publisher, bytes);
    pane.publisher.stream_change(StreamChange::Output(bytes, parser.sync_bytes_count()));
}

#[test]
fn reconnect_rejects_stale_input_and_close_even_before_old_writer_drops() {
    let (pane, rx) = pane();
    let mut old = Subscription::subscribe(pane.clone(), 1, false).unwrap();
    Subscription::disconnect(&pane, old.key);
    let new = Subscription::subscribe(pane.clone(), 2, false).unwrap();
    let publisher = &pane.publisher;
    assert!(!publisher.control(old.key, |tx| tx.relay_input(b"old".to_vec(), None).is_ok()));
    assert!(!publisher.control(old.key, |tx| tx.send(Msg::Shutdown).is_ok()));
    assert!(matches!(rx.try_recv(), Err(mpsc::TryRecvError::Empty)));
    assert_eq!(old.checkpoint(&mut Vec::new()).unwrap_err().kind(), io::ErrorKind::NotConnected);
    drop(old);

    assert!(publisher.control(new.key, |tx| tx.relay_input(b"new".to_vec(), None).is_ok()));
    assert!(publisher.control(new.key, |tx| tx.send(Msg::Shutdown).is_ok()));
    assert!(matches!(rx.try_recv(), Ok(Msg::Input(bytes)) if bytes.as_ref() == b"new"));
    assert!(matches!(rx.try_recv(), Ok(Msg::Shutdown)));
}

#[test]
fn observers_share_output_with_one_exclusive_controller() {
    let (pane, rx) = pane();
    let first = Subscription::subscribe(pane.clone(), 1, true).unwrap();
    let owner = Subscription::subscribe(pane.clone(), 2, false).unwrap();
    let second = Subscription::subscribe(pane.clone(), 3, true).unwrap();
    let denied = Subscription::subscribe(pane.clone(), 4, false);
    assert!(matches!(denied, Err(e) if e.kind() == io::ErrorKind::WouldBlock));

    for observer in [&first, &second] {
        assert!(!pane.publisher.control(observer.key, |tx| tx.send(Msg::Shutdown).is_ok()));
    }
    assert!(pane.publisher.control(owner.key, |tx| tx.relay_input(vec![42], None).is_ok()));
    assert!(matches!(rx.try_recv(), Ok(Msg::Input(bytes)) if bytes.as_ref() == [42]));
    feed(&pane, &mut StreamProcessor::default(), b"shared");
    for peer in [&first, &owner, &second] {
        let frame = peer.rx.try_recv().unwrap();
        assert!(matches!(frame.0, Output::Bytes));
        assert_eq!(&*frame.1, b"shared");
    }
}

#[test]
fn observers_cannot_starve_a_restarted_controller() {
    let (pane, _) = pane();
    let readers: Vec<_> = (0..MAX_OBSERVERS as u64)
        .map(|key| Subscription::subscribe(pane.clone(), key, true).unwrap())
        .collect();
    assert!(Subscription::subscribe(pane.clone(), 100, true).is_err());
    let owner = Subscription::subscribe(pane.clone(), 101, false).unwrap();
    assert!(Subscription::subscribe(pane.clone(), 102, false).is_err());
    drop(owner);
    assert!(Subscription::subscribe(pane.clone(), 103, true).is_err());
    let next = Subscription::subscribe(pane.clone(), 104, false).unwrap();
    assert!(pane.publisher.control(next.key, |_| true));
    drop(readers);
    assert!(Subscription::subscribe(pane, 105, true).is_ok());
}

#[test]
fn authenticated_hooks_are_controller_only_and_not_replayed_on_attach() {
    let (pane, _) = pane();
    let mut owner = Subscription::subscribe(pane.clone(), 1, false).unwrap();
    let observer = Subscription::subscribe(pane.clone(), 2, true).unwrap();
    pane.publisher.hook(b"before".to_vec(), false);
    assert!(owner.rx.try_recv().is_err());
    owner.enable_hooks(true);
    pane.publisher.send_event(Event::AiHookEnvelope(b"guest".to_vec()));
    pane.publisher.hook(b"local".to_vec(), false);
    for remote in [true, false] {
        let packet = owner.rx.try_recv().unwrap();
        assert!(matches!(packet.0, Output::Hook { remote: guest } if guest == remote));
    }
    assert!(observer.rx.try_recv().is_err());
    drop(owner);
    pane.publisher.hook(b"old".to_vec(), false);
    let next = Subscription::subscribe(pane, 3, false).unwrap();
    assert!(next.rx.try_recv().is_err());
}

#[test]
fn oversized_synchronized_update_never_installs_a_truncated_parser_prefix() {
    use pebrel_terminal::term::TermMode;
    use std::time::Duration;

    for timeout in [false, true] {
        let (pane, _) = pane();
        let mut parser = StreamProcessor::default();
        feed(&pane, &mut parser, b"primary\x1b[?2026h\x1b[?1049h\x1b[HTUI");
        let chunk = vec![b'\r'; CHUNK - 1];
        for _ in 0..19 {
            feed(&pane, &mut parser, &chunk);
        }
        assert!(parser.sync_bytes_count() > CHUNK + CONTROL);
        let mut observer = Subscription::subscribe(pane.clone(), 2, true).unwrap();
        let (started, starting) = mpsc::channel();
        let (finished, result) = mpsc::channel();
        let reader = std::thread::spawn(move || {
            let mut wire = Vec::new();
            started.send(()).unwrap();
            observer.checkpoint(&mut wire).unwrap();
            finished.send(wire).unwrap();
        });
        starting.recv().unwrap();
        // A valid cut is impossible before the terminator or the host watchdog.
        assert!(matches!(
            result.recv_timeout(Duration::from_millis(100)),
            Err(mpsc::RecvTimeoutError::Timeout)
        ));
        if timeout {
            let mut term = pane.term.lock();
            parser.stop_sync(&mut term);
            pane.publisher.stream_change(StreamChange::Flush);
        } else {
            feed(&pane, &mut parser, b"\x1b[?2026l");
        }
        let wire = result.recv_timeout(Duration::from_secs(3)).unwrap();
        reader.join().unwrap();
        let mut input = wire.as_slice();
        let Output::Snapshot { size, .. } = receive(&mut input).unwrap() else { panic!() };
        let grid = read_block(&mut input, SNAPSHOT).unwrap();
        let prefix = read_block(&mut input, CHUNK + CONTROL).unwrap();
        assert!(prefix.len() <= CHUNK);
        let mut client = Term::new(Default::default(), &size, VoidListener);
        client.restore_checkpoint(serde_json::from_slice(&grid).unwrap()).unwrap();
        assert!(client.mode().contains(TermMode::ALT_SCREEN));
        assert_eq!(client.grid()[Point::default()].c, 'T');
        let mut live = StreamProcessor::default();
        let mut scratch = Term::new(Default::default(), &size, VoidListener);
        live.feed(&mut scratch, &VoidListener, &prefix);
        let back = b"\x1b[?1049l!";
        feed(&pane, &mut parser, back);
        live.feed(&mut client, &VoidListener, back);
        assert_eq!(
            serde_json::to_vec(&client.checkpoint()).unwrap(),
            serde_json::to_vec(&pane.term.lock().checkpoint()).unwrap()
        );
    }
}

#[test]
fn offline_hook_state_is_private_silent_and_expires_at_the_shell_boundary() {
    use crate::ai_agents::AgentStatus;
    use crate::ai_hook::parse_remote_envelope;
    let (pane, _) = pane();
    let mut observer = Subscription::subscribe(pane.clone(), 1, true).unwrap();
    let emit = |name: &str, seq: u64| {
        let payload = serde_json::json!({
            "hook_event_name":name, "session_id":"offline-claude", "bridge_sequence":seq,
            "event_id":format!("edge-{seq}"), "last_assistant_message":"not-in-a-snapshot",
        });
        let wire = format!("pebrel-hook/1 source=claude\n{payload}");
        let mut event = parse_remote_envelope(wire.as_bytes(), Some(9201)).unwrap();
        event.agent_pid = Some(pane.pid);
        event.message = Some("not-in-a-snapshot".into());
        pane.publisher.native_hook(pane.pid, &event, super::super::hooks::encode(&event).unwrap());
    };
    let snapshot = |peer: &mut Subscription| {
        let mut wire = Vec::new();
        peer.checkpoint(&mut wire).unwrap();
        assert!(!wire.windows(b"not-in-a-snapshot".len()).any(|s| s == b"not-in-a-snapshot"));
        let Output::Snapshot { agent, .. } = receive(&wire[..]).unwrap() else { panic!() };
        agent
    };
    emit("SessionStart", 1);
    emit("UserPromptSubmit", 2);
    emit("PermissionRequest", 3);
    assert!(snapshot(&mut observer).is_none());
    let mut controller = Subscription::subscribe(pane.clone(), 2, false).unwrap();
    assert!(snapshot(&mut controller).is_none(), "v1 without hook support");
    controller.enable_hooks(true);
    let saved = snapshot(&mut controller).unwrap();
    assert_eq!(saved.lifecycle().status(), AgentStatus::Blocked);
    assert_eq!(saved.lifecycle().primary_pid(), Some(pane.pid));
    assert_eq!(saved.lifecycle().primary_session(), Some("offline-claude"));
    assert!(controller.rx.try_recv().is_err(), "replayed the request");
    drop(controller);
    emit("PostToolUse", 4);
    emit("Stop", 5);
    let mut next = Subscription::subscribe(pane.clone(), 3, false).unwrap();
    next.enable_hooks(true);
    assert_eq!(snapshot(&mut next).unwrap().lifecycle().status(), AgentStatus::Done);
    emit("Stop", 5);
    assert!(next.rx.try_recv().is_err(), "duplicated a completed hook after reconnect");
    emit("UserPromptSubmit", 6);
    assert!(matches!(next.rx.try_recv().unwrap().0, Output::Hook { remote: false }));
    assert_eq!(snapshot(&mut next).unwrap().lifecycle().status(), AgentStatus::Working);
    pane.publisher.send_event(Event::CommandDone { exit_code: Some(0), empty_prompt_zone: false });
    assert!(snapshot(&mut next).is_none());
    assert!(snapshot(&mut observer).is_none());
}

#[test]
fn saturated_subscriber_recovers_final_grid_parser_tail_and_exit_status() {
    const BURST: usize = 256;
    const RAW_STATUS: i64 = 0x0700;

    let (pane, _rx) = pane();
    let mut slow = Subscription::subscribe(pane.clone(), 1, true).unwrap();
    let fast = Subscription::subscribe(pane.clone(), 2, false).unwrap();
    let mut parser = StreamProcessor::default();
    for _ in 0..BURST {
        feed(&pane, &mut parser, b"\r.");
        assert_eq!(&*fast.rx.try_recv().unwrap().1, b"\r.");
    }
    assert!((1..BURST).contains(&slow.rx.try_iter().count()));
    assert!(matches!(slow.rx.try_recv(), Err(mpsc::TryRecvError::Disconnected)));

    // The PTY worker reports child status before draining the final output.
    pane.publisher.send_event(Event::ChildExit(status(RAW_STATUS)));
    let tail = b"\rfinal\x1b[";
    feed(&pane, &mut parser, tail);
    pane.term.lock().exit();
    assert_eq!(&*fast.rx.try_recv().unwrap().1, tail);

    let mut wire = Vec::new();
    slow.checkpoint(&mut wire).unwrap();
    let mut input = wire.as_slice();
    let Output::Snapshot { size, .. } = receive(&mut input).unwrap() else {
        panic!("expected a final checkpoint");
    };
    let grid = read_block(&mut input, SNAPSHOT).unwrap();
    let mut restored = Term::new(Default::default(), &size, VoidListener);
    restored.restore_checkpoint(serde_json::from_slice(&grid).unwrap()).unwrap();
    assert_eq!(restored.bounds_to_string(Point::default(), restored.grid().cursor.point), "final");
    let prefix = read_block(&mut input, CHUNK + CONTROL).unwrap();
    assert_eq!(prefix, [b"\r.".repeat(BURST), tail.to_vec()].concat());
    assert!(input.is_empty());
    for peer in [&fast, &slow] {
        assert!(matches!(peer.rx.try_recv().unwrap().0, Output::ChildExit(RAW_STATUS)));
        assert!(matches!(peer.rx.try_recv().unwrap().0, Output::Exit));
        assert!(matches!(peer.rx.try_recv(), Err(mpsc::TryRecvError::Disconnected)));
    }
}
