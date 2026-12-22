//! Coalesce repaint/status invalidations; retain every hook and shell edge.

use std::pin::Pin;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::task::{Context, Poll};

use futures::{Stream, channel::mpsc};
use pebrel_terminal::event::Event;

#[derive(Clone)]
pub(super) struct EventSender {
    sender: mpsc::UnboundedSender<Event>,
    pending: Arc<Pending>,
    pub(super) native_prompt: NativePromptState,
}

#[derive(Default)]
struct Pending {
    wake: AtomicBool,
    status: AtomicBool,
    mouse: AtomicBool,
    blink: AtomicBool,
}

impl Pending {
    // Only notifications whose consumers read the latest state can share a queue slot.
    fn flag(&self, event: &Event) -> Option<&AtomicBool> {
        match event {
            Event::Wakeup => Some(&self.wake),
            Event::ProgramStatusChanged => Some(&self.status),
            Event::MouseCursorDirty => Some(&self.mouse),
            Event::CursorBlinkingChange => Some(&self.blink),
            _ => None,
        }
    }
}

#[derive(Clone, Default)]
pub(super) struct NativePromptState(Arc<Mutex<NativePrompt>>);

/// PTY 接收与用户输入共用的边界；队列消费只唤醒视图，不重新给旧标记盖章。
#[derive(Clone, Copy, Default)]
pub(super) struct NativePrompt {
    pub seen: bool,
    pub input_epoch: u64,
    pub pending: bool,
}

pub(super) struct EventReceiver {
    receiver: mpsc::UnboundedReceiver<Event>,
    pending: Arc<Pending>,
}

pub(super) fn channel() -> (EventSender, EventReceiver) {
    let (sender, receiver) = mpsc::unbounded();
    let pending = Arc::<Pending>::default();
    (
        EventSender {
            sender,
            pending: pending.clone(),
            native_prompt: NativePromptState::default(),
        },
        EventReceiver { receiver, pending },
    )
}

/// Editing a native input line does not invalidate a prompt already received from
/// the PTY. Submission and unknown control sequences remain conservative.
pub(super) fn preserves_native_prompt(mut bytes: &[u8]) -> bool {
    let editing_control = |value| {
        matches!(
            value,
            1 | 2 | 5 | 6 | 8 | 9 | 11 | 12 | 14 | 16 | 18 | 21 | 23 | 25 | 27 | 31 | 127
        )
    };
    while let Some((&byte, rest)) = bytes.split_first() {
        if let Some(paste) = bytes.strip_prefix(b"\x1b[200~") {
            let Some(end) = paste.windows(6).position(|part| part == b"\x1b[201~") else {
                return false;
            };
            // A complete single-line paste edits the existing native buffer.
            // Controls, embedded sentinels and incomplete packets stay conservative.
            if paste[..end].iter().any(u8::is_ascii_control) {
                return false;
            }
            bytes = &paste[end + 6..];
            continue;
        }
        if byte != 0x1b {
            if byte.is_ascii_control() && (byte == 27 || !editing_control(u16::from(byte))) {
                return false;
            }
            bytes = rest;
            continue;
        }
        // Application cursor mode sends the same navigation keys as SS3.
        // Other SS3 sequences (including F1–F4) are not editor navigation.
        if let [b'O', b'A'..=b'D' | b'F' | b'H', tail @ ..] = rest {
            bytes = tail;
            continue;
        }
        let Some(sequence) = bytes.strip_prefix(b"\x1b[") else { return false };
        let Some(end) = sequence.iter().position(|byte| (0x40..=0x7e).contains(byte)) else {
            return false;
        };
        let parameters = &sequence[..end];
        match sequence[end] {
            b'A'..=b'D' | b'H' | b'F' | b'Z' if parameters.is_empty() => {},
            // The xterm horizontal cursor variants include zsh's Option
            // arrows for word movement. Only admit the modifiers we encode.
            b'C' | b'D' if matches!(parameters, [b'1', b';', b'2'..=b'8']) => {},
            b'~' if matches!(parameters, b"1" | b"2" | b"3" | b"4" | b"5" | b"6") => {},
            // Ctrl+Shift+F11 is the managed PSReadLine Paste edit. Its legacy
            // VT encoding must preserve the prompt like its Win32 key record.
            b'~' if parameters == b"23;6" => {},
            b'_' => {
                let Ok(parameters) = std::str::from_utf8(parameters) else { return false };
                let mut fields = parameters.split(';');
                let mut values = [0u16; 6];
                for value in &mut values {
                    let Some(parsed) = fields.next().and_then(|field| field.parse().ok()) else {
                        return false;
                    };
                    *value = parsed;
                }
                if fields.next().is_some() || values[3] > 1 {
                    return false;
                }
                // Vk;Sc;Uc;Kd;Cs;Rc: Enter is a boundary even if Uc is zero.
                if values[0] == 13
                    || (values[2] < 32 && values[2] != 0 && !editing_control(values[2]))
                {
                    return false;
                }
            },
            _ => return false,
        }
        bytes = &sequence[end + 1..];
    }
    true
}

