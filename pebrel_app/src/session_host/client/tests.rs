use std::net::{Ipv4Addr, TcpListener};

use super::*;
use crate::ai_hook::lifecycle::{AgentCheckpoint, HostedAgent};

const SIZE: WindowSize = WindowSize { num_cols: 18, num_lines: 4, cell_width: 8, cell_height: 16 };

fn pair() -> (TcpStream, TcpStream) {
    let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
    let peer = TcpStream::connect(listener.local_addr().unwrap()).unwrap();
    (listener.accept().unwrap().0, peer)
}

fn ready(peer: &TcpStream) {
    send(peer, &Output::Ready { pid: 456, size: SIZE, hooks: true }).unwrap();
}

#[test]
fn legacy_v1_snapshot_without_agent_preserves_terminal_metadata() {
    let legacy = serde_json::json!({"Snapshot": {"size": SIZE, "title": "shell", "cwd": "/work"}});
    let mut wire = Vec::new();
    send(&mut wire, &legacy).unwrap();
    let Output::Snapshot { size, title, cwd, agent } = receive(&wire[..]).unwrap() else {
        panic!("expected a v1 snapshot");
    };
    assert_eq!(size.num_cols, SIZE.num_cols);
    assert_eq!(title.as_deref(), Some("shell"));
    assert_eq!(cwd.as_deref(), Some("/work"));
    assert!(agent.is_none());
    let observer = Output::Snapshot { size, title, cwd, agent: None };
    assert_eq!(serde_json::to_value(observer).unwrap(), legacy);
}

fn checkpoint(pane: Option<u64>, pid: u32, session: &str) -> Option<AgentCheckpoint> {
    let payload = serde_json::json!({"hook_event_name": "UserPromptSubmit", "session_id": session});
    let wire = format!("pebrel-hook/1 source=claude\n{payload}");
    let mut event = crate::ai_hook::parse_remote_envelope(wire.as_bytes(), pane).unwrap();
    event.agent_pid = Some(pid);
    let mut host = HostedAgent::default();
    assert!(host.observe(&event));
    host.checkpoint()
}

fn handoff(shell: u32, pane: Option<u64>, snapshots: &[Option<&AgentCheckpoint>]) -> Attachment {
    let (client, peer) = pair();
    send(&peer, &Output::Ready { pid: shell, size: SIZE, hooks: true }).unwrap();
    let term = FairMutex::new(Term::new(Config::default(), &SIZE, VoidListener));
    let grid = encode(&term.lock().checkpoint(), SNAPSHOT).unwrap();
    for &agent in snapshots {
        let agent = agent.cloned().map(Box::new);
        send(&peer, &Output::Snapshot { size: SIZE, title: None, cwd: None, agent }).unwrap();
        write_block(&peer, &grid, SNAPSHOT).unwrap();
        write_block(&peer, &[], CHUNK + CONTROL).unwrap();
    }
    send(&peer, &Output::Exit).unwrap();
    let attachment = Attachment::default();
    let mut frames = 0;
    let changed = || {
        assert_eq!(attachment.pid.load(Ordering::Acquire), shell);
        frames += 1;
        Ok(true)
    };
    mirror(&client, &term, &VoidListener, &attachment, None, pane, true, || Ok(()), changed)
        .unwrap();
    assert_eq!(frames, snapshots.len());
    attachment
}

#[test]
fn missing_pane_or_dead_agent_cannot_claim_a_shell() {
    let shell = std::process::id();
    assert!(checkpoint(None, shell, "unrouted").is_none());
    let dead = checkpoint(Some(7711), u32::MAX, "exited").unwrap();
    assert!(!dead.live_in(7711, shell));
    for controller in [None, Some(7711)] {
        assert!(handoff(shell, controller, &[Some(&dead)]).agent.get().is_none());
    }
}

#[test]
fn foreground_process_fixture() {
    if std::env::var_os("PEBREL_TEST_LIVE_AGENT_CHILD").is_some() {
        // Bound the lifetime even if the test driver dies before dropping its PTY.
        thread::sleep(Duration::from_secs(15));
    }
}

#[test]
fn only_the_matching_controller_can_restore_a_live_agent_on_its_first_snapshot() {
    use pebrel_terminal::tty::EventedPty as _;
    use std::time::Instant;

    // Run the test binary itself under a known executable name. The terminal,
    // PID and job ownership are real; no user-installed provider is invoked.
    let dir = tempfile::tempdir().unwrap();
    let program = dir.path().join(format!("claude{}", std::env::consts::EXE_SUFFIX));
    std::fs::copy(std::env::current_exe().unwrap(), &program).unwrap();
    let mut options = tty::Options::default();
    options.shell = Some(tty::Shell::new(
        program.to_str().unwrap().into(),
        vec!["--exact".into(), "session_host::client::tests::foreground_process_fixture".into()],
    ));
    options.env.insert("PEBREL_TEST_LIVE_AGENT_CHILD".into(), "1".into());
    let mut child = tty::new(&options, SIZE, 0).unwrap();
    child.set_hangup_grace(Duration::from_millis(300));
    let pid = child.child_pid().unwrap();
    let pane = Some(7712);
    let first = checkpoint(pane, pid, "original").unwrap();
    let later = checkpoint(pane, pid, "replacement").unwrap();
    let deadline = Instant::now() + Duration::from_secs(3);
    while !first.live_in(7712, pid) {
        assert!(Instant::now() < deadline, "foreground fixture missing from process cache");
        thread::sleep(Duration::from_millis(20));
    }
    assert!(!first.live_in(7713, pid));
    for controller in [None, Some(7713)] {
        assert!(handoff(pid, controller, &[Some(&first)]).agent.get().is_none());
    }
    assert!(later.live_in(7712, pid));
    assert!(handoff(pid, pane, &[None, Some(&later)]).agent.get().is_none());
    let owner = handoff(pid, pane, &[Some(&first), Some(&later)]);
    assert_eq!(owner.agent.get().unwrap().lifecycle().primary_session(), Some("original"));
    drop(child);
    let deadline = Instant::now() + Duration::from_secs(3);
    while first.live_in(7712, pid) {
        assert!(Instant::now() < deadline, "dead PID still eligible");
        thread::sleep(Duration::from_millis(20));
    }
    assert!(handoff(pid, pane, &[Some(&first)]).agent.get().is_none());
}

