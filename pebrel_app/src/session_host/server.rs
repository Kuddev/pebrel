//! Headless owner of the PTYs. Connection loss never implies Close.
use std::io::{self, Read, Write};
use std::net::{Shutdown, TcpStream};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, mpsc};
use std::thread;
use std::time::Duration;

use pebrel_terminal::Term;
use pebrel_terminal::event::WindowSize;
use pebrel_terminal::event_loop::{EventLoop, Msg};
use pebrel_terminal::sync::FairMutex;
use pebrel_terminal::term::Config;
use pebrel_terminal::tty::{self, EventedPty as _};

use super::protocol::*;
use super::publisher::{Pane, Publisher, Subscription};
use super::registry::{Registration, Registry, Shared};
use super::transport;

struct Hooks;
impl Drop for Hooks {
    fn drop(&mut self) {
        crate::ai_hook::shutdown();
    }
}

pub(super) fn run() -> io::Result<()> {
    run_at(super::root()?)
}

pub(super) fn run_at(root: std::path::PathBuf) -> io::Result<()> {
    transport::isolate()?;
    tty::setup_env();
    let events = super::hooks::start()?;
    let _hooks = Hooks;
    let server = transport::bind(&root)?;
    let registry = Shared::default();
    let sessions = registry.clone();
    thread::Builder::new().name("session-hooks".into()).spawn(move || {
        for event in events {
            let Some(id) = event.pane else { continue };
            let pane = sessions.lock().unwrap().live(id);
            if let Some(pane) = pane
                && let Ok(bytes) = super::hooks::encode(&event)
            {
                pane.publisher.native_hook(pane.pid, &event, bytes);
            }
        }
    })?;
    let endpoint = server.endpoint();
    let listener = server.listen()?;
    let (tx, rx) = mpsc::sync_channel(32);
    thread::Builder::new().name("session-listener".into()).spawn(move || {
        let mut backoff = Duration::from_millis(10);
        for result in listener.incoming() {
            match result {
                Ok(socket) => {
                    if tx.send(socket).is_err() {
                        break;
                    }
                    backoff = Duration::from_millis(10);
                },
                Err(err) if err.kind() == io::ErrorKind::Interrupted => continue,
                Err(_) => {
                    // A full descriptor table can make every accept fail immediately.
                    // Keep existing PTYs alive without spinning the listener.
                    thread::sleep(backoff);
                    backoff = (backoff * 2).min(Duration::from_secs(1));
                },
            }
        }
    })?;
    // Only the public id crosses the launch pipe, never a key or a command.
    writeln!(io::stdout().lock(), "{}", endpoint.id())?;
    let mut key = 0u64;
    loop {
        let socket = match rx.recv_timeout(Duration::from_secs(10)) {
            Ok(socket) => socket,
            Err(mpsc::RecvTimeoutError::Disconnected) => {
                return Err(io::ErrorKind::BrokenPipe.into());
            },
            Err(mpsc::RecvTimeoutError::Timeout) => {
                let state = registry.lock().unwrap();
                if state.empty() {
                    return Ok(());
                }
                continue;
            },
        };
        key += 1;
        let mut state = registry.lock().unwrap();
        if state.connections >= 256 {
            continue;
        }
        state.connections += 1;
        let sessions = registry.clone();
        let auth = endpoint.clone();
        if thread::Builder::new()
            .name("session-peer".into())
            .spawn(move || {
                if let Ok(socket) = auth.incoming(socket) {
                    let _ = serve(&sessions, key, &socket);
                    let _ = socket.shutdown(Shutdown::Both);
                }
                sessions.lock().unwrap().connections -= 1;
            })
            .is_err()
        {
            state.connections -= 1;
        }
    }
}

fn serve(sessions: &Shared, key: u64, socket: &TcpStream) -> io::Result<()> {
    socket.set_read_timeout(Some(Duration::from_secs(5)))?;
    socket.set_write_timeout(Some(Duration::from_secs(10)))?;
    let request = receive(socket)?;
    let fresh = matches!(request, Request::Create { .. });
    let observe = matches!(request, Request::Attach { observe: true, .. });
    let hooks = fresh || matches!(request, Request::Attach { observe: false, hooks: true, .. });
    let (id, result) = match request {
        Request::List => {
            let (ids, scopes) = sessions.lock().unwrap().list();
            send(socket, &ids)?;
            return send(socket, &scopes);
        },
        Request::Create {
            id,
            identity,
            size,
            directory,
            mut options,
            history,
            keyboard_protocol,
            waking,
        } => {
            if let Some(directory) = directory {
                options.working_directory = Some(directory.into());
            }
            let wake = if waking {
                Some(serde_json::from_slice(&read_block(socket, SNAPSHOT)?)?)
            } else {
                None
            };
            let config = Config {
                scrolling_history: history,
                kitty_keyboard: keyboard_protocol,
                conpty_resize: super::transport::CONPTY,
                ..Default::default()
            };
            (id, create(sessions, id, identity, size, options, config, key, wake))
        },
        Request::Attach { id, identity, .. } => {
            let attachment = Registry::attach(sessions, id, &identity).and_then(|pane| {
                // A new UI can win the runtime lock just before the OS
                // delivers the old connection's EOF. Retry only attachment;
                // never replay a launch or take input from a live controller.
                let deadline = std::time::Instant::now() + Duration::from_millis(600);
                loop {
                    match Subscription::subscribe(pane.clone(), key, observe) {
                        Err(error)
                            if !observe
                                && error.kind() == io::ErrorKind::WouldBlock
                                && std::time::Instant::now() < deadline =>
                        {
                            thread::sleep(Duration::from_millis(20));
                        },
                        result => break result,
                    }
                }
            });
            (id, attachment)
        },
    };
    let mut subscription = match result {
        Ok(subscription) => subscription,
        Err(error) => return send(socket, &Output::Failure(error.to_string())),
    };
    subscription.enable_hooks(hooks);
    socket.set_read_timeout(None)?;
    let reader = socket.try_clone()?;
    let pane = subscription.pane.clone();
    let connected = Arc::new(AtomicBool::new(true));
    let active = connected.clone();
    let registry = sessions.clone();
    thread::Builder::new().name("session-input".into()).spawn(move || {
        let _ = input(&reader, &pane, key, observe, || Registry::close(&registry, id, &pane));
        active.store(false, Ordering::Release);
        Subscription::disconnect(&pane, key);
        let _ = reader.shutdown(Shutdown::Both);
    })?;
    subscription.transmit(socket, fresh, &connected)
}