impl NativePromptState {
    pub(super) fn snapshot(&self) -> NativePrompt {
        *self.0.lock().unwrap()
    }

    pub(super) fn observe_input(&self, input_epoch: u64, preserves_prompt: bool) {
        let mut prompt = self.0.lock().unwrap();
        prompt.input_epoch = input_epoch;
        prompt.pending &= preserves_prompt;
    }

    pub(super) fn consume_native_prompt(&self) {
        self.0.lock().unwrap().pending = false;
    }

    pub(super) fn observe_prompt(&self) {
        let mut prompt = self.0.lock().unwrap();
        prompt.seen = true;
        prompt.pending = true;
    }
}

impl EventSender {
    pub(super) fn send(&self, event: Event) {
        if matches!(&event, Event::UserVar { name, value }
            if name == "pebrel_cmd_prompt" && value == "1")
        {
            self.native_prompt.observe_prompt();
        }
        let pending = self.pending.flag(&event);
        if pending.is_some_and(|flag| flag.swap(true, Ordering::AcqRel)) {
            return;
        }
        if self.sender.unbounded_send(event).is_err()
            && let Some(flag) = pending
        {
            flag.store(false, Ordering::Release);
        }
    }
}

impl EventReceiver {
    fn acknowledge(&self, event: &Event) {
        if let Some(flag) = self.pending.flag(event) {
            // Clear before processing: output arriving during UI work must
            // still enqueue a subsequent repaint, even on an inactive tab.
            flag.store(false, Ordering::Release);
        }
    }

    pub(super) fn try_recv(&mut self) -> Result<Event, mpsc::TryRecvError> {
        let event = self.receiver.try_recv()?;
        self.acknowledge(&event);
        Ok(event)
    }
}

