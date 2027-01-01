use super::*;
use crate::{
    event::OnResize,
    term::{Config, test::TermSize},
};
use std::{os::fd::AsRawFd, sync::Mutex};

#[derive(Debug, PartialEq)]
enum Change {
    Output(Vec<u8>, usize),
    Resize([u16; 4], [u16; 4]),
    Metrics([u16; 4]),
    Realign(usize),
    Flush,
}

fn dimensions(size: WindowSize) -> [u16; 4] {
    [size.num_cols, size.num_lines, size.cell_width, size.cell_height]
}

#[derive(Clone, Default)]
struct Listener(Arc<Mutex<Vec<Event>>>, Option<Sender<Change>>);

impl Listener {
    fn record_changes(&mut self) -> Receiver<Change> {
        let (tx, rx) = mpsc::channel();
        self.1 = Some(tx);
        rx
    }
}

impl EventListener for Listener {
    fn stream_change(&self, change: event::StreamChange<'_>) {
        use event::StreamChange;
        let Some(tx) = &self.1 else { return };
        let _ = tx.send(match change {
            StreamChange::Output(bytes, pending) => Change::Output(bytes.to_vec(), pending),
            StreamChange::Resize { grid, pty } => Change::Resize(dimensions(grid), dimensions(pty)),
            StreamChange::Metrics(size) => Change::Metrics(dimensions(size)),
            StreamChange::Realign(row) => Change::Realign(row),
            StreamChange::Flush => Change::Flush,
        });
    }

    fn send_event(&self, event: Event) {
        self.0.lock().unwrap().push(event);
    }
}

// A single write can arrive in several PTY reads.
fn assert_output(changes: &[Change], wire: &[u8], pending: usize) {
    let mut actual = Vec::new();
    for change in changes {
        let Change::Output(bytes, _) = change else { panic!("unexpected {change:?}") };
        assert!(!bytes.is_empty());
        actual.extend_from_slice(bytes);
    }
    assert_eq!(actual, wire);
    assert!(matches!(changes.last(), Some(Change::Output(_, count)) if *count == pending));
}

struct Pty(File, bool, Option<mpsc::Sender<()>>);
impl tty::EventedReadWrite for Pty {
    type Reader = File;
    type Writer = File;
    unsafe fn register(&mut self, p: &Arc<Poller>, e: PollingEvent, m: PollMode) -> io::Result<()> {
        unsafe { p.add_with_mode(&self.0, e, m) }
    }
    fn reregister(&mut self, p: &Arc<Poller>, e: PollingEvent, m: PollMode) -> io::Result<()> {
        p.modify_with_mode(&self.0, e, m)
    }
    fn deregister(&mut self, p: &Arc<Poller>) -> io::Result<()> {
        p.delete(&self.0)
    }
    fn reader(&mut self) -> &mut File {
        if let Some(attempt) = &self.2 {
            let _ = attempt.send(());
        }
        &mut self.0
    }
    fn writer(&mut self) -> &mut File {
        &mut self.0
    }
}
impl tty::EventedPty for Pty {
    fn next_child_event(&mut self) -> Option<tty::ChildEvent> {
        None
    }

    fn bringup_da1_primed(&self) -> bool {
        self.1
    }
}
impl OnResize for Pty {
    fn on_resize(&mut self, size: WindowSize) {
        use rustix_openpty::rustix::termios::{Winsize, tcsetwinsize};
        let win =
            Winsize { ws_row: size.num_lines, ws_col: size.num_cols, ws_xpixel: 0, ws_ypixel: 0 };
        tcsetwinsize(&self.0, win).unwrap();
    }
}
fn image() -> &'static str {
    "\x1b]1337;File=inline=1;width=1;height=1:iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVQIHWP4z8DwHwAFgAI/ScLttAAAAABJRU5ErkJggg==\x07"
}
fn setup() -> (EventLoop<Pty, Listener>, State, Listener, File) {
    setup_with_primed_da1(false)
}
fn setup_with_primed_da1(primed: bool) -> (EventLoop<Pty, Listener>, State, Listener, File) {
    let pair = rustix_openpty::openpty(None, None).unwrap();
    let mut termios = rustix_openpty::rustix::termios::tcgetattr(&pair.user).unwrap();
    termios.make_raw();
    rustix_openpty::rustix::termios::tcsetattr(
        &pair.user,
        rustix_openpty::rustix::termios::OptionalActions::Now,
        &termios,
    )
    .unwrap();
    let flags = rustix_openpty::rustix::fs::fcntl_getfl(&pair.controller).unwrap();
    rustix_openpty::rustix::fs::fcntl_setfl(
        &pair.controller,
        flags | rustix_openpty::rustix::fs::OFlags::NONBLOCK,
    )
    .unwrap();
    let listener = Listener::default();
    let terminal = Arc::new(FairMutex::new(Term::new(
        Config::default(),
        &TermSize::new(20, 8),
        listener.clone(),
    )));
    let event_loop = EventLoop::new(
        terminal,
        listener.clone(),
        Pty(File::from(pair.controller), primed, None),
        false,
        false,
    )
    .unwrap();
    let mut state = State::default();
    state.stream.resize(WindowSize { num_cols: 20, num_lines: 8, cell_width: 10, cell_height: 20 });
    (event_loop, state, listener, File::from(pair.user))
}
fn read(
    loop_: &mut EventLoop<Pty, Listener>,
    state: &mut State,
    slave: &mut File,
    bytes: &[u8],
) -> usize {
    slave.write_all(bytes).unwrap();
    let mut event = libc::pollfd { fd: loop_.pty.0.as_raw_fd(), events: libc::POLLIN, revents: 0 };
    assert_eq!(unsafe { libc::poll(&mut event, 1, 1000) }, 1);
    let consumed = loop_.pty_read::<io::Sink>(state, &mut [0; 4096], None).unwrap();
    assert_eq!(consumed, bytes.len());
    consumed
}

