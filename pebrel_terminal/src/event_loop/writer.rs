//! Input ordering for a local PTY. The parser and writer run on the same worker.
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

use super::*;

// Charge for retained buffer capacity, with a floor for queue overhead. A
// flood of four-byte status reports can retain at most 1024 messages per PTY.
const REPLY_BUDGET: usize = 64 * 1024;
const MIN_REPLY_CHARGE: usize = 64;
const ABORT: &[u8] = crate::zmodem::ABORT_SEQUENCE.as_bytes();

#[derive(Default)]
pub(super) struct ReplyBudget {
    bytes: AtomicUsize,
    abort_pending: AtomicBool,
}

pub(super) enum WriteKind {
    Regular(Option<MouseBatch>),
    Reply { pending: Arc<ReplyBudget>, charge: usize },
    ZmodemAbort(Arc<ReplyBudget>),
}

impl WriteKind {
    pub(super) fn mouse(&self) -> Option<MouseBatch> {
        match self {
            Self::Regular(mouse) => *mouse,
            Self::Reply { .. } | Self::ZmodemAbort(_) => None,
        }
    }
}

impl Drop for WriteKind {
    fn drop(&mut self) {
        // The entire allocation stays live across short writes. Release it on
        // completion, failed channel send, or discard at teardown.
        match self {
            Self::Regular(_) => (),
            Self::Reply { pending, charge } => {
                pending.bytes.fetch_sub(*charge, Ordering::Relaxed);
            },
            Self::ZmodemAbort(pending) => pending.abort_pending.store(false, Ordering::Relaxed),
        }
    }
}

impl EventLoopSender {
    /// Post a terminal-generated `Msg::Input` without waiting for PTY space.
    /// Returns false for empty or non-input messages, over-budget replies, or
    /// a duplicate ZMODEM abort while the previous one is still pending.
    /// Ordinary input always uses `send` or `relay_input`, even for identical bytes.
    pub fn try_send_reply(&self, msg: Msg) -> Result<bool, EventLoopSendError> {
        let Msg::Input(bytes) = &msg else {
            return Ok(false);
        };
        if bytes.is_empty() {
            return Ok(false);
        }
        let Destination::Pty(_, pending) = &self.sender else {
            return self.send(msg).map(|()| true);
        };
        // A status flood must not leave rz waiting. Reserve one abort per PTY
        // and retain only its static bytes, regardless of the caller's capacity.
        if bytes.as_ref() == ABORT {
            if pending.abort_pending.swap(true, Ordering::Relaxed) {
                return Ok(false);
            }
            self.enqueue(
                Msg::Input(Cow::Borrowed(ABORT)),
                WriteKind::ZmodemAbort(pending.clone()),
            )?;
            return Ok(true);
        }
        let charge = match bytes {
            Cow::Owned(buf) => buf.capacity(),
            Cow::Borrowed(buf) => buf.len(),
        }
        .max(MIN_REPLY_CHARGE);
        // Reserve before posting. A saturated pane needs only a counter read
        // and skips both the channel and the poller wakeup.
        if pending
            .bytes
            .try_update(Ordering::Relaxed, Ordering::Relaxed, |used| {
                used.checked_add(charge).filter(|&next| next <= REPLY_BUDGET)
            })
            .is_err()
        {
            return Ok(false);
        }
        self.enqueue(msg, WriteKind::Reply { pending: pending.clone(), charge })?;
        Ok(true)
    }
}

impl State {
    // The worker returns its state on a fatal write error. Release the failed
    // replies immediately and preserve any user input with its original offset.
    fn discard_replies(&mut self) {
        self.writing.take_if(|w| !matches!(w.kind, WriteKind::Regular(_)));
        self.write_list.retain(|(_, kind)| matches!(kind, WriteKind::Regular(_)));
    }
}