#[test]
fn cancelled_creates_and_dropped_views_do_not_keep_the_queue_alive() {
    let (notifier, pending) = Pending::channel().unwrap();
    notifier.0.send(Msg::Input(b"queued".as_slice().into())).unwrap();
    assert!(!pending.cancelled());
    notifier.0.send(Msg::Shutdown).unwrap();
    assert!(pending.cancelled());
    assert!(notifier.0.send(Msg::Resize(SIZE)).is_err());
    drop(notifier);
    assert!(pending.sender.upgrade().is_none());

    let (notifier, pending) = Pending::channel().unwrap();
    drop(notifier);
    assert!(pending.cancelled());
    assert!(matches!(pending.rx.try_recv(), Err(mpsc::TryRecvError::Disconnected)));
}

#[test]
fn zero_pid_ready_cannot_open_the_keyboard_or_leave_the_controller_pending() {
    let (client, peer) = pair();
    send(&peer, &Output::Ready { pid: 0, size: SIZE, hooks: true }).unwrap();
    let term = FairMutex::new(Term::new(Config::default(), &SIZE, VoidListener));
    let attachment = Attachment::default();
    let result = mirror(
        &client,
        &term,
        &VoidListener,
        &attachment,
        None,
        Some(7),
        false,
        || panic!("must not start the keyboard with PID zero"),
        || panic!("unavailable shell must not publish a frame"),
    );
    assert_eq!(result.unwrap_err().kind(), io::ErrorKind::InvalidData);
    assert_eq!(attachment.pid.load(Ordering::Acquire), 0);
}

#[test]
fn readiness_without_a_complete_checkpoint_cannot_release_input_or_publish_pid() {
    for failure in [
        Output::Exit,
        Output::Bytes,
        Output::Snapshot { size: SIZE, title: None, cwd: None, agent: None },
    ] {
        let (client, peer) = pair();
        ready(&peer);
        send(&peer, &failure).unwrap();
        // Simulate EOF after a valid grid but before the incremental parser suffix.
        let term = FairMutex::new(Term::new(Config::default(), &SIZE, VoidListener));
        if matches!(failure, Output::Snapshot { .. }) {
            write_block(&peer, &serde_json::to_vec(&term.lock().checkpoint()).unwrap(), SNAPSHOT)
                .unwrap();
        }
        peer.shutdown(Shutdown::Write).unwrap();
        let attachment = Attachment::default();
        let result = mirror(
            &client,
            &term,
            &VoidListener,
            &attachment,
            None,
            Some(7),
            true,
            || panic!("keyboard started before the snapshot was accepted"),
            || panic!("incomplete session became visible"),
        );
        assert!(result.is_err());
        assert_eq!(attachment.pid.load(Ordering::Acquire), 0);
        assert!(attachment.agent.get().is_none());
    }
}

#[test]
fn controller_is_released_once_only_after_the_saved_grid_is_installed() {
    let (client, peer) = pair();
    ready(&peer);
    let mut source = Term::new(Config::default(), &SIZE, VoidListener);
    StreamProcessor::default().feed(&mut source, &VoidListener, b"old terminal");
    for _ in 0..2 {
        send(&peer, &Output::Snapshot { size: SIZE, title: None, cwd: None, agent: None }).unwrap();
        write_block(&peer, &serde_json::to_vec(&source.checkpoint()).unwrap(), SNAPSHOT).unwrap();
        write_block(&peer, &[], CHUNK + CONTROL).unwrap();
    }
    send(&peer, &Output::Exit).unwrap();
    let attachment = Attachment::default();
    let term = FairMutex::new(Term::new(Config::default(), &SIZE, VoidListener));
    let mut starts = 0;
    let mut frames = 0;
    mirror(
        &client,
        &term,
        &VoidListener,
        &attachment,
        None,
        Some(7),
        true,
        || {
            assert_eq!(term.lock().grid().cursor.point, source.grid().cursor.point);
            starts += 1;
            Ok(())
        },
        || {
            assert_eq!(attachment.pid.load(Ordering::Acquire), 456);
            frames += 1;
            Ok(true)
        },
    )
    .unwrap();
    assert_eq!((starts, frames), (1, 2));
}
