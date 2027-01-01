//! One terminal's output fan-out. The PTY worker never writes to a socket.
//! Take the subscriber cut while holding the same Term lock as StreamChange.
use std::collections::{HashMap, VecDeque};
use std::io::{self, BufWriter, Write};
use std::net::TcpStream;
use std::sync::{Arc, Condvar, Mutex, OnceLock, mpsc};
use std::time::{Duration, Instant};

use pebrel_terminal::Term;
use pebrel_terminal::event::{Event, EventListener, StreamChange, WindowSize};
use pebrel_terminal::event_loop::{EventLoopSender, Msg};
use pebrel_terminal::sync::FairMutex;

use super::protocol::*;
use crate::ai_hook::lifecycle::HostedAgent;

// A full set of observers must never prevent the desktop from reclaiming
// keyboard ownership after a crash. Include stalled readers in this limit.
const MAX_OBSERVERS: usize = 15;

#[cfg(test)]
mod tests;

pub(super) struct Pane {
    pub(super) pid: u32,
    pub(super) term: Arc<FairMutex<Term<Publisher>>>,
    pub(super) publisher: Publisher,
}

#[derive(Clone)]
pub(super) struct Publisher {
    pub(super) input: Arc<OnceLock<EventLoopSender>>,
    state: Arc<Mutex<State>>,
    checkpoint_ready: Arc<Condvar>,
}

struct Frame(Output, Box<[u8]>);

struct State {
    size: WindowSize,
    title: Option<String>,
    cwd: Option<String>,
    owner: Option<u64>,
    deliver_hooks: bool,
    agent: Option<Box<HostedAgent>>,
    peers: HashMap<u64, Option<mpsc::SyncSender<Arc<Frame>>>>,
    exit_status: Option<i64>,
    tail: VecDeque<u8>,
    sync: usize,
    ended: bool,
}

impl State {
    fn publish(&mut self, event: Output, bytes: &[u8]) {
        if self.peers.is_empty() {
            return;
        }
        let frame = Arc::new(Frame(event, bytes.into()));
        // A lagging reader loses its subscription, not the PTY. The writer
        // rejoins with a fresh atomic checkpoint after draining its queue.
        for slot in self.peers.values_mut() {
            if slot.as_ref().is_some_and(|tx| tx.try_send(frame.clone()).is_err()) {
                *slot = None;
            }
        }
    }
}

impl Publisher {
    pub(super) fn new(size: WindowSize) -> Self {
        let state = State {
            size,
            title: None,
            cwd: None,
            owner: None,
            deliver_hooks: false,
            agent: None,
            exit_status: None,
            peers: HashMap::new(),
            tail: VecDeque::new(),
            sync: 0,
            ended: false,
        };
        Self {
            input: Default::default(),
            state: Arc::new(Mutex::new(state)),
            checkpoint_ready: Default::default(),
        }
    }

    /// Validate the writer generation and post the message under the same lock
    /// as release. A late close from an old peer cannot kill its successor.
    pub(super) fn control(&self, key: u64, post: impl FnOnce(&EventLoopSender) -> bool) -> bool {
        let state = self.state.lock().unwrap();
        !state.ended && state.owner == Some(key) && self.input.get().is_some_and(post)
    }

    pub(super) fn native_hook(
        &self,
        shell: u32,
        event: &crate::ai_hook::AiHookEvent,
        bytes: Vec<u8>,
    ) {
        // Process enumeration belongs to the hook worker, outside both locks.
        let verified = HostedAgent::eligible(event, shell);
        let mut state = self.state.lock().unwrap();
        if verified && !state.agent.get_or_insert_with(Default::default).observe(event) {
            return;
        }
        Self::forward_hook(&state, bytes, false);
    }

    fn hook(&self, bytes: Vec<u8>, remote: bool) {
        Self::forward_hook(&self.state.lock().unwrap(), bytes, remote);
    }

    fn forward_hook(state: &State, bytes: Vec<u8>, remote: bool) {
        if bytes.len() <= CONTROL
            && state.deliver_hooks
            && let Some(key) = state.owner
            && let Some(Some(tx)) = state.peers.get(&key)
        {
            // Never redirect native hook metadata to a read-only observer or
            // replay older lifecycle edges as a side effect of a new snapshot.
            let frame = Frame(Output::Hook { remote }, bytes.into_boxed_slice());
            let _ = tx.try_send(Arc::new(frame));
        }
    }