impl<T, U> EventLoop<T, U>
where
    T: tty::EventedPty + event::OnResize + Send + 'static,
    U: EventListener + Send + 'static,
{
    /// Fresh keys need not wait for output. A mouse report, however, may
    /// already be obsolete in the output or geometry queued in this poll.
    /// Return true only for a deliberate pause, never for writer backpressure.
    pub(super) fn write_ready_prefix(
        &mut self,
        state: &mut State,
        events: &Events,
        waiting_for_writable: bool,
    ) -> io::Result<bool> {
        let mut writable = !waiting_for_writable;
        let mut pending_output = state.pending_resize.is_some();
        for event in events.iter().filter(|event| event.key == tty::PTY_READ_WRITE_TOKEN) {
            if event.is_interrupt() {
                return Ok(false);
            }
            writable |= event.writable;
            pending_output |= event.readable;
        }
        if !writable {
            return Ok(false);
        }
        self.write_queue(state, pending_output)
    }

    pub(super) fn pty_write(&mut self, state: &mut State) -> io::Result<()> {
        self.write_queue(state, false).map(|_| ())
    }

    fn write_queue(&mut self, state: &mut State, pending_output: bool) -> io::Result<bool> {
        state.ensure_next();
        // Never hold the grid lock across I/O or acquire it for key-only input.
        let mut tracking = None;
        'write_many: while let Some(mut current) = state.take_current() {
            let mouse = current.kind.mouse();
            if mouse.is_some() && pending_output {
                // Preserve the exact offset and the order of all following keys.
                state.set_current(Some(current));
                return Ok(true);
            }
            if let Some(mouse) = mouse
                && !mouse.allowed(*tracking.get_or_insert_with(|| {
                    let term = self.terminal.lock();
                    (term.mouse_input_generation(), *term.mode())
                }))
            {
                let width = mouse.report_len.get() as usize;
                let partial = current.written % width;
                if partial == 0 {
                    state.goto_next();
                    continue;
                }
                // Only finish the unit already started, not the rest of a scroll.
                current.source.to_mut().truncate(current.written + (width - partial));
            }
            'write_one: loop {
                match self.pty.writer().write(current.remaining_bytes()) {
                    Ok(0) => {
                        state.set_current(Some(current));
                        break 'write_many;
                    },
                    Ok(n) => {
                        {
                            static WRITES: AtomicUsize = AtomicUsize::new(0);
                            let index = WRITES.fetch_add(1, Ordering::Relaxed);
                            if index < 12 {
                                let shown = &current.remaining_bytes()[..n.min(200)];
                                crate::pty_trace(&format!(
                                    "conin write {index} ({n} bytes): {}",
                                    shown.escape_ascii()
                                ));
                            }
                        }
                        current.advance(n);
                        if current.finished() {
                            state.goto_next();
                            break 'write_one;
                        }
                    },
                    Err(err) => {
                        state.set_current(Some(current));
                        if matches!(err.kind(), ErrorKind::Interrupted | ErrorKind::WouldBlock) {
                            break 'write_many;
                        }
                        state.discard_replies();
                        return Err(err);
                    },
                }
            }
        }
        Ok(false)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::term::{Config, test::TermSize};

    const STATUS: &[u8] = b"\x1b[0n";
    const REPORTS: usize = REPLY_BUDGET / MIN_REPLY_CHARGE;

    #[derive(Clone, Default)]
    struct Replies(Arc<OnceLock<EventLoopSender>>);

    impl EventListener for Replies {
        fn send_event(&self, event: Event) {
            if let Event::PtyWrite(text) = event {
                self.0.get().unwrap().try_send_reply(Msg::Input(text.into_bytes().into())).unwrap();
            }
        }
    }

    #[derive(Default)]
    struct TestPty {
        output: io::Cursor<Vec<u8>>,
        written: Vec<u8>,
        writable: usize,
        blocked: Option<ErrorKind>,
    }

    impl Write for TestPty {
        fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
            if self.writable == 0
                && let Some(kind) = self.blocked
            {
                return Err(kind.into());
            }
            let n = bytes.len().min(self.writable);
            self.written.extend_from_slice(&bytes[..n]);
            self.writable -= n;
            Ok(n)
        }

        fn flush(&mut self) -> io::Result<()> {
            Ok(())
        }
    }

    impl tty::EventedReadWrite for TestPty {
        type Reader = io::Cursor<Vec<u8>>;
        type Writer = Self;

        unsafe fn register(
            &mut self,
            _: &Arc<Poller>,
            _: PollingEvent,
            _: PollMode,
        ) -> io::Result<()> {
            unreachable!()
        }

        fn reregister(&mut self, _: &Arc<Poller>, _: PollingEvent, _: PollMode) -> io::Result<()> {
            unreachable!()
        }

        fn deregister(&mut self, _: &Arc<Poller>) -> io::Result<()> {
            unreachable!()
        }

        fn reader(&mut self) -> &mut Self::Reader {
            &mut self.output
        }

        fn writer(&mut self) -> &mut Self {
            self
        }
    }

    impl tty::EventedPty for TestPty {
        fn next_child_event(&mut self) -> Option<tty::ChildEvent> {
            None
        }
    }

    impl event::OnResize for TestPty {
        fn on_resize(&mut self, _: WindowSize) {}
    }

    fn setup() -> EventLoop<TestPty, Replies> {
        let listener = Replies::default();
        let term = Term::new(Config::default(), &TermSize::new(20, 8), listener.clone());
        let worker = EventLoop::new(
            Arc::new(FairMutex::new(term)),
            listener.clone(),
            TestPty::default(),
            false,
            false,
        )
        .unwrap();
        assert!(listener.0.set(worker.channel()).is_ok());
        worker
    }

    fn flood(worker: &mut EventLoop<TestPty, Replies>, state: &mut State) {
        let queries = b"\x1b[5n".repeat(REPORTS * 2);
        let len = queries.len();
        worker.pty.output = io::Cursor::new(queries);
        // Split queries across reads, including while the writer is blocked.
        assert_eq!(worker.pty_read::<io::Sink>(state, &mut [0; 511], None).unwrap(), len);
    }

    #[test]
    fn blocked_status_replies_share_one_limit_from_channel_through_partial_write() {
        let mut worker = setup();
        let mut state = State::default();
        let sender = worker.channel();
        let other = sender.clone();
        sender.send(Msg::Input(Cow::Borrowed(b"a"))).unwrap();
        flood(&mut worker, &mut state);
        assert!(!sender.try_send_reply(Msg::Input(Cow::Borrowed(STATUS))).unwrap());
        worker.drain_recv_channel(&mut state).unwrap();
        assert_eq!(state.write_list.len(), 1 + REPORTS);
        worker.pty.writable = 3;
        worker.pty.blocked = Some(ErrorKind::WouldBlock);
        worker.pty_write(&mut state).unwrap();
        assert_eq!(worker.pty.written, b"a\x1b[");

        // Both local and relayed input may be byte-for-byte identical to a reply.
        sender.send(Msg::Input(Cow::Borrowed(STATUS))).unwrap();
        other.relay_input(STATUS.to_vec(), None).unwrap();
        other.relay_input(b"end".to_vec(), None).unwrap();
        for blocked in [None, Some(ErrorKind::Interrupted), Some(ErrorKind::WouldBlock)] {
            flood(&mut worker, &mut state);
            worker.drain_recv_channel(&mut state).unwrap();
            worker.pty.blocked = blocked;
            worker.pty_write(&mut state).unwrap();
            assert_eq!(state.writing.as_ref().unwrap().remaining_bytes(), b"0n");
            assert_eq!(state.write_list.len(), REPORTS - 1 + 3);
            assert!(!other.try_send_reply(Msg::Input(Cow::Borrowed(STATUS))).unwrap());
        }

        // Finishing just the first reply opens exactly one slot.
        worker.pty.writable = 2;
        worker.pty_write(&mut state).unwrap();
        assert!(other.try_send_reply(Msg::Input(Cow::Borrowed(b"next"))).unwrap());
        assert!(!sender.try_send_reply(Msg::Input(Cow::Borrowed(STATUS))).unwrap());
        worker.drain_recv_channel(&mut state).unwrap();
        worker.pty.writable = usize::MAX;
        worker.pty_write(&mut state).unwrap();
        let mut expected = vec![b'a'];
        expected.extend(STATUS.repeat(REPORTS + 2));
        expected.extend_from_slice(b"endnext");
        assert_eq!(worker.pty.written, expected);
        assert!(!state.needs_write());
        assert_eq!(worker.reply_budget.bytes.load(Ordering::Relaxed), 0);
    }

    #[test]
    fn saturated_replies_reserve_one_zmodem_abort_until_its_last_byte() {
        let mut worker = setup();
        let mut state = State::default();
        let sender = worker.channel();
        let full = vec![b'x'; REPLY_BUDGET];
        let abort = || Msg::Input(Cow::Borrowed(ABORT));
        assert!(sender.try_send_reply(Msg::Input(full.clone().into())).unwrap());
        let mut lookalike = ABORT.to_vec();
        lookalike[0] ^= 1;
        assert!(!sender.try_send_reply(Msg::Input(lookalike.into())).unwrap());

        // Identical user input neither occupies the slot nor gets coalesced.
        sender.relay_input(ABORT.to_vec(), None).unwrap();
        worker.pty.output = io::Cursor::new(b"**\x18B0100000023be50".to_vec());
        worker.pty_read::<io::Sink>(&mut state, &mut [0; 64], None).unwrap();
        assert!(!sender.try_send_reply(abort()).unwrap());
        sender.send(abort()).unwrap();
        worker.drain_recv_channel(&mut state).unwrap();
        assert_eq!(state.write_list.len(), 4);
        worker.pty.writable = REPLY_BUDGET + 2 * ABORT.len() - 1;
        worker.pty.blocked = Some(ErrorKind::WouldBlock);
        worker.pty_write(&mut state).unwrap();
        assert_eq!(state.writing.as_ref().unwrap().remaining_bytes(), &ABORT[ABORT.len() - 1..]);
        assert!(!worker.channel().try_send_reply(abort()).unwrap());
        assert!(sender.try_send_reply(Msg::Input(full.clone().into())).unwrap());
        assert!(!sender.try_send_reply(Msg::Input(Cow::Borrowed(STATUS))).unwrap());

        worker.pty.writable = 1;
        worker.pty_write(&mut state).unwrap();
        let mut oversized = Vec::with_capacity(REPLY_BUDGET + 1);
        oversized.extend_from_slice(ABORT);
        assert!(sender.try_send_reply(Msg::Input(oversized.into())).unwrap());
        worker.drain_recv_channel(&mut state).unwrap();
        assert!(matches!(state.write_list.back(), Some((Cow::Borrowed(_), _))));
        worker.pty.writable = usize::MAX;
        worker.pty_write(&mut state).unwrap();
        assert_eq!(
            worker.pty.written,
            [full.as_slice(), ABORT, ABORT, ABORT, &full, ABORT].concat()
        );
        assert!(!state.needs_write());
    }

    #[test]
    fn fatal_write_releases_replies_and_keeps_user_input_at_its_original_offset() {
        for (user_first, reply) in [(false, STATUS), (true, STATUS), (false, ABORT), (true, ABORT)]
        {
            let mut worker = setup();
            let mut state = State::default();
            let sender = worker.channel();
            if user_first {
                sender.relay_input(reply.to_vec(), None).unwrap();
            }
            assert!(sender.try_send_reply(Msg::Input(Cow::Borrowed(reply))).unwrap());
            sender.relay_input(b"key".to_vec(), None).unwrap();
            assert!(sender.try_send_reply(Msg::Input(Cow::Borrowed(STATUS))).unwrap());
            worker.drain_recv_channel(&mut state).unwrap();
            worker.pty.writable = 2;
            worker.pty.blocked = Some(ErrorKind::BrokenPipe);
            assert_eq!(worker.pty_write(&mut state).unwrap_err().kind(), ErrorKind::BrokenPipe);
            assert_eq!(worker.reply_budget.bytes.load(Ordering::Relaxed), 0);
            assert!(!worker.reply_budget.abort_pending.load(Ordering::Relaxed));

            let full = vec![b'x'; REPLY_BUDGET];
            assert!(sender.try_send_reply(Msg::Input(full.clone().into())).unwrap());
            worker.drain_recv_channel(&mut state).unwrap();
            worker.pty.writable = usize::MAX;
            worker.pty_write(&mut state).unwrap();
            let prefix = if user_first { reply } else { &reply[..2] };
            assert_eq!(worker.pty.written, [prefix, b"key", &full].concat());
            assert_eq!(worker.reply_budget.bytes.load(Ordering::Relaxed), 0);
        }
    }

    #[test]
    fn reply_capacity_is_per_pty_and_released_on_discard_and_send_failure() {
        let mut worker = setup();
        let sender = worker.channel();
        let pending = worker.reply_budget.clone();
        let mut large = Vec::with_capacity(REPLY_BUDGET + 1);
        large.extend_from_slice(STATUS);
        assert!(!sender.try_send_reply(Msg::Input(large.into())).unwrap());
        assert!(!sender.try_send_reply(Msg::Input(Cow::Borrowed(b""))).unwrap());
        assert!(worker.rx.peek().is_none());
        let full = || Msg::Input(vec![0; REPLY_BUDGET].into());
        assert!(sender.try_send_reply(full()).unwrap());
        assert!(!worker.channel().try_send_reply(Msg::Input(Cow::Borrowed(STATUS))).unwrap());
        let independent = setup();
        assert!(independent.channel().try_send_reply(full()).unwrap());
        assert!(independent.channel().try_send_reply(Msg::Input(Cow::Borrowed(ABORT))).unwrap());
        let mut state = State::default();
        worker.drain_recv_channel(&mut state).unwrap();
        // A single remaining byte still pins the whole allocation.
        worker.pty.writable = REPLY_BUDGET - 1;
        worker.pty_write(&mut state).unwrap();
        assert_eq!(state.writing.as_ref().unwrap().remaining_bytes(), &[0]);
        assert!(!sender.try_send_reply(Msg::Input(Cow::Borrowed(STATUS))).unwrap());
        drop(state);
        assert_eq!(pending.bytes.load(Ordering::Relaxed), 0);
        assert!(sender.try_send_reply(full()).unwrap());
        assert!(sender.try_send_reply(Msg::Input(Cow::Borrowed(ABORT))).unwrap());
        assert!(worker.rx.peek().is_some());
        drop(worker);
        assert_eq!(pending.bytes.load(Ordering::Relaxed), 0);
        assert!(!pending.abort_pending.load(Ordering::Relaxed));
        let error = sender.try_send_reply(full()).unwrap_err();
        assert!(matches!(error, EventLoopSendError::Send(_)));
        assert_eq!(pending.bytes.load(Ordering::Relaxed), 0);
        let error = sender.try_send_reply(Msg::Input(Cow::Borrowed(ABORT))).unwrap_err();
        assert!(matches!(error, EventLoopSendError::Send(_)));
        assert!(!pending.abort_pending.load(Ordering::Relaxed));
    }

    #[test]
    fn standalone_and_relay_keep_their_input_and_mouse_protocol() {
        let (standalone, rx) = EventLoopSender::standalone().unwrap();
        let large = vec![b'x'; REPLY_BUDGET + 1];
        for reply in [large.as_slice(), ABORT, ABORT] {
            assert!(standalone.try_send_reply(Msg::Input(reply.to_vec().into())).unwrap());
            assert!(matches!(rx.try_recv(), Ok(Msg::Input(bytes)) if bytes.as_ref() == reply));
        }

        let (tx, rx) = mpsc::channel();
        let relay = EventLoopSender::relay(tx).unwrap();
        for reply in [STATUS, ABORT, ABORT] {
            assert!(relay.try_send_reply(Msg::Input(Cow::Borrowed(reply))).unwrap());
            assert!(
                matches!(rx.try_recv(), Ok((Msg::Input(bytes), None)) if bytes.as_ref() == reply)
            );
        }
        Notifier(relay).notify_mouse_report(STATUS.to_vec(), 42, 1);
        let (Msg::Input(bytes), Some(guard)) = rx.try_recv().unwrap() else {
            panic!("mouse negotiation was lost");
        };
        assert_eq!(bytes.as_ref(), STATUS);
        assert_eq!(guard.generation, 42);
        assert_eq!(guard.report_len.get() as usize, STATUS.len());
    }
}
