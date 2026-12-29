//! UI-side stream projection. No socket or process waits on the GPUI thread.
use std::io::{self, BufReader, BufWriter, Write};
use std::net::{Shutdown, TcpStream};
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Arc, Condvar, Mutex, mpsc};
use std::thread;
use std::time::Duration;

use pebrel_terminal::Term;
use pebrel_terminal::event::{Event, EventListener, VoidListener, WindowSize};
use pebrel_terminal::event_loop::{EventLoopSender, MouseBatch, Msg, Notifier, StreamProcessor};
use pebrel_terminal::sync::FairMutex;
use pebrel_terminal::term::Config;
use pebrel_terminal::tty;

use super::protocol::*;
use super::{DIRECTORY, UPDATING};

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

pub(crate) fn connect<T: EventListener + Send + 'static>(
    size: WindowSize,
    mut options: tty::Options,
    config: &Config,
    term: Arc<FairMutex<Term<T>>>,
    proxy: T,
    pid: Arc<AtomicU32>,
    wake: Option<Option<pebrel_terminal::term::grid_content::Scrollback>>,
) -> io::Result<Notifier> {
    let id = options
        .env
        .get(crate::ai_hook::PANE_ENV)
        .and_then(|v| v.parse().ok())
        .ok_or_else(|| io::Error::from(io::ErrorKind::InvalidInput))?;
    let (tx, rx) = mpsc::channel();
    let notifier = Notifier(EventLoopSender::relay(tx)?);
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
            let socket = match survivor {
                Some((endpoint, _)) => endpoint.connect()?,
                None => super::new_connection()?,
            };
            socket.set_write_timeout(Some(Duration::from_secs(10)))?;
            send(&socket, &request)?;
            if let Some(history) = wake {
                let encoded = serde_json::to_vec(&history)?;
                write_block(&socket, &encoded, SNAPSHOT)?;
            }
            drop(request);
            let input = socket.try_clone()?;
            thread::Builder::new().name("session-keyboard".into()).spawn(move || {
                let _writer = writer;
                let _ = transmit(&input, rx);
                let _ = input.shutdown(Shutdown::Both);
            })?;
            let result = mirror(&socket, &term, &proxy, &pid, token, Some(id), || Ok(true));
            let _ = socket.shutdown(Shutdown::Both);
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

fn transmit(socket: &TcpStream, rx: mpsc::Receiver<(Msg, Option<MouseBatch>)>) -> io::Result<()> {
    let mut out = BufWriter::new(socket);
    for (msg, guard) in rx {
        let payload = match msg {
            Msg::Shutdown => {
                let action =
                    if UPDATING.load(Ordering::Acquire) { Input::Detach } else { Input::Close };
                send(&mut out, &action)?;
                return out.flush();
            },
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
    pid: &AtomicU32,
    mut token: Option<String>,
    controller: Option<u64>,
    mut changed: impl FnMut() -> io::Result<bool>,
) -> io::Result<()> {
    let mut input = BufReader::new(socket);
    let mut parser = StreamProcessor::default();
    socket.set_read_timeout(Some(Duration::from_secs(15)))?;
    loop {
        match receive(&mut input)? {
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
            Output::Ready { pid: shell, size, hooks } => {
                if hooks {
                    // Only the host can authenticate a surviving guest. Never
                    // also parse the raw OSC token into a second event.
                    token = None;
                } else if let Some(token) = &token {
                    parser.set_remote_hook_token(token.clone());
                }
                socket.set_read_timeout(None)?;
                if let Some(id) = controller {
                    DIRECTORY.get().unwrap().survivors.lock().unwrap().remove(&id);
                }
                pid.store(shell, Ordering::Release);
                parser.resize(size);
                proxy.send_event(Event::Wakeup);
                continue;
            },
            Output::Snapshot { size, title, cwd } => {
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
                term.lock().restore_checkpoint(snapshot)?;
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