#[test]
fn output_preserves_wire_bytes_and_reports_the_pending_parser_tail() {
    let (mut controller, mut state, _, mut child) = setup();
    let changes = controller.event_proxy.record_changes();
    let mut read_output = |bytes: &[u8]| {
        read(&mut controller, &mut state, &mut child, bytes);
        let pending = state.stream.sync_bytes_count();
        assert_output(&changes.try_iter().collect::<Vec<_>>(), bytes, pending);
        pending
    };
    assert_eq!(read_output(b"A\x1b[?2026hB"), 1);
    assert_eq!(read_output(b"C"), 2);
    // The parser also buffers an image placement marker absent from the wire.
    assert!(read_output(image().as_bytes()) > 2 + image().len());
    assert_eq!(read_output(b"\x1b[?2026l"), 0);
    assert_eq!(controller.pty_read::<io::Sink>(&mut state, &mut [0; 128], None).unwrap(), 0);
    assert!(matches!(changes.try_recv(), Err(TryRecvError::Empty)));
}

#[cfg(target_os = "linux")]
#[test]
fn pty_hangup_delivers_the_last_read_and_wakes_even_while_the_grid_is_busy() {
    for contended in [false, true] {
        let (mut controller, mut state, listener, mut slave) = setup();
        let term = controller.terminal.clone();
        let guard = contended.then(|| term.lock());
        let final_row = "end 结果".as_bytes();
        slave.write_all(final_row).unwrap();
        let mut ready =
            libc::pollfd { fd: controller.pty.0.as_raw_fd(), events: libc::POLLIN, revents: 0 };
        assert_eq!(unsafe { libc::poll(&mut ready, 1, 1000) }, 1);
        drop(slave); // The master yields its remaining bytes, then EIO on Linux.
        let (attempt, reads) = mpsc::channel();
        controller.pty.2 = Some(attempt);
        let reader = std::thread::spawn(move || {
            let mut recorded = Vec::new();
            let mut buf = [0; 128];
            let error = controller.pty_read(&mut state, &mut buf, Some(&mut recorded)).unwrap_err();
            assert_eq!(error.raw_os_error(), Some(libc::EIO));
            assert_eq!(recorded, final_row);
            // A repeated hangup must neither replay the prefix nor issue a second wake.
            let error = controller.pty_read(&mut state, &mut buf, Some(&mut recorded)).unwrap_err();
            assert_eq!(error.raw_os_error(), Some(libc::EIO));
            assert_eq!(recorded, final_row);
        });
        for _ in 0..2 {
            reads.recv_timeout(Duration::from_secs(2)).unwrap();
        }
        drop(guard);
        reader.join().unwrap();
        let grid = term.lock();
        assert_eq!(grid.grid()[Line(0)][Column(4)].c, '结');
        assert_eq!(grid.grid()[Line(0)][Column(6)].c, '果');
        let events = listener.0.lock().unwrap();
        assert_eq!(events.iter().filter(|e| matches!(e, Event::Wakeup)).count(), 1);
    }
}

