//! UI-side stream projection. No socket or process waits on the GPUI thread.
use std::io::{self, BufReader, BufWriter, Write};
use std::net::{Shutdown, TcpStream};
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{Arc, Condvar, Mutex, mpsc};
use std::thread;
use std::time::Duration;

use pebrel_terminal::Term;
use pebrel_terminal::event::{Event, EventListener, VoidListener, WindowSize};
use pebrel_terminal::event_loop::{
    EventLoopSendError, EventLoopSender, MouseBatch, Msg, Notifier, StreamProcessor,
};
use pebrel_terminal::sync::FairMutex;
use pebrel_terminal::term::Config;
use pebrel_terminal::tty;

use super::protocol::*;
use super::{DIRECTORY, UPDATING};

#[cfg(test)]
mod tests;

static WRITERS: (Mutex<usize>, Condvar) = (Mutex::new(0), Condvar::new());
struct Writer;
impl Drop for Writer {
    fn drop(&mut self) {
        *WRITERS.0.lock().unwrap() -= 1;
        WRITERS.1.notify_all();
    }
}

// Called only after GPUI has returned; give explicit closes a chance to leave
// the process. On crash or timeout a missing frame always means detach.
pub(crate) fn drain() {
    let _ =
        WRITERS.1.wait_timeout_while(WRITERS.0.lock().unwrap(), Duration::from_secs(2), |n| *n > 0);
}

enum Outgoing {
    Message(Msg, Option<MouseBatch>),
    End(Input),
    Disconnected,
}

/// The UI owns the sole strong sender. The reader can wake an idle keyboard
/// worker after EOF, but cannot keep it alive when the last view disappears.
struct Pending {
    sender: std::sync::Weak<mpsc::Sender<Outgoing>>,
    closed: Arc<AtomicBool>,
    rx: mpsc::Receiver<Outgoing>,
}

impl Pending {
    fn channel() -> io::Result<(Notifier, Self)> {
        let (tx, rx) = mpsc::channel();
        let tx = Arc::new(tx);
        let closed = Arc::new(AtomicBool::new(false));
        let pending = Self { sender: Arc::downgrade(&tx), closed: closed.clone(), rx };
        let sender = EventLoopSender::relay_with(move |msg, guard| {
            let outgoing = if matches!(msg, Msg::Shutdown) {
                // Record intent now: an unrelated update starting before this
                // message is dequeued must not turn a previous close into detach.
                closed.store(true, Ordering::Release);
                Outgoing::End(if UPDATING.load(Ordering::Acquire) {
                    Input::Detach
                } else {
                    Input::Close
                })
            } else if closed.load(Ordering::Acquire) {
                return Err(EventLoopSendError::Send(mpsc::SendError(msg)));
            } else {
                Outgoing::Message(msg, guard)
            };
            tx.send(outgoing).map_err(|e| {
                let failed = match e.0 {
                    Outgoing::Message(msg, _) => msg,
                    _ => Msg::Shutdown,
                };
                EventLoopSendError::Send(mpsc::SendError(failed))
            })
        })?;
        Ok((Notifier(sender), pending))
    }

    fn cancelled(&self) -> bool {
        self.closed.load(Ordering::Acquire) || self.sender.strong_count() == 0
    }
}

/// One readiness publication for the lifetime of this connection. The mirror
/// installs both the grid and any verified lifecycle before releasing the PID.
#[derive(Default)]
pub(crate) struct Attachment {
    pub(crate) pid: AtomicU32,
    pub(crate) agent: std::sync::OnceLock<Box<crate::ai_hook::lifecycle::AgentCheckpoint>>,
}