    pub(super) fn finish(&self) {
        let mut state = self.state.lock().unwrap();
        if !state.ended {
            state.ended = true;
            self.checkpoint_ready.notify_all();
            if let Some(status) = state.exit_status {
                state.publish(Output::ChildExit(status), &[]);
            }
            state.publish(Output::Exit, &[]);
            for slot in state.peers.values_mut() {
                *slot = None;
            }
        }
    }
}

impl EventListener for Publisher {
    fn stream_change(&self, change: StreamChange<'_>) {
        let mut state = self.state.lock().unwrap();
        let record = match change {
            StreamChange::Output(bytes, pending) => {
                // Retain a small parser warm-up suffix plus any uncommitted
                // synchronized frame. Never replay it into the visible grid.
                let limit = CHUNK + pending.min(CONTROL);
                state.tail.extend(bytes);
                let excess = state.tail.len().saturating_sub(limit);
                state.tail.drain(..excess);
                if state.sync > CONTROL && pending <= CONTROL {
                    self.checkpoint_ready.notify_all();
                }
                state.sync = pending;
                return state.publish(Output::Bytes, bytes);
            },
            StreamChange::Resize { grid, pty } => {
                state.size = pty;
                Output::Resize { grid, pty }
            },
            StreamChange::Metrics(size) => {
                state.size.cell_width = size.cell_width;
                state.size.cell_height = size.cell_height;
                Output::Metrics(size)
            },
            StreamChange::Realign(row) => Output::Realign(row),
            StreamChange::Flush => {
                if state.sync > CONTROL {
                    self.checkpoint_ready.notify_all();
                }
                state.sync = 0;
                state.tail.clear();
                Output::Flush
            },
        };
        state.publish(record, &[]);
    }

    fn send_event(&self, event: Event) {
        let reply = match event {
            Event::PtyWrite(text) => text,
            Event::TextAreaSizeRequest(format) => format(self.state.lock().unwrap().size),
            Event::Title(title) => return self.state.lock().unwrap().title = Some(title),
            Event::ResetTitle => return self.state.lock().unwrap().title = None,
            Event::CwdReport(cwd) => return self.state.lock().unwrap().cwd = Some(cwd),
            Event::PtyFailure(reason) => {
                return self.state.lock().unwrap().publish(Output::Failure(reason), &[]);
            },
            Event::ChildExit(status) => {
                let raw = super::transport::encode_status(status);
                return self.state.lock().unwrap().exit_status = Some(raw);
            },
            Event::CommandStart => {
                if let Some(agent) = self.state.lock().unwrap().agent.as_mut() {
                    agent.begin_command();
                }
                return;
            },
            Event::CommandDone { empty_prompt_zone, .. } => {
                if let Some(agent) = self.state.lock().unwrap().agent.as_mut() {
                    agent.end_command(empty_prompt_zone);
                }
                return;
            },
            Event::AiHookEnvelope(bytes) => return self.hook(bytes, true),
            Event::Exit => return self.finish(),
            _ => return,
        };
        if let Some(input) = self.input.get() {
            let _ = input.try_send_reply(Msg::Input(reply.into_bytes().into()));
        }
    }
}

pub(super) struct Subscription {
    pub(super) pane: Arc<Pane>,
    key: u64,
    observe: bool,
    rx: mpsc::Receiver<Arc<Frame>>,
}

impl Subscription {
    pub(super) fn subscribe(pane: Arc<Pane>, key: u64, observe: bool) -> io::Result<Self> {
        let mut state = pane.publisher.state.lock().unwrap();
        let observers = state.peers.len() - usize::from(state.owner.is_some());
        if state.ended
            || (observe && observers >= MAX_OBSERVERS)
            || (!observe && state.owner.is_some())
        {
            return Err(io::Error::new(
                io::ErrorKind::WouldBlock,
                "session unavailable or already controlled",
            ));
        }
        if !observe {
            state.owner = Some(key);
        }
        let (tx, rx) = mpsc::sync_channel(128);
        state.peers.insert(key, Some(tx));
        drop(state);
        Ok(Self { pane, key, observe, rx })
    }