#[test]
fn quiet_pty_waits_for_the_grid_instead_of_repeatedly_reading_an_empty_source() {
    for size in [1, 4096] {
        let (mut controller, mut state, listener, mut slave) = setup();
        let term = controller.terminal.clone();
        let guard = term.lock();
        slave.write_all(b"x").unwrap();
        let mut ready =
            libc::pollfd { fd: controller.pty.0.as_raw_fd(), events: libc::POLLIN, revents: 0 };
        assert_eq!(unsafe { libc::poll(&mut ready, 1, 1000) }, 1);
        let (attempt, reads) = mpsc::channel();
        controller.pty.2 = Some(attempt);
        let reader = std::thread::spawn(move || {
            controller.pty_read::<io::Sink>(&mut state, &mut vec![0; size], None).unwrap()
        });
        // A one-byte buffer fills on the first read. The larger buffer gets one
        // additional WouldBlock before parking on the held grid.
        reads.recv_timeout(Duration::from_secs(2)).unwrap();
        if size > 1 {
            reads.recv_timeout(Duration::from_secs(2)).unwrap();
        }
        let extra = reads.recv_timeout(Duration::from_millis(30));
        drop(guard);
        assert_eq!(reader.join().unwrap(), 1);
        assert_eq!(extra, Err(mpsc::RecvTimeoutError::Timeout));
        assert_eq!(term.lock().grid()[Line(0)][Column(0)].c, 'x');
        assert!(listener.0.lock().unwrap().iter().any(|event| matches!(event, Event::Wakeup)));
    }
}

fn observe(graphics: &str, prefix: &str, images: usize, closed: bool) -> usize {
    let (mut loop_, mut state, listener, mut slave) = setup();
    let bytes = format!(
        "{prefix}\x1b[?2026h{}{}",
        graphics.repeat(images),
        if closed { "\x1b[?2026l" } else { "" }
    );
    let wire = read(&mut loop_, &mut state, &mut slave, bytes.as_bytes());
    if prefix.contains('A') {
        assert_eq!(loop_.terminal.lock().grid()[Line(0)][Column(0)].c, 'A');
    }
    let events = listener.0.lock().unwrap();
    let wakes = events.iter().filter(|e| matches!(e, Event::Wakeup)).count();
    let placements = events.iter().filter(|e| matches!(e, Event::InlineImage { .. })).count();
    assert_eq!(wire, bytes.len());
    assert_eq!(placements, if closed { images } else { 0 });
    wakes
}
#[test]
fn only_a_preanswered_host_skips_one_primary_device_attributes_reply() {
    for (primed, expected_replies) in [(true, 1), (false, 2)] {
        let (mut loop_, mut state, listener, mut slave) = setup_with_primed_da1(primed);
        read(&mut loop_, &mut state, &mut slave, b"\x1b[c");
        assert_eq!(
            listener.0.lock().unwrap().iter().filter(|e| matches!(e, Event::PtyWrite(_))).count(),
            expected_replies - 1,
        );
        read(&mut loop_, &mut state, &mut slave, b"\x1b[c");
        let events = listener.0.lock().unwrap();
        let replies: Vec<_> = events
            .iter()
            .filter_map(|event| match event {
                Event::PtyWrite(reply) => Some(reply.as_str()),
                _ => None,
            })
            .collect();
        assert_eq!(replies, vec!["\x1b[?62;4c"; expected_replies]);
    }
}

// Keep previews in separate poll cycles. For child output, CSI 5 n marks the
// end of the update even if the PTY splits it across several reads.
fn wait_for_frame(sender: &EventLoopSender, listener: &Listener, mut awaiting_reply: bool) {
    let deadline = Instant::now() + Duration::from_secs(2);
    loop {
        for event in listener.0.lock().unwrap().drain(..) {
            match event {
                Event::PtyWrite(reply) if reply == "\x1b[0n" => awaiting_reply = false,
                Event::Wakeup if !awaiting_reply => return,
                _ => (),
            }
        }
        if Instant::now() >= deadline {
            let _ = sender.send(Msg::Shutdown);
            panic!("no PTY frame before deadline");
        }
        std::thread::sleep(Duration::from_millis(2));
    }
}

#[test]
fn grid_previews_preserve_alternate_screen_cells_and_scroll_region() {
    let (controller, state, listener, mut child) = setup();
    let original = state.stream.window_size.unwrap();
    let narrow = WindowSize { num_cols: 10, num_lines: 4, ..original };
    let sender = controller.channel();
    let worker = controller.spawn();

    child.write_all(b"\x1b[?1049h\x1b[8;19HS\x1b[1;7r\x1b[5n").unwrap();
    wait_for_frame(&sender, &listener, true);
    sender.send(Msg::ResizeGrid(narrow)).unwrap();
    wait_for_frame(&sender, &listener, false);
    child.write_all(b"\x1b[7;1Hlog\x1bD\x1b[5n").unwrap();
    wait_for_frame(&sender, &listener, true);
    sender.send(Msg::ResizeGrid(original)).unwrap();
    wait_for_frame(&sender, &listener, false);
    sender.send(Msg::Shutdown).unwrap();
    let (mut controller, mut state) = worker.join().unwrap();

    // No full resize or application redraw follows a drag back to the start.
    assert_eq!(controller.terminal.lock().grid()[Line(7)][Column(18)].c, 'S');
    assert_eq!(controller.terminal.lock().grid()[Line(5)][Column(0)].c, 'l');
    read(&mut controller, &mut state, &mut child, b"\x1b[S");
    assert_eq!(controller.terminal.lock().grid()[Line(7)][Column(18)].c, 'S');
}