pub(crate) fn connect<T: EventListener + Send + 'static>(
    size: WindowSize,
    mut options: tty::Options,
    config: &Config,
    term: Arc<FairMutex<Term<T>>>,
    proxy: T,
    attachment: Arc<Attachment>,
    wake: Option<Option<pebrel_terminal::term::grid_content::Scrollback>>,
) -> io::Result<Notifier> {
    let id = options
        .env
        .get(crate::ai_hook::PANE_ENV)
        .and_then(|v| v.parse().ok())
        .ok_or_else(|| io::Error::from(io::ErrorKind::InvalidInput))?;
    let (notifier, pending) = Pending::channel()?;
    let directory = DIRECTORY.get().unwrap();
    let survivor = directory.survivors.lock().unwrap().get(&id).cloned();
    let token = options.env.get(crate::ai_hook::remote::TOKEN_ENV).cloned();
    let request = if let Some((_, identity)) = &survivor {
        let _ = notifier.0.send(Msg::Resize(size));
        Request::Attach { id, identity: identity.clone(), observe: false, hooks: true }
    } else {
        let identity = crate::ai_hook::remote::new_token()?;
        directory.identities.lock().unwrap().insert(id, identity.clone());
        Request::Create {
            id,
            identity,
            waking: wake.is_some(),
            size,
            // JSON paths reject non-Unicode directories. OsString's native
            // encoding preserves them across this same-OS process boundary.
            directory: options.working_directory.take().map(Into::into),
            options,
            history: config.scrolling_history,
            keyboard_protocol: config.kitty_keyboard,
        }
    };
    *WRITERS.0.lock().unwrap() += 1;
    let writer = Writer;
    thread::Builder::new().name("session-mirror".into()).spawn(move || {
        let result = (|| {
            let attaching = survivor.is_some();
            if !attaching && pending.cancelled() {
                return Ok(());
            }
            let socket = match survivor {
                Some((endpoint, _)) => endpoint.connect()?,
                None => super::new_connection()?,
            };
            socket.set_write_timeout(Some(Duration::from_secs(10)))?;
            // Launch and authentication may have taken several seconds. A
            // cancelled Create has not crossed the transport boundary yet.
            if !attaching && pending.cancelled() {
                return Ok(());
            }
            send(&socket, &request)?;
            if let Some(history) = wake {
                let encoded = encode(&history, SNAPSHOT)?;
                write_block(&socket, &encoded, SNAPSHOT)?;
            }
            drop(request);
            let wake_writer = pending.sender;
            let start = || {
                let input = socket.try_clone()?;
                thread::Builder::new().name("session-keyboard".into()).spawn(move || {
                    let _writer = writer;
                    let _ = transmit(&input, pending.rx);
                    let _ = input.shutdown(Shutdown::Both);
                })?;
                directory.survivors.lock().unwrap().remove(&id);
                Ok(())
            };
            let result = mirror(
                &socket,
                &term,
                &proxy,
                &attachment,
                token,
                Some(id),
                attaching,
                start,
                || Ok(true),
            );
            let _ = socket.shutdown(Shutdown::Both);
            if let Some(tx) = wake_writer.upgrade() {
                let _ = tx.send(Outgoing::Disconnected);
            }
            result
        })();
        if result.is_ok() {
            directory.identities.lock().unwrap().remove(&id);
        }
        if let Err(error) = result {
            proxy.send_event(Event::PtyFailure(error.to_string()));
        }
        proxy.send_event(Event::Exit);
    })?;
    Ok(notifier)
}

fn transmit(socket: &TcpStream, rx: mpsc::Receiver<Outgoing>) -> io::Result<()> {
    let mut out = BufWriter::new(socket);
    for item in rx {
        let (msg, guard) = match item {
            Outgoing::Message(msg, guard) => (msg, guard),
            Outgoing::Disconnected => return Ok(()),
            Outgoing::End(action) => {
                send(&mut out, &action)?;
                return out.flush();
            },
        };
        let payload = match msg {
            Msg::Shutdown => unreachable!("shutdown intent is resolved by the sender"),
            Msg::Input(bytes) => {
                for part in bytes.chunks(CHUNK) {
                    send(&mut out, &Input::Bytes(guard))?;
                    write_block(&mut out, part, CHUNK)?;
                }
                out.flush()?;
                continue;
            },
            Msg::Resize(size) => Input::Resize(size),
            Msg::ResizeGrid(size) => Input::Preview(size),
            Msg::CellMetrics(size) => Input::Metrics(size),
        };
        send(&mut out, &payload)?;
        out.flush()?;
    }
    Ok(())
}

