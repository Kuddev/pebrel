//! Input ordering for a local PTY. The parser and writer run on the same worker.
use super::*;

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
            if current.mouse.is_some() && pending_output {
                // Preserve the exact offset and the order of all following keys.
                state.set_current(Some(current));
                return Ok(true);
            }
            if let Some(mouse) = current.mouse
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
                            use std::sync::atomic::{AtomicUsize, Ordering};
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
                        match err.kind() {
                            ErrorKind::Interrupted | ErrorKind::WouldBlock => break 'write_many,
                            _ => return Err(err),
                        }
                    },
                }
            }
        }
        Ok(false)
    }
}