    pub(super) fn enable_hooks(&mut self, enabled: bool) {
        let mut state = self.pane.publisher.state.lock().unwrap();
        if state.owner == Some(self.key) {
            state.deliver_hooks = enabled;
        }
    }

    pub(super) fn disconnect(pane: &Pane, key: u64) {
        let mut state = pane.publisher.state.lock().unwrap();
        if state.owner == Some(key) {
            state.owner = None;
            state.deliver_hooks = false;
        }
        state.peers.remove(&key);
        if state.sync > CONTROL {
            pane.publisher.checkpoint_ready.notify_all();
        }
    }

    fn checkpoint(&mut self, stream: &mut impl Write) -> io::Result<()> {
        let deadline = Instant::now() + Duration::from_secs(5);
        let publisher = &self.pane.publisher;
        let (header, grid, prefix) = loop {
            let term = self.pane.term.lock();
            let mut state = self.pane.publisher.state.lock().unwrap();
            if !state.peers.contains_key(&self.key)
                || (!self.observe && state.owner != Some(self.key))
            {
                return Err(io::ErrorKind::NotConnected.into());
            }
            // VTE can buffer almost 2 MiB before it commits a synchronized
            // redraw. If its opener no longer fits the v1 suffix, wait for
            // the terminator or the PTY's watchdog rather than warm a parser
            // with half a frame. Never hold the terminal lock while waiting.
            if state.sync > CONTROL && !state.ended {
                drop(term);
                let remaining = deadline.saturating_duration_since(Instant::now());
                if remaining.is_zero() {
                    return Err(io::ErrorKind::TimedOut.into());
                }
                drop(publisher.checkpoint_ready.wait_timeout(state, remaining).unwrap());
                continue;
            }
            let (tx, rx) = mpsc::sync_channel(128);
            self.rx = rx;
            if state.ended {
                if let Some(status) = state.exit_status {
                    let _ = tx.try_send(Arc::new(Frame(Output::ChildExit(status), Box::default())));
                }
                let _ = tx.try_send(Arc::new(Frame(Output::Exit, Box::default())));
            } else {
                state.peers.insert(self.key, Some(tx));
            }
            let header = Output::Snapshot {
                size: state.size,
                title: state.title.clone(),
                cwd: state.cwd.clone(),
                agent: if state.owner == Some(self.key) && state.deliver_hooks && !state.ended {
                    state.agent.as_ref().and_then(|agent| agent.checkpoint()).map(Box::new)
                } else {
                    None
                },
            };
            let prefix = if state.sync > CONTROL {
                Vec::new()
            } else {
                state.tail.make_contiguous().to_vec()
            };
            drop(state);
            break (header, term.checkpoint(), prefix);
        };
        let encoded = encode(&grid, SNAPSHOT)?;
        send(&mut *stream, &header)?;
        write_block(&mut *stream, &encoded, SNAPSHOT)?;
        write_block(&mut *stream, &prefix, CHUNK + CONTROL)?;
        stream.flush()
    }

    pub(super) fn transmit(
        &mut self,
        socket: &TcpStream,
        fresh: bool,
        connected: &std::sync::atomic::AtomicBool,
    ) -> io::Result<()> {
        let mut writer = BufWriter::new(socket);
        let (size, hooks) = {
            let state = self.pane.publisher.state.lock().unwrap();
            (state.size, state.owner == Some(self.key) && state.deliver_hooks)
        };
        send(&mut writer, &Output::Ready { pid: self.pane.pid, size, hooks })?;
        writer.flush()?;
        if !fresh {
            self.checkpoint(&mut writer)?;
        }
        loop {
            while let Ok(frame) = self.rx.recv() {
                send(&mut writer, &frame.0)?;
                match frame.0 {
                    Output::Bytes => write_block(&mut writer, &frame.1, CHUNK)?,
                    Output::Hook { .. } => write_block(&mut writer, &frame.1, CONTROL)?,
                    _ => (),
                }
                writer.flush()?;
                if matches!(frame.0, Output::Exit) {
                    return Ok(());
                }
            }
            if !connected.load(std::sync::atomic::Ordering::Acquire) {
                return Ok(());
            }
            self.checkpoint(&mut writer)?;
        }
    }
}

impl Drop for Subscription {
    fn drop(&mut self) {
        Self::disconnect(&self.pane, self.key);
    }
}