pub(super) fn mirror<T: EventListener>(
    socket: &TcpStream,
    term: &FairMutex<Term<T>>,
    proxy: &T,
    attachment: &Attachment,
    mut token: Option<String>,
    controller: Option<u64>,
    attaching: bool,
    start: impl FnOnce() -> io::Result<()>,
    mut changed: impl FnMut() -> io::Result<bool>,
) -> io::Result<()> {
    let mut input = BufReader::new(socket);
    let mut parser = StreamProcessor::default();
    socket.set_read_timeout(Some(Duration::from_secs(15)))?;
    // Ready only reserves the PTY. For attachment the first checkpoint is
    // part of the handshake: no input, no PID publication and no removal from
    // the recovery directory until the mirror can actually render it.
    let (shell, size, hooks) = match receive(&mut input)? {
        Output::Ready { pid, size, hooks } if pid != 0 => (pid, size, hooks),
        Output::Failure(reason) => return Err(io::Error::other(reason)),
        _ => return Err(io::ErrorKind::InvalidData.into()),
    };
    if hooks {
        token = None;
    } else if let Some(token) = &token {
        parser.set_remote_hook_token(token.clone());
    }
    parser.resize(size);
    let ready = || -> io::Result<()> {
        socket.set_read_timeout(None)?;
        start()?;
        attachment.pid.store(shell, Ordering::Release);
        Ok(())
    };
    let mut pending = Some(ready);
    if !attaching {
        pending.take().unwrap()()?;
        proxy.send_event(Event::Wakeup);
    }
    loop {
        let output = receive(&mut input)?;
        if pending.is_some() && !matches!(output, Output::Snapshot { .. } | Output::Failure(_)) {
            return Err(io::ErrorKind::InvalidData.into());
        }
        match output {
            Output::Hook { remote } => {
                let pane = controller.ok_or(io::ErrorKind::PermissionDenied)?;
                let bytes = read_block(&mut input, CONTROL)?;
                if remote {
                    proxy.send_event(Event::AiHookEnvelope(bytes));
                } else if let Ok(event) = super::hooks::decode(&bytes, pane) {
                    super::notifications::enqueue(event);
                }
                continue;
            },
            Output::Ready { .. } => return Err(io::ErrorKind::InvalidData.into()),
            Output::Snapshot { size, title, cwd, agent } => {
                let grid = read_block(&mut input, SNAPSHOT)?;
                let snapshot = serde_json::from_slice(&grid)?;
                let prefix = read_block(&mut input, CHUNK + CONTROL)?;
                // Warm the incremental UTF-8/VT parser without exposing old
                // clipboard, query, bell, hook or command events to the UI.
                parser = StreamProcessor::default();
                parser.resize(size);
                let config = Config { scrolling_history: 0, ..Default::default() };
                let mut scratch = Term::new(config, &size, VoidListener);
                parser.feed(&mut scratch, &VoidListener, &prefix);
                if let Some(token) = &token {
                    parser.set_remote_hook_token(token.clone());
                }
                Term::restore_shared_checkpoint(term, snapshot)?;
                if let Some(ready) = pending.take() {
                    // Only the first valid handoff can hydrate a new view. A
                    // later overflow checkpoint must not overwrite live input.
                    if hooks
                        && let (Some(pane), Some(agent)) = (controller, agent)
                        && agent.live_in(pane, shell)
                    {
                        let _ = attachment.agent.set(agent);
                    }
                    ready()?;
                }
                if let Some(title) = title {
                    proxy.send_event(Event::Title(title));
                }
                if let Some(cwd) = cwd {
                    proxy.send_event(Event::CwdReport(cwd));
                }
            },
            Output::Bytes => {
                let bytes = read_block(&mut input, CHUNK)?;
                let consumed = parser.feed(&mut *term.lock(), proxy, &bytes);
                if parser.sync_bytes_count() >= consumed {
                    continue;
                }
            },
            Output::Resize { grid, pty } => term.lock().resize_with_pty(grid, pty),
            Output::Metrics(size) => {
                parser.resize(size);
                continue;
            },
            Output::Realign(row) => term.lock().conpty_realign(row),
            Output::Flush => parser.stop_sync(&mut *term.lock()),
            Output::ChildExit(code) => {
                proxy.send_event(Event::ChildExit(super::transport::status(code)));
                continue;
            },
            Output::Failure(reason) => return Err(io::Error::other(reason)),
            Output::Exit => return Ok(()),
        }
        proxy.send_event(Event::Wakeup);
        if !changed()? {
            return Ok(());
        }
    }
}