#[cfg(target_os = "linux")]
#[test]
fn queued_preview_on_slave_hangup_does_not_report_a_resize_failure() {
    let (mut controller, _, listener, child) = setup();
    let (attempt, reads) = mpsc::channel();
    controller.pty.2 = Some(attempt);
    let sender = controller.channel();
    drop(child);
    sender
        .send(Msg::ResizeGrid(WindowSize {
            num_cols: 10,
            num_lines: 4,
            cell_width: 8,
            cell_height: 16,
        }))
        .unwrap();
    let worker = controller.spawn();
    reads.recv_timeout(Duration::from_secs(2)).unwrap();
    let _ = sender.send(Msg::Shutdown);
    let (_, state) = worker.join().unwrap();
    assert!(state.pending_resize.is_none());
    assert!(!listener.0.lock().unwrap().iter().any(|e| matches!(e, Event::PtyFailure(_))));
}

#[test]
fn queued_preview_does_not_replace_a_full_resize_or_change_alternate_coordinates() {
    let (mut controller, state, listener, mut child) = setup();
    let changes = controller.event_proxy.record_changes();
    let original = state.stream.window_size.unwrap();
    let metrics = WindowSize { cell_width: 9, cell_height: 17, ..original };
    let commit = WindowSize { num_cols: 16, num_lines: 6, ..original };
    let preview = WindowSize { num_cols: 10, num_lines: 4, ..original };
    let sender = controller.channel();
    let terminal = Arc::clone(&controller.terminal);
    // Queue everything before the worker starts to exercise one drain.
    sender.send(Msg::CellMetrics(metrics)).unwrap();
    for msg in [Msg::ResizeGrid(original), Msg::Resize(commit), Msg::ResizeGrid(preview)] {
        sender.send(msg).unwrap();
    }
    let worker = controller.spawn();
    let deadline = Instant::now() + Duration::from_secs(2);
    while terminal.lock().columns() != 10 && Instant::now() < deadline {
        std::thread::sleep(Duration::from_millis(2));
    }
    let preview_columns = terminal.lock().columns();
    let child_size = rustix_openpty::rustix::termios::tcgetwinsize(&child).unwrap();
    let wire = b"\x1b[?1049h\x1b[6;15HS\x1b[5n";
    child.write_all(wire).unwrap();
    wait_for_frame(&sender, &listener, true);
    sender.send(Msg::Shutdown).unwrap();
    let (_, state) = worker.join().unwrap();
    let changes: Vec<_> = changes.try_iter().collect();
    let committed = dimensions(commit);
    assert_eq!(
        changes[..4],
        [
            Change::Metrics(dimensions(metrics)),
            Change::Resize(committed, committed),
            Change::Metrics(committed),
            Change::Resize(dimensions(preview), committed),
        ]
    );
    assert_output(&changes[4..], wire, 0);
    assert_eq!(preview_columns, 10);
    assert_eq!((child_size.ws_col, child_size.ws_row), (16, 6));
    assert_eq!(state.stream.window_size.unwrap().num_cols, 16);
    let term = terminal.lock();
    assert_eq!((term.columns(), term.screen_lines()), (16, 6));
    assert_eq!(term.grid()[Line(5)][Column(14)].c, 'S');
}