impl Stream for EventReceiver {
    type Item = Event;
    fn poll_next(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<Option<Event>> {
        let result = Pin::new(&mut self.receiver).poll_next(cx);
        if let Poll::Ready(Some(event)) = &result {
            self.acknowledge(event);
        }
        result
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cursor_navigation_preserves_the_prompt_in_both_cursor_modes() {
        for bytes in [
            b"\x1b[D\x1b[C".as_slice(),
            b"\x1bOD\x1bOC",
            b"\x1bOA\x1bOB\x1bOH\x1bOF",
            b"\x1b[1;3D\x1b[1;3C",
            b"text\x1b[1;5D",
            b"\t\x1b[Z",
        ] {
            assert!(preserves_native_prompt(bytes), "{bytes:?}");
        }
        for bytes in [
            b"\x1bOD\r".as_slice(),
            b"\x1b[1;3C\x03",
            b"\x1bO",
            b"\x1bOP",
            b"\x1b[1;9D",
            b"\x1b[27u",
            b"\x1b[1Z",
            b"\x1b[Z\r",
        ] {
            assert!(!preserves_native_prompt(bytes), "{bytes:?}");
        }
    }

    #[test]
    fn single_line_bracketed_paste_and_native_undo_preserve_the_prompt() {
        for input in ["\x1b[200~echo 中文\x1b[201~", "\x1b[200~\x1b[201~", "\x1f"] {
            assert!(preserves_native_prompt(input.as_bytes()), "{input:?}");
        }
        for input in [
            "\x1b[200~echo\nnext\x1b[201~",
            "\x1b[200~echo\rnext\x1b[201~",
            "\x1b[200~echo\x03\x1b[201~",
            "\x1b[200~echo\x7f\x1b[201~",
            "\x1b[200~echo",
            "\x1b[201~",
            "\x1b[200~\x1b[200~echo\x1b[201~\x1b[201~",
            "\x1b[200~echo\x1b[201~\r",
        ] {
            assert!(!preserves_native_prompt(input.as_bytes()), "{input:?}");
        }
    }

    #[test]
    fn cursor_flood_keeps_one_of_each_invalidation_and_every_ordered_edge() {
        use futures::{FutureExt as _, StreamExt as _};

        let (sender, mut receiver) = channel();
        let other = sender.clone();
        sender.send(Event::CommandStart);
        for i in 0..10_000 {
            sender.send(Event::CursorBlinkingChange);
            other.send(Event::MouseCursorDirty);
            if i == 5_000 {
                other.send(Event::AiHookEnvelope(b"done".to_vec()));
            }
        }
        sender.send(Event::PtyWrite("first".into()));
        sender.send(Event::PtyWrite("second".into()));
        assert!(matches!(receiver.try_recv().unwrap(), Event::CommandStart));
        assert!(matches!(
            receiver.next().now_or_never().unwrap().unwrap(),
            Event::CursorBlinkingChange
        ));
        // The blink slot is free, but mouse is still pending.
        other.send(Event::CursorBlinkingChange);
        sender.send(Event::MouseCursorDirty);
        assert!(matches!(receiver.try_recv().unwrap(), Event::MouseCursorDirty));
        sender.send(Event::MouseCursorDirty);
        other.send(Event::Exit);
        assert!(
            matches!(receiver.try_recv().unwrap(), Event::AiHookEnvelope(data) if data == b"done")
        );
        for expected in ["first", "second"] {
            assert!(
                matches!(receiver.try_recv().unwrap(), Event::PtyWrite(data) if data == expected)
            );
        }
        assert!(matches!(receiver.try_recv().unwrap(), Event::CursorBlinkingChange));
        assert!(matches!(receiver.try_recv().unwrap(), Event::MouseCursorDirty));
        assert!(matches!(receiver.try_recv().unwrap(), Event::Exit));
        assert!(receiver.try_recv().is_err());
    }

    #[test]
    fn program_status_flood_coalesces_snapshots_without_losing_hook_edges() {
        let (sender, mut receiver) = channel();
        for _ in 0..10_000 {
            sender.send(Event::ProgramStatusChanged);
        }
        sender.send(Event::CommandStart);
        sender.send(Event::AiHookEnvelope(b"done".to_vec()));
        assert!(matches!(receiver.try_recv().unwrap(), Event::ProgramStatusChanged));
        assert!(matches!(receiver.try_recv().unwrap(), Event::CommandStart));
        assert!(matches!(receiver.try_recv().unwrap(), Event::AiHookEnvelope(_)));
        assert!(receiver.try_recv().is_err());
        sender.send(Event::ProgramStatusChanged);
        assert!(matches!(receiver.try_recv().unwrap(), Event::ProgramStatusChanged));
    }

    #[test]
    fn line_editor_controls_keep_the_prompt_but_submissions_and_interrupts_end_it() {
        let prompt = NativePromptState::default();
        prompt.observe_prompt();
        for (epoch, bytes) in
            [b"\x15".as_slice(), b"\x17", b"\x1b[85;22;21;1;8;1_"].into_iter().enumerate()
        {
            assert!(preserves_native_prompt(bytes));
            prompt.observe_input(epoch as u64, preserves_native_prompt(bytes));
            assert!(prompt.snapshot().pending);
        }
        for bytes in [b"\r".as_slice(), b"\x03", b"\x1b[13;28;0;1;0;1_"] {
            assert!(!preserves_native_prompt(bytes));
        }
        prompt.observe_input(5, preserves_native_prompt(b"\r"));
        assert!(!prompt.snapshot().pending);
    }

    #[test]
    fn eighty_sessions_keep_all_agent_edges_through_a_repaint_flood() {
        let mut sessions: Vec<_> = (0..80).map(|_| channel()).collect();
        for (id, (sender, _)) in sessions.iter().enumerate() {
            sender.send(Event::CommandStart);
            for _ in 0..1000 {
                sender.send(Event::Wakeup);
            }
            sender.send(Event::AiHookEnvelope(format!("working:{id}").into_bytes()));
            sender.send(Event::AiHookEnvelope(format!("attention:{id}").into_bytes()));
            sender.send(Event::AiHookEnvelope(format!("done:{id}").into_bytes()));
            sender.send(Event::CommandDone { exit_code: Some(0), empty_prompt_zone: false });
        }
        for (id, (sender, receiver)) in sessions.iter_mut().enumerate() {
            assert!(matches!(receiver.try_recv().unwrap(), Event::CommandStart));
            assert!(matches!(receiver.try_recv().unwrap(), Event::Wakeup));
            for edge in ["working", "attention", "done"] {
                let Event::AiHookEnvelope(bytes) = receiver.try_recv().unwrap() else {
                    panic!("lost agent edge")
                };
                assert_eq!(bytes, format!("{edge}:{id}").into_bytes());
            }
            assert!(matches!(
                receiver.try_recv().unwrap(),
                Event::CommandDone { exit_code: Some(0), empty_prompt_zone: false }
            ));
            assert!(receiver.try_recv().is_err());
            sender.send(Event::Wakeup);
            assert!(matches!(receiver.try_recv().unwrap(), Event::Wakeup));
        }
    }

    #[test]
    fn sender_clones_share_wakeup_state_but_retain_exit() {
        let (sender, mut receiver) = channel();
        sender.send(Event::Wakeup);
        sender.clone().send(Event::Wakeup);
        sender.send(Event::Exit);
        assert!(matches!(receiver.try_recv().unwrap(), Event::Wakeup));
        assert!(matches!(receiver.try_recv().unwrap(), Event::Exit));
        assert!(receiver.try_recv().is_err());
    }
}