fn validate(size: WindowSize) -> io::Result<WindowSize> {
    if size.num_cols < 2
        || size.num_lines < 1
        || u32::from(size.num_cols) * u32::from(size.num_lines) > 4_194_304
    {
        return Err(io::ErrorKind::InvalidInput.into());
    }
    Ok(size)
}

fn create(
    sessions: &Shared,
    id: u64,
    identity: String,
    size: WindowSize,
    mut options: tty::Options,
    config: Config,
    key: u64,
    wake: Option<Option<pebrel_terminal::term::grid_content::Scrollback>>,
) -> io::Result<Subscription> {
    validate(size)?;
    let gui_pid = options.env.get(crate::agent_env::PROCESS_ENV).and_then(|pid| pid.parse().ok());
    let registration = Registration::reserve(sessions, id, identity, gui_pid)?;
    super::hooks::apply(&mut options)?;
    let publisher = Publisher::new(size);
    let term = Arc::new(FairMutex::new(Term::new(config, &size, publisher.clone())));
    term.lock().enable_scrollback_compaction();
    let mut pty = if let Some(saved) = wake {
        let pty = tty::new_with_required_directory(&options, size, 0)?;
        if let Some(history) = saved {
            term.lock().seed_scrollback(history);
        }
        pty
    } else {
        tty::new(&options, size, 0)?
    };
    // The reaper is long-lived even after clients disappear. Bound shutdown
    // only when the PTY itself is dropped, never when its controller detaches.
    pty.set_hangup_grace(Duration::from_secs(2));
    let pid = pty
        .child_pid()
        .filter(|pid| *pid != 0)
        .ok_or_else(|| io::Error::other("hosted terminal has no child process ID"))?;
    let mut worker = EventLoop::new(term.clone(), publisher.clone(), pty, true, false)?;
    if let Some(token) = options.env.get(crate::ai_hook::remote::TOKEN_ENV) {
        worker.set_remote_hook_token(token.clone());
    }
    let sender = worker.channel();
    let _ = sender.send(Msg::CellMetrics(size));
    let _ = publisher.input.set(sender.clone());
    let pane = Arc::new(Pane { pid, term, publisher });
    // Register before starting the reader, including for immediate-exit children.
    let mut subscription = Subscription::subscribe(pane.clone(), key, false)?;
    subscription.enable_hooks(true);
    registration.publish(pane);
    let handle = worker.try_spawn()?;
    if let Err(error) = thread::Builder::new().name("session-reaper".into()).spawn(move || {
        // The joined loop owns the OS PTY. Never keep an inert pane visible
        // while the backend waits for a child or tears down ConPTY.
        let retired = handle.join();
        registration.retire();
        drop(retired);
    }) {
        let _ = sender.send(Msg::Shutdown);
        return Err(error);
    }
    Ok(subscription)
}

fn input(
    mut socket: &TcpStream,
    pane: &Pane,
    key: u64,
    observe: bool,
    close: impl FnOnce(),
) -> io::Result<()> {
    if observe {
        let _ = socket.read(&mut [0]);
        return Ok(());
    }
    loop {
        let msg = match receive(socket)? {
            Input::Bytes(mouse) => {
                let bytes = read_block(socket, CHUNK)?;
                if !bytes.is_empty()
                    && !pane.publisher.control(key, |tx| tx.relay_input(bytes, mouse).is_ok())
                {
                    break;
                }
                continue;
            },
            Input::Resize(size) => Msg::Resize(validate(size)?),
            Input::Preview(size) => Msg::ResizeGrid(validate(size)?),
            Input::Metrics(size) => Msg::CellMetrics(validate(size)?),
            Input::Detach => break,
            Input::Close => {
                if pane.publisher.control(key, |tx| tx.send(Msg::Shutdown).is_ok()) {
                    close();
                }
                break;
            },
        };
        if !pane.publisher.control(key, |tx| tx.send(msg).is_ok()) {
            break;
        }
    }
    Ok(())
}