#[test]
fn alternate_screen_entered_mid_preview_returns_to_last_pty_size() {
    let (controller, state, listener, mut child) = setup();
    let original = state.stream.window_size.unwrap();
    let committed = WindowSize { num_cols: 16, num_lines: 6, ..original };
    let sender = controller.channel();
    let terminal = Arc::clone(&controller.terminal);
    let geometry = || {
        let term = terminal.lock();
        (term.columns(), term.screen_lines())
    };
    let worker = controller.spawn();
    sender.send(Msg::Resize(committed)).unwrap();
    wait_for_frame(&sender, &listener, false);
    sender.send(Msg::ResizeGrid(original)).unwrap();
    wait_for_frame(&sender, &listener, false);
    let primary_preview = geometry();

    child.write_all(b"\x1b[?1049h\x1b[6;15HS\x1b[1;5r\x1b[5n").unwrap();
    wait_for_frame(&sender, &listener, true);
    let first_frame = geometry();
    sender.send(Msg::ResizeGrid(WindowSize { num_cols: 22, ..original })).unwrap();
    wait_for_frame(&sender, &listener, false);
    let restored = geometry();
    child.write_all(b"\x1b[5;1Hlog\x1bD\x1b[5n").unwrap();
    wait_for_frame(&sender, &listener, true);
    let status = terminal.lock().grid()[Line(5)][Column(14)].c;
    let scrolled = terminal.lock().grid()[Line(3)][Column(0)].c;

    sender.send(Msg::Resize(original)).unwrap();
    wait_for_frame(&sender, &listener, false);
    sender.send(Msg::ResizeGrid(committed)).unwrap();
    wait_for_frame(&sender, &listener, false);
    sender.send(Msg::Shutdown).unwrap();
    worker.join().unwrap();
    assert_eq!(primary_preview, (20, 8));
    assert_eq!(first_frame, (16, 6));
    assert_eq!(scrolled, 'l', "the first frame's scroll margin must survive the preview");
    assert_eq!(status, 'S', "the status row must not scroll with the log");
    assert_eq!(restored, (16, 6));
    assert_eq!(geometry(), (20, 8));
}

fn assert_pty_bytes(slave: &mut File, expected: &[u8]) {
    let mut actual = Vec::new();
    let mut chunk = [0; 128];
    while actual.len() < expected.len() {
        let mut poll = libc::pollfd { fd: slave.as_raw_fd(), events: libc::POLLIN, revents: 0 };
        assert_eq!(unsafe { libc::poll(&mut poll, 1, 1000) }, 1);
        let n = slave.read(&mut chunk).unwrap();
        assert!(n > 0);
        actual.extend_from_slice(&chunk[..n]);
    }
    assert_eq!(actual, expected);
}

#[test]
fn relayed_mouse_input_rechecks_generation_and_motion_but_preserves_literals() {
    use crate::event::Notify;

    let (mut controller, mut state, _, mut child) = setup();
    let host = controller.channel();
    let (tx, rx) = mpsc::channel();
    let relay = Notifier(EventLoopSender::relay(tx).unwrap());
    let hover = b"\x1b[<35;12;4M";
    let wheel = b"\x1b[<64;12;4M";
    read(&mut controller, &mut state, &mut child, b"\x1b[?1003h\x1b[?1006h");
    let old = controller.terminal.lock().mouse_input_generation();
    relay.notify_mouse_report(b"\x1b[<65;12;4M".to_vec(), old, 1);
    read(&mut controller, &mut state, &mut child, b"\x1b[?1003l\x1b[?1003h");
    let current = controller.terminal.lock().mouse_input_generation();
    assert_ne!(old, current);
    relay.notify_mouse_motion(hover.to_vec(), current, false);
    relay.notify_mouse_report(wheel.to_vec(), current, 2);
    relay.notify(hover.as_slice());
    relay.notify(b"end".as_slice());

    for guarded in [true, true, true, false, false] {
        let (Msg::Input(bytes), guard) = rx.try_recv().unwrap() else { panic!("expected input") };
        assert_eq!(guard.is_some(), guarded);
        #[cfg(feature = "serde")]
        let guard = serde_json::from_slice(&serde_json::to_vec(&guard).unwrap()).unwrap();
        host.relay_input(bytes.into_owned(), guard).unwrap();
    }
    assert!(matches!(rx.try_recv(), Err(TryRecvError::Empty)));
    controller.drain_recv_channel(&mut state).unwrap();
    read(&mut controller, &mut state, &mut child, b"\x1b[?1002h");
    controller.pty_write(&mut state).unwrap();
    assert!(!state.needs_write());
    assert_pty_bytes(&mut child, &[wheel.as_slice(), wheel, hover, b"end"].concat());
}

#[cfg(feature = "serde")]
#[test]
fn relay_serde_preserves_window_size_and_rejects_zero_mouse_report_length() {
    let size = WindowSize { num_cols: 80, num_lines: 24, cell_width: 9, cell_height: 17 };
    let wire = serde_json::to_vec(&size).unwrap();
    assert_eq!(dimensions(serde_json::from_slice(&wire).unwrap()), dimensions(size));

    let (tx, rx) = mpsc::channel();
    let relay = Notifier(EventLoopSender::relay(tx).unwrap());
    let report = b"\x1b[<64;12;4M";
    relay.notify_mouse_report(report.to_vec(), 7, 2);
    let (_, guard) = rx.try_recv().unwrap();
    let mut json = serde_json::to_value(guard.unwrap()).unwrap();
    assert_eq!(json["report_len"], report.len());
    json["report_len"] = 0.into();
    assert!(serde_json::from_value::<MouseBatch>(json).is_err());
}

