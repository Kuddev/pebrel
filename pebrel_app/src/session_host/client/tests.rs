use std::net::{Ipv4Addr, TcpListener};

use super::*;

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