#[test]
fn dropped_relay_and_pty_receivers_return_the_original_input() {
    let (tx, rx) = mpsc::channel();
    let relay = EventLoopSender::relay(tx).unwrap();
    drop(rx);
    let (controller, _, _, _child) = setup();
    let host = controller.channel();
    drop(controller);
    for sender in [relay, host] {
        assert!(matches!(
            sender.relay_input(b"key".to_vec(), None),
            Err(EventLoopSendError::Send(mpsc::SendError(Msg::Input(bytes)))) if bytes.as_ref() == b"key"
        ));
    }
}

#[test]
fn ready_output_can_revoke_a_queued_mouse_report_without_delaying_leading_keys() {
    let report = b"\x1b[<35;12;4M";
    for (wire, keep) in [
        (b"normal redraw".as_slice(), true),
        (b"\x1b[?1003l\x1b[?1003h", false),
        (b"\x1b[?1002h", false),
        (b"\x1b[?1006l", false),
    ] {
        let (mut controller, mut state, _, mut slave) = setup();
        read(&mut controller, &mut state, &mut slave, b"\x1b[?1003h\x1b[?1006h");
        let mouse = Notifier(controller.channel());
        let generation = controller.terminal.lock().mouse_input_generation();
        mouse.0.send(Msg::Input(Cow::Borrowed(b"key"))).unwrap();
        mouse.notify_mouse_motion(report.to_vec(), generation, false);
        mouse.0.send(Msg::Input(Cow::Borrowed(report))).unwrap();
        mouse.0.send(Msg::Input(Cow::Borrowed(b"end"))).unwrap();
        controller.drain_recv_channel(&mut state).unwrap();
        // Use a fresh poller: the earlier channel notifications must not
        // substitute for a real readable event from the controller.
        let poll = Poller::new().unwrap();
        let mut events = Events::new();
        let token = PollingEvent::readable(tty::PTY_READ_WRITE_TOKEN);
        // SAFETY: delete the registration before dropping the controller.
        unsafe { poll.add_with_mode(&controller.pty.0, token, PollMode::Level).unwrap() };
        slave.write_all(wire).unwrap();
        assert!(poll.wait(&mut events, Some(Duration::from_secs(2))).unwrap() > 0);
        poll.delete(&controller.pty.0).unwrap();
        assert!(controller.write_ready_prefix(&mut state, &events, false).unwrap());
        assert_pty_bytes(&mut slave, b"key");
        assert_eq!(
            controller.pty_read::<io::Sink>(&mut state, &mut [0; 1024], None).unwrap(),
            wire.len()
        );
        controller.pty_write(&mut state).unwrap();
        let mouse = if keep { report.as_slice() } else { &[] };
        assert_pty_bytes(&mut slave, &[mouse, report, b"end"].concat());
        assert!(!state.needs_write());
    }
}

#[test]
fn queued_mouse_and_resize_in_one_turn_use_the_committed_grid() {
    let (mut controller, mut state, _, mut slave) = setup();
    read(&mut controller, &mut state, &mut slave, b"\x1b[?1003h\x1b[?1006h");
    let generation = controller.terminal.lock().mouse_input_generation();
    let notifier = Notifier(controller.channel());
    notifier.notify_mouse_motion(b"\x1b[<35;19;4M".to_vec(), generation, false);
    notifier
        .0
        .send(Msg::ResizeGrid(WindowSize {
            num_cols: 10,
            num_lines: 8,
            cell_width: 9,
            cell_height: 18,
        }))
        .unwrap();
    notifier.0.send(Msg::Input(Cow::Borrowed(b"only-key"))).unwrap();
    let worker = controller.spawn();
    assert_pty_bytes(&mut slave, b"only-key");
    notifier.0.send(Msg::Shutdown).unwrap();
    let (controller, state) = worker.join().unwrap();
    assert!(!state.needs_write());
    assert_eq!(controller.terminal.lock().columns(), 10);
}

#[test]
fn a_mouse_report_waiting_for_writable_cannot_cross_a_tracking_reset() {
    let (mut controller, mut state, _, mut slave) = setup();
    let mouse = Notifier(controller.channel());
    let report = b"\x1b[<35;12;4M";
    read(&mut controller, &mut state, &mut slave, b"\x1b[?1003h\x1b[?1006h");
    let initial = controller.terminal.lock().mouse_input_generation();
    mouse.notify_mouse_report(report.to_vec(), initial, 1);
    controller.drain_recv_channel(&mut state).unwrap();
    // This is the state a zero-byte/WouldBlock write leaves behind.
    state.ensure_next();
    read(&mut controller, &mut state, &mut slave, b"\x1b[?1003l\x1b[?1003h");
    let next = controller.terminal.lock().mouse_input_generation();
    assert_ne!(initial, next);
    mouse.0.send(Msg::Input(Cow::Borrowed(b"key"))).unwrap();
    mouse.notify_mouse_report(report.to_vec(), initial, 1);
    mouse.notify_mouse_report(report.to_vec(), next, 1);
    // Literal bytes looking like a report must not be filtered.
    mouse.0.send(Msg::Input(Cow::Borrowed(report))).unwrap();
    mouse.0.send(Msg::Input(Cow::Borrowed(b"end"))).unwrap();
    controller.drain_recv_channel(&mut state).unwrap();
    controller.pty_write(&mut state).unwrap();
    assert!(!state.needs_write());
    assert_pty_bytes(&mut slave, &[b"key".as_slice(), report, report, b"end"].concat());
}

#[test]
fn queued_motion_obeys_tracking_downgrades_without_losing_the_button_release() {
    let (mut controller, mut state, _, mut slave) = setup();
    let mouse = Notifier(controller.channel());
    let hover = b"\x1b[<35;12;4M";
    let drag = b"\x1b[<32;12;4M";
    let release = b"\x1b[<0;12;4m";
    for (mode, allow_drag) in [(b"\x1b[?1002h", true), (b"\x1b[?1000h", false)] {
        read(&mut controller, &mut state, &mut slave, b"\x1b[?1003h\x1b[?1006h");
        let initial = controller.terminal.lock().mouse_input_generation();
        mouse.notify_mouse_motion(hover.to_vec(), initial, false);
        mouse.notify_mouse_motion(drag.to_vec(), initial, true);
        mouse.notify_mouse_report(release.to_vec(), initial, 1);
        mouse.0.send(Msg::Input(Cow::Borrowed(hover))).unwrap();
        controller.drain_recv_channel(&mut state).unwrap();
        state.ensure_next();
        read(&mut controller, &mut state, &mut slave, mode);
        assert_eq!(controller.terminal.lock().mouse_input_generation(), initial);
        controller.pty_write(&mut state).unwrap();
        let expected_drag = if allow_drag { drag.as_slice() } else { &[] };
        assert_pty_bytes(&mut slave, &[expected_drag, release, hover].concat());
    }
}

#[test]
fn a_partially_sent_mouse_sequence_is_finished_after_a_reset() {
    let (mut controller, mut state, _, mut slave) = setup();
    let report = b"\x1b[<64;12;4M";
    let mouse = Notifier(controller.channel());
    for accepted in [3, report.len(), report.len() + 2] {
        read(&mut controller, &mut state, &mut slave, b"\x1b[?1003h\x1b[?1006h");
        let initial = controller.terminal.lock().mouse_input_generation();
        mouse.notify_mouse_report(report.to_vec(), initial, 3);
        mouse.0.send(Msg::Input(Cow::Borrowed(b"end"))).unwrap();
        controller.drain_recv_channel(&mut state).unwrap();
        state.ensure_next();
        state.writing.as_mut().unwrap().advance(accepted);
        read(&mut controller, &mut state, &mut slave, b"\x1b[?1003l");
        controller.pty_write(&mut state).unwrap();
        let partial = accepted % report.len();
        let suffix = if partial == 0 { &[][..] } else { &report[partial..] };
        assert_pty_bytes(&mut slave, &[suffix, b"end"].concat());
    }
}

#[test]
fn initial_resize_replies_to_a_quiet_child_waiting_for_cell_size() {
    let (event_loop, _, listener, mut child) = setup();
    let sender = event_loop.channel();
    let thread = event_loop.spawn();
    let wait_for_wakeups = |count| {
        let deadline = Instant::now() + Duration::from_secs(2);
        loop {
            if listener.0.lock().unwrap().iter().filter(|e| matches!(e, Event::Wakeup)).count()
                >= count
            {
                return true;
            }
            if Instant::now() >= deadline {
                return false;
            }
            std::thread::sleep(Duration::from_millis(2));
        }
    };

    // Only the geometry query goes through the PTY. The child emits no more
    // output while it waits, including after the first viewport is committed.
    child.write_all(b"\x1b[16t").unwrap();
    let read_query = wait_for_wakeups(1);
    let size = WindowSize { num_cols: 25, num_lines: 9, cell_width: 9, cell_height: 19 };
    sender.send(Msg::Resize(size)).unwrap();
    let resized = wait_for_wakeups(2);
    sender.send(Msg::Shutdown).unwrap();
    thread.join().unwrap();

    assert!(read_query && resized);
    let events = listener.0.lock().unwrap();
    let replies: Vec<_> = events
        .iter()
        .filter_map(|event| match event {
            Event::PtyWrite(reply) => Some(reply.as_str()),
            _ => None,
        })
        .collect();
    assert_eq!(replies, ["\x1b[6;19;9t"]);
}

#[test]
fn silent_synchronized_frame_expires_even_when_every_poll_is_readable() {
    use std::os::{fd::OwnedFd, unix::net::UnixStream};

    // A half-closed socket stays readable at EOF, so no idle poll is needed
    // to reproduce the starvation. Use the production poller, parser and grid.
    let (mut event_loop, _, _, _slave) = setup();
    let changes = event_loop.event_proxy.record_changes();
    let (controller, mut peer) = UnixStream::pair().unwrap();
    controller.set_nonblocking(true).unwrap();
    event_loop.pty.0 = File::from(OwnedFd::from(controller));
    let sender = event_loop.channel();
    let terminal = Arc::clone(&event_loop.terminal);
    let wire = b"A\x1b[?2026hB";
    peer.write_all(wire).unwrap();
    peer.shutdown(std::net::Shutdown::Write).unwrap();
    let worker = event_loop.spawn();

    let deadline = Instant::now() + SYNC_UPDATE_TIMEOUT + Duration::from_secs(2);
    while Instant::now() < deadline && terminal.lock().grid()[Line(0)][Column(1)].c != 'B' {
        std::thread::sleep(Duration::from_millis(10));
    }
    sender.send(Msg::Shutdown).unwrap();
    let (_, state) = worker.join().unwrap();
    let mut changes: Vec<_> = changes.try_iter().collect();
    assert_eq!(changes.pop(), Some(Change::Flush));
    assert_output(&changes, wire, 1);
    let term = terminal.lock();
    assert_eq!(term.grid()[Line(0)][Column(0)].c, 'A');
    assert_eq!(term.grid()[Line(0)][Column(1)].c, 'B');
    assert_eq!(state.stream.sync_bytes_count(), 0);
    assert!(state.stream.next_sync_timeout().is_none());
}

#[test]
fn committed_prefix_has_actual_wakeup_before_open_image_batch() {
    for graphics in [image(), "\x1bPq~\x1b\\"] {
        assert_eq!(observe(graphics, "A", 1, false), 1);
    }
}
#[test]
fn completed_frame_has_actual_wakeup_before_next_open_image_batch() {
    for graphics in [image(), "\x1bPq~\x1b\\"] {
        assert_eq!(observe(graphics, "\x1b[?2026hA\x1b[?2026l", 1, false), 1, "{graphics:?}");
    }
}
#[test]
fn committed_prefix_refreshes_with_multiple_images() {
    for graphics in [image(), "\x1bPq~\x1b\\"] {
        assert_eq!(observe(graphics, "A", 3, false), 1);
        assert_eq!(observe(graphics, "A", 1, true), 1);
    }
}
#[test]
fn synchronized_image_waits_for_commit_at_every_split() {
    for graphics in [image(), "\x1bPq~\x1b\\"] {
        let bytes = graphics.as_bytes();
        for split in 0..=bytes.len() {
            let (mut loop_, mut state, listener, mut slave) = setup();
            read(&mut loop_, &mut state, &mut slave, b"\x1b[?2026h");
            listener.0.lock().unwrap().clear();
            for part in [&bytes[..split], &bytes[split..]] {
                if !part.is_empty() {
                    read(&mut loop_, &mut state, &mut slave, part);
                }
                assert!(listener.0.lock().unwrap().is_empty(), "split={split}");
            }
            read(&mut loop_, &mut state, &mut slave, b"\x1b[?2026l");
            let events = listener.0.lock().unwrap();
            assert_eq!(events.iter().filter(|e| matches!(e, Event::Wakeup)).count(), 1);
            assert_eq!(events.iter().filter(|e| matches!(e, Event::InlineImage { .. })).count(), 1);
        }
    }
}
#[test]
fn separately_read_prefix_and_final_commit_both_refresh() {
    for graphics in [image(), "\x1bPq~\x1b\\"] {
        let (mut loop_, mut state, listener, mut slave) = setup();
        read(&mut loop_, &mut state, &mut slave, b"A");
        assert_eq!(
            listener.0.lock().unwrap().iter().filter(|e| matches!(e, Event::Wakeup)).count(),
            1
        );
        listener.0.lock().unwrap().clear();
        read(&mut loop_, &mut state, &mut slave, format!("\x1b[?2026h{graphics}").as_bytes());
        listener.0.lock().unwrap().clear();
        read(&mut loop_, &mut state, &mut slave, b"\x1b[?2026l");
        assert_eq!(
            listener.0.lock().unwrap().iter().filter(|e| matches!(e, Event::Wakeup)).count(),
            1
        );
    }
}
