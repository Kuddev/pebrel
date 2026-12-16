//! Windows named-pipe transport. Supplies kernel process identity to parsed events.
//!
//! Keeps multiple overlapped listening pipe instances armed at all times and
//! decouples pipe I/O from envelope parsing (`parse_envelope` / process-tree
//! lookup) so simultaneous multi-session startup bursts never hit `ERROR_PIPE_BUSY`.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, OnceLock, mpsc};
use std::time::{Duration, Instant};

use windows_sys::Win32::Foundation::{
    CloseHandle, ERROR_BROKEN_PIPE, ERROR_IO_PENDING, ERROR_MORE_DATA, ERROR_NO_DATA,
    ERROR_PIPE_CONNECTED, GetLastError, HANDLE, INVALID_HANDLE_VALUE, WAIT_OBJECT_0, WAIT_TIMEOUT,
};
use windows_sys::Win32::Storage::FileSystem::{
    FILE_FLAG_OVERLAPPED, PIPE_ACCESS_INBOUND, ReadFile,
};
use windows_sys::Win32::System::IO::{CancelIoEx, GetOverlappedResult, OVERLAPPED};
use windows_sys::Win32::System::Pipes::{
    ConnectNamedPipe, CreateNamedPipeW, DisconnectNamedPipe, GetNamedPipeClientProcessId,
    PIPE_READMODE_BYTE, PIPE_TYPE_BYTE, PIPE_UNLIMITED_INSTANCES, PIPE_WAIT,
};
use windows_sys::Win32::System::Threading::{
    CreateEventW, INFINITE, ResetEvent, SetEvent, WaitForMultipleObjects,
};

use super::local::helper_path;
mod security;
use crate::ai_hook::{
    AiHookEvent, HOOK_EXE_ENV, LEGACY_HOOK_EXE_ENV, LEGACY_PIPE_ENV, PIPE_ENV, parse_envelope,
};
#[cfg(feature = "legacy-shell")]
use crate::event::{Event, EventType};
#[cfg(feature = "legacy-shell")]
use winit::event_loop::EventLoopProxy;

const LISTEN_INSTANCES: usize = 8;
const MAX_CONCURRENT_READERS: usize = 24;
const RAW_QUEUE_CAPACITY: usize = 256;
const MAX_MESSAGE_BYTES: usize = 1 << 20;
const READ_TIMEOUT: Duration = Duration::from_secs(1);

struct StopSignal {
    handle: usize,
    stopped: AtomicBool,
}

impl StopSignal {
    fn new() -> Option<Self> {
        // SAFETY: manual-reset, initially unsignaled anonymous event.
        let handle = unsafe { CreateEventW(std::ptr::null(), 1, 0, std::ptr::null()) };
        (!handle.is_null())
            .then_some(Self { handle: handle as usize, stopped: AtomicBool::new(false) })
    }

    fn handle(&self) -> HANDLE {
        self.handle as HANDLE
    }

    fn signal(&self) {
        self.stopped.store(true, Ordering::Release);
        // SAFETY: `self.handle` stays a valid event handle until `Drop`.
        unsafe {
            SetEvent(self.handle());
        }
    }

    fn is_stopped(&self) -> bool {
        self.stopped.load(Ordering::Acquire)
    }
}

impl Drop for StopSignal {
    fn drop(&mut self) {
        // SAFETY: sole owner of the Win32 event handle.
        unsafe {
            CloseHandle(self.handle());
        }
    }
}

struct Server {
    stop: Arc<StopSignal>,
    accept_thread: Option<std::thread::JoinHandle<()>>,
    parser_thread: Option<std::thread::JoinHandle<()>>,
}

impl Drop for Server {
    fn drop(&mut self) {
        self.stop.signal();
        if let Some(handle) = self.accept_thread.take() {
            let _ = handle.join();
        }
        if let Some(handle) = self.parser_thread.take() {
            let _ = handle.join();
        }
    }
}

static SERVER: OnceLock<Mutex<Option<Server>>> = OnceLock::new();

/// Create the per-instance pipe, export its name to future children, and
/// start the accept loop. Must run before the first PTY spawns.
#[cfg(feature = "legacy-shell")]
pub fn spawn_server(proxy: EventLoopProxy<Event>) {
    spawn_pipe_server(move |event| {
        proxy.send_event(Event::new(EventType::AiHook(event), None)).is_ok()
    });
}

/// GPUI owns a different event loop, but hook parsing and pipe ownership
/// stay identical. The workspace drains this channel on its foreground
/// executor and routes events by the same stable pane id contract.
pub fn spawn_gpui_server() -> mpsc::Receiver<AiHookEvent> {
    let (tx, rx) = mpsc::channel();
    spawn_pipe_server(move |event| tx.send(event).is_ok());
    rx
}

pub(super) fn shutdown() {
    if let Some(server) = SERVER.get() {
        let owned = server.lock().unwrap_or_else(|e| e.into_inner()).take();
        drop(owned);
    }
}

fn spawn_pipe_server(sink: impl Fn(AiHookEvent) -> bool + Send + 'static) {
    let name = format!(r"\\.\pipe\pebrel-notify-{}", std::process::id());
    // SAFETY: single-threaded startup; no other thread reads the env yet.
    unsafe {
        std::env::set_var(PIPE_ENV, &name);
        std::env::set_var(LEGACY_PIPE_ENV, &name);
    };
    // Export nebula-hook.exe's path for the opencode plugin (best-effort:
    // if the helper isn't found, the plugin simply no-ops like anywhere
    // outside Nebula). Forward slashes: the path is interpolated into
    // Bun's `$` shell inside the plugin, matching `helper_command`.
    if let Some(helper) = helper_path() {
        let p = helper.display().to_string().replace('\\', "/");
        unsafe {
            std::env::set_var(HOOK_EXE_ENV, &p);
            std::env::set_var(LEGACY_HOOK_EXE_ENV, &p);
        };
    }
    match start_server(&name, move |message| dispatch_raw(&message, &sink)) {
        Some(server) => {
            *SERVER.get_or_init(|| Mutex::new(None)).lock().unwrap_or_else(|e| e.into_inner()) =
                Some(server);
        },
        None => log::warn!("ai_hook: failed to spawn pipe server"),
    }
}

fn dispatch_raw(message: &RawHookMessage, sink: &impl Fn(AiHookEvent) -> bool) -> bool {
    let Some(mut event) = parse_envelope(&message.bytes) else {
        return true;
    };
    event.client_pid = message.owner.client_pid;
    event.agent_pid = message.owner.agent_pid;
    log::debug!("ai_hook: {event:?}");
    sink(event)
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct ClientOwner {
    client_pid: Option<u32>,
    agent_pid: Option<u32>,
}

struct RawHookMessage {
    bytes: Vec<u8>,
    owner: ClientOwner,
}

fn start_server(
    name: &str,
    handler: impl Fn(RawHookMessage) -> bool + Send + 'static,
) -> Option<Server> {
    start_server_with_resolver(
        name,
        |pid| crate::process_tree::nearest_agent_ancestor_live(pid).map(|(agent, _)| agent),
        handler,
    )
}

fn start_server_with_resolver(
    name: &str,
    resolve_agent: impl Fn(u32) -> Option<u32> + Send + 'static,
    handler: impl Fn(RawHookMessage) -> bool + Send + 'static,
) -> Option<Server> {
    let stop = Arc::new(StopSignal::new()?);
    let (raw_tx, raw_rx) = mpsc::sync_channel::<RawHookMessage>(RAW_QUEUE_CAPACITY);

    let wide: Vec<u16> = name.encode_utf16().chain(Some(0)).collect();
    // Arm the initial listening pool synchronously so callers can connect
    // immediately once `start_server` returns.
    let mut listeners = Vec::with_capacity(LISTEN_INSTANCES);
    let mut preconnected = Vec::new();
    for _ in 0..LISTEN_INSTANCES {
        match PipeHandle::arm_listener(&wide, &resolve_agent)? {
            ArmOutcome::Pending(slot) => listeners.push(slot),
            ArmOutcome::Connected(connected) => preconnected.push(connected),
        }
    }

    let parser_stop = Arc::clone(&stop);
    let parser_thread = std::thread::Builder::new()
        .name("pebrel-ai-parse".into())
        .spawn(move || {
            while !parser_stop.is_stopped() {
                let Ok(message) = raw_rx.recv() else {
                    break;
                };
                if parser_stop.is_stopped() {
                    break;
                }
                if !handler(message) {
                    parser_stop.signal();
                    break;
                }
            }
        })
        .ok()?;

    let accept_stop = Arc::clone(&stop);
    let accept_thread = std::thread::Builder::new()
        .name("pebrel-ai-pipe".into())
        .spawn(move || {
            serve_overlapped(wide, listeners, preconnected, accept_stop, raw_tx, resolve_agent);
        })
        .ok()?;

    Some(Server { stop, accept_thread: Some(accept_thread), parser_thread: Some(parser_thread) })
}

struct PipeHandle {
    pipe: HANDLE,
    event: HANDLE,
    overlapped: Box<OVERLAPPED>,
    io_pending: bool,
    connected: bool,
}

// SAFETY: handles are owned exclusively and only transferred across thread spawn.
unsafe impl Send for PipeHandle {}

enum ArmOutcome {
    Pending(PipeHandle),
    Connected((PipeHandle, ClientOwner)),
}

impl PipeHandle {
    fn arm_listener(
        wide: &[u16],
        resolve_agent: &impl Fn(u32) -> Option<u32>,
    ) -> Option<ArmOutcome> {
        let security_descriptor = security::pipe_security_descriptor();
        let security_attrs =
            security_descriptor.as_ref().map(security::PipeSecurityDescriptor::as_attributes);
        let security_ptr =
            security_attrs.as_ref().map_or(std::ptr::null(), |attrs| attrs as *const _);
        // SAFETY: `wide` is NUL-terminated; `security_descriptor` and `security_attrs`
        // outlive the `CreateNamedPipeW` call.
        let pipe = unsafe {
            CreateNamedPipeW(
                wide.as_ptr(),
                PIPE_ACCESS_INBOUND | FILE_FLAG_OVERLAPPED,
                PIPE_TYPE_BYTE | PIPE_READMODE_BYTE | PIPE_WAIT,
                PIPE_UNLIMITED_INSTANCES,
                0,
                64 * 1024,
                0,
                security_ptr,
            )
        };
        if pipe == INVALID_HANDLE_VALUE {
            log::warn!("ai_hook: CreateNamedPipeW failed; error={}", unsafe { GetLastError() });
            return None;
        }
        // SAFETY: manual-reset, initially unsignaled anonymous event.
        let event = unsafe { CreateEventW(std::ptr::null(), 1, 0, std::ptr::null()) };
        if event.is_null() {
            unsafe { CloseHandle(pipe) };
            return None;
        }
        let mut handle = Self {
            pipe,
            event,
            overlapped: Box::new(unsafe { std::mem::zeroed() }),
            io_pending: false,
            connected: false,
        };
        handle.overlapped.hEvent = event;
        // SAFETY: `pipe` and heap-pinned `overlapped` stay valid until completion/cancel in `Drop`.
        let ok = unsafe { ConnectNamedPipe(handle.pipe, &mut *handle.overlapped) };
        let err = if ok == 0 { unsafe { GetLastError() } } else { 0 };
        if ok != 0 || err == ERROR_PIPE_CONNECTED || err == ERROR_NO_DATA {
            handle.connected = true;
            let owner = handle.client_owner(resolve_agent);
            Some(ArmOutcome::Connected((handle, owner)))
        } else if err == ERROR_IO_PENDING {
            handle.io_pending = true;
            Some(ArmOutcome::Pending(handle))
        } else {
            log::warn!("ai_hook: ConnectNamedPipe failed; error={err}");
            None
        }
    }

    fn complete_connect(
        mut self,
        resolve_agent: &impl Fn(u32) -> Option<u32>,
    ) -> Option<(Self, ClientOwner)> {
        let mut transferred = 0u32;
        // SAFETY: `self.event` signaled for this pending connect.
        let ok = unsafe { GetOverlappedResult(self.pipe, &*self.overlapped, &mut transferred, 0) };
        self.io_pending = false;
        if ok == 0 {
            let err = unsafe { GetLastError() };
            if err != ERROR_PIPE_CONNECTED && err != ERROR_NO_DATA {
                log::warn!("ai_hook: GetOverlappedResult(connect) failed; error={err}");
                return None;
            }
        }
        self.connected = true;
        let owner = self.client_owner(resolve_agent);
        Some((self, owner))
    }

    fn client_owner(&self, resolve_agent: &impl Fn(u32) -> Option<u32>) -> ClientOwner {
        let mut pid = 0u32;
        // SAFETY: `self.pipe` is a live connected pipe handle.
        let client_pid = (unsafe { GetNamedPipeClientProcessId(self.pipe, &mut pid) } != 0
            && pid != 0)
            .then_some(pid);
        // Capture the nearest AI CLI ancestor on connect while the short-lived
        // write-only helper is still observable, before queuing behind parser I/O.
        let agent_pid = client_pid.and_then(resolve_agent);
        ClientOwner { client_pid, agent_pid }
    }

    fn reset_overlapped(&mut self) {
        // SAFETY: no I/O is pending when resetting the manual event and OVERLAPPED frame.
        unsafe {
            ResetEvent(self.event);
            *self.overlapped = std::mem::zeroed();
        }
        self.overlapped.hEvent = self.event;
    }
}

impl Drop for PipeHandle {
    fn drop(&mut self) {
        if self.io_pending {
            // SAFETY: cancel and wait so the kernel releases `overlapped`/buffers before free.
            unsafe {
                CancelIoEx(self.pipe, &mut *self.overlapped);
                let mut transferred = 0u32;
                GetOverlappedResult(self.pipe, &*self.overlapped, &mut transferred, 1);
            }
            self.io_pending = false;
        }
        unsafe {
            if self.connected {
                DisconnectNamedPipe(self.pipe);
            }
            CloseHandle(self.pipe);
            CloseHandle(self.event);
        }
    }
}

enum ReadStep {
    Pending,
    Finished(RawHookMessage),
    Discarded,
}

struct ReadingSlot {
    handle: PipeHandle,
    chunk: Box<[u8; 4096]>,
    buf: Vec<u8>,
    owner: ClientOwner,
    deadline: Instant,
}

impl ReadingSlot {
    fn finish(&mut self) -> ReadStep {
        ReadStep::Finished(RawHookMessage {
            bytes: std::mem::take(&mut self.buf),
            owner: self.owner,
        })
    }

    fn pump_read(&mut self) -> ReadStep {
        loop {
            self.handle.reset_overlapped();
            // SAFETY: `pipe`, `chunk`, and `overlapped` are heap-pinned; pass null for
            // `lpNumberOfBytesRead` with `FILE_FLAG_OVERLAPPED` and query via `GetOverlappedResult`.
            let ok = unsafe {
                ReadFile(
                    self.handle.pipe,
                    self.chunk.as_mut_ptr(),
                    self.chunk.len() as u32,
                    std::ptr::null_mut(),
                    &mut *self.handle.overlapped,
                )
            };
            if ok == 0 {
                match unsafe { GetLastError() } {
                    ERROR_IO_PENDING => {
                        self.handle.io_pending = true;
                        return ReadStep::Pending;
                    },
                    ERROR_BROKEN_PIPE => return self.finish(),
                    ERROR_MORE_DATA => {},
                    _ => return ReadStep::Discarded,
                }
            }
            if let Some(step) = self.consume_completed_chunk() {
                return step;
            }
        }
    }

    fn complete_read(&mut self) -> ReadStep {
        self.handle.io_pending = false;
        self.consume_completed_chunk().unwrap_or_else(|| self.pump_read())
    }

    fn consume_completed_chunk(&mut self) -> Option<ReadStep> {
        let mut read = 0u32;
        // SAFETY: called immediately after synchronous completion or signaled event.
        let ok = unsafe {
            GetOverlappedResult(self.handle.pipe, &*self.handle.overlapped, &mut read, 0)
        };
        if ok == 0 {
            let err = unsafe { GetLastError() };
            if err == ERROR_BROKEN_PIPE {
                return Some(self.finish());
            }
            if err != ERROR_MORE_DATA || read == 0 {
                return Some(ReadStep::Discarded);
            }
        } else if read == 0 {
            return Some(self.finish());
        }
        let count = (read as usize).min(self.chunk.len());
        if self.buf.len().saturating_add(count) > MAX_MESSAGE_BYTES {
            return Some(ReadStep::Discarded);
        }
        self.buf.extend_from_slice(&self.chunk[..count]);
        None
    }
}

fn enqueue_message(raw_tx: &mpsc::SyncSender<RawHookMessage>, message: RawHookMessage) -> bool {
    match raw_tx.try_send(message) {
        Ok(()) => true,
        Err(mpsc::TrySendError::Full(_)) => {
            log::warn!("ai_hook: Windows pipe event queue is full");
            true
        },
        Err(mpsc::TrySendError::Disconnected(_)) => false,
    }
}

fn accept_connected(
    (handle, owner): (PipeHandle, ClientOwner),
    readers: &mut Vec<ReadingSlot>,
    raw_tx: &mpsc::SyncSender<RawHookMessage>,
) -> bool {
    let mut reader = ReadingSlot {
        handle,
        chunk: Box::new([0u8; 4096]),
        buf: Vec::with_capacity(4096),
        owner,
        deadline: Instant::now() + READ_TIMEOUT,
    };
    match reader.pump_read() {
        ReadStep::Pending if readers.len() < MAX_CONCURRENT_READERS => {
            readers.push(reader);
            true
        },
        ReadStep::Pending => {
            log::warn!("ai_hook: too many concurrent slow pipe writers; dropping connection");
            true
        },
        ReadStep::Finished(message) => enqueue_message(raw_tx, message),
        ReadStep::Discarded => true,
    }
}

fn refill_listeners(
    wide: &[u16],
    listeners: &mut Vec<PipeHandle>,
    readers: &mut Vec<ReadingSlot>,
    stop: &StopSignal,
    raw_tx: &mpsc::SyncSender<RawHookMessage>,
    resolve_agent: &impl Fn(u32) -> Option<u32>,
) -> bool {
    while listeners.len() < LISTEN_INSTANCES {
        if stop.is_stopped() {
            return false;
        }
        match PipeHandle::arm_listener(wide, resolve_agent) {
            Some(ArmOutcome::Pending(slot)) => listeners.push(slot),
            Some(ArmOutcome::Connected(connected)) => {
                if !accept_connected(connected, readers, raw_tx) {
                    return false;
                }
            },
            None => break,
        }
    }
    true
}

fn serve_overlapped(
    wide: Vec<u16>,
    mut listeners: Vec<PipeHandle>,
    preconnected: Vec<(PipeHandle, ClientOwner)>,
    stop: Arc<StopSignal>,
    raw_tx: mpsc::SyncSender<RawHookMessage>,
    resolve_agent: impl Fn(u32) -> Option<u32>,
) {
    let mut readers: Vec<ReadingSlot> = Vec::new();
    for connected in preconnected {
        if stop.is_stopped() || !accept_connected(connected, &mut readers, &raw_tx) {
            return;
        }
    }
    if !refill_listeners(&wide, &mut listeners, &mut readers, &stop, &raw_tx, &resolve_agent) {
        return;
    }

    let mut handles: Vec<HANDLE> =
        Vec::with_capacity(1 + LISTEN_INSTANCES + MAX_CONCURRENT_READERS);
    loop {
        if stop.is_stopped() {
            return;
        }
        if listeners.is_empty() && readers.is_empty() {
            log::warn!("ai_hook: no Windows pipe instances available; AI turn events disabled");
            return;
        }
        handles.clear();
        handles.push(stop.handle());
        handles.extend(listeners.iter().map(|slot| slot.event));
        handles.extend(readers.iter().map(|slot| slot.handle.event));

        let timeout_ms = readers
            .iter()
            .map(|reader| reader.deadline.saturating_duration_since(Instant::now()))
            .min()
            .map_or(INFINITE, |rem| u32::try_from(rem.as_millis()).unwrap_or(u32::MAX - 1));

        // SAFETY: `handles` holds <= 33 (<= MAXIMUM_WAIT_OBJECTS 64) live event handles.
        let wait = unsafe {
            WaitForMultipleObjects(handles.len() as u32, handles.as_ptr(), 0, timeout_ms)
        };
        if wait == WAIT_OBJECT_0 || stop.is_stopped() {
            return;
        }
        let listener_start = WAIT_OBJECT_0 + 1;
        let reader_start = listener_start + listeners.len() as u32;
        let reader_end = reader_start + readers.len() as u32;

        if wait >= listener_start && wait < reader_start {
            let connected = listeners
                .swap_remove((wait - listener_start) as usize)
                .complete_connect(&resolve_agent);
            if stop.is_stopped()
                || connected.is_some_and(|conn| !accept_connected(conn, &mut readers, &raw_tx))
                || !refill_listeners(
                    &wide,
                    &mut listeners,
                    &mut readers,
                    &stop,
                    &raw_tx,
                    &resolve_agent,
                )
            {
                return;
            }
        } else if wait >= reader_start && wait < reader_end {
            let index = (wait - reader_start) as usize;
            match readers[index].complete_read() {
                ReadStep::Pending => {},
                ReadStep::Finished(message) => {
                    readers.swap_remove(index);
                    if !enqueue_message(&raw_tx, message) {
                        return;
                    }
                },
                ReadStep::Discarded => {
                    readers.swap_remove(index);
                },
            }
        } else if wait != WAIT_TIMEOUT {
            log::warn!("ai_hook: WaitForMultipleObjects failed; wait={wait} error={}", unsafe {
                GetLastError()
            });
            return;
        }

        let now = Instant::now();
        readers.retain(|reader| reader.deadline > now);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write as _;
    use std::sync::atomic::{AtomicU64, AtomicUsize};

    pub(super) fn unique_pipe_name(label: &str) -> String {
        static NEXT: AtomicU64 = AtomicU64::new(1);
        let id = NEXT.fetch_add(1, Ordering::Relaxed);
        format!(r"\\.\pipe\pebrel-test-{label}-{}-{id}", std::process::id())
    }

    pub(super) fn connect_and_write(pipe: &str, payload: &[u8]) -> std::io::Result<()> {
        for _ in 0..40 {
            match std::fs::OpenOptions::new().write(true).open(pipe) {
                Ok(mut file) => return file.write_all(payload),
                Err(err) if err.raw_os_error() == Some(231) => {
                    std::thread::sleep(Duration::from_millis(5));
                },
                Err(err) => return Err(err),
            }
        }
        Err(std::io::Error::new(std::io::ErrorKind::TimedOut, "pipe remained busy"))
    }

    fn wait_until(predicate: impl Fn() -> bool, reason: &str) {
        let deadline = Instant::now() + Duration::from_secs(2);
        while !predicate() {
            assert!(Instant::now() < deadline, "{reason}");
            std::thread::sleep(Duration::from_millis(1));
        }
    }

    #[test]
    fn burst_clients_never_fail_while_parser_is_slow() {
        const CLIENTS: usize = 16;
        let pipe = unique_pipe_name("burst");
        let (tx, rx) = mpsc::channel();
        let server = start_server_with_resolver(
            &pipe,
            |_| None,
            move |message| {
                // Simulate a slow Antigravity disk verification / process snapshot.
                std::thread::sleep(Duration::from_millis(30));
                tx.send((message.bytes, message.owner.client_pid)).is_ok()
            },
        )
        .expect("pipe server should start");

        let barrier = Arc::new(std::sync::Barrier::new(CLIENTS));
        let threads: Vec<_> = (0..CLIENTS)
            .map(|idx| {
                let (pipe, barrier) = (pipe.clone(), Arc::clone(&barrier));
                std::thread::spawn(move || {
                    let payload = format!(
                        "nebula-hook/1 source=claude pane={idx}\n{{\"hook_event_name\":\"SessionStart\",\"session_id\":\"burst-{idx}\"}}"
                    );
                    barrier.wait();
                    connect_and_write(&pipe, payload.as_bytes()).unwrap_or_else(|err| {
                        panic!("client {idx} failed to deliver hook during burst: {err}");
                    });
                })
            })
            .collect();
        for handle in threads {
            handle.join().unwrap();
        }

        let received: Vec<_> = (0..CLIENTS)
            .map(|_| {
                let (bytes, client_pid) =
                    rx.recv_timeout(Duration::from_secs(5)).expect("burst event delivered");
                assert_eq!(client_pid, Some(std::process::id()));
                String::from_utf8(bytes).unwrap()
            })
            .collect();
        for idx in 0..CLIENTS {
            assert!(received.iter().any(|msg| msg.contains(&format!("burst-{idx}"))));
        }
        drop(server);
    }

    #[test]
    fn stalled_client_does_not_block_other_clients_or_shutdown() {
        let pipe = unique_pipe_name("stalled");
        let (tx, rx) = mpsc::channel();
        let server = start_server_with_resolver(
            &pipe,
            |_| None,
            move |message| tx.send(message.bytes).is_ok(),
        )
        .expect("pipe server should start");

        let _stalled = std::fs::OpenOptions::new().write(true).open(&pipe).unwrap();
        let payload = b"nebula-hook/1 source=claude pane=9\n{\"hook_event_name\":\"Stop\",\"session_id\":\"healthy\"}";
        connect_and_write(&pipe, payload).expect("healthy client must bypass stalled writer");
        assert_eq!(rx.recv_timeout(Duration::from_secs(2)).expect("healthy event"), payload);

        let started = Instant::now();
        drop(server);
        assert!(started.elapsed() < Duration::from_secs(2), "shutdown must cancel stalled reader");
        drop(_stalled);
    }

    #[test]
    fn exited_client_behind_slow_parser_keeps_its_agent_ancestry() {
        let pipe = unique_pipe_name("ancestry");
        let self_pid = std::process::id();
        let client_live = Arc::new(AtomicBool::new(false));
        let client_live_resolver = Arc::clone(&client_live);
        let (resolved_tx, resolved_rx) = mpsc::channel();
        let (entered_tx, entered_rx) = mpsc::channel();
        let (release_tx, release_rx) = mpsc::channel();
        let (events_tx, events_rx) = mpsc::channel();

        let server = start_server_with_resolver(
            &pipe,
            move |pid| {
                let agent =
                    (pid == self_pid && client_live_resolver.load(Ordering::SeqCst)).then_some(200);
                let _ = resolved_tx.send((pid, agent));
                agent
            },
            move |message| {
                if message.bytes == b"blocker" {
                    let _ = entered_tx.send(());
                    let _ = release_rx.recv();
                    return true;
                }
                dispatch_raw(&message, &|event| events_tx.send(event).is_ok())
            },
        )
        .expect("pipe server should start");

        // Block parser on message 1 so message 2 waits in the raw queue.
        connect_and_write(&pipe, b"blocker").unwrap();
        assert_eq!(resolved_rx.recv_timeout(Duration::from_secs(2)).unwrap(), (self_pid, None));
        entered_rx.recv_timeout(Duration::from_secs(2)).expect("parser entered blocker");

        // Short-lived helper connects while alive, then exits before parser resumes.
        let hook = |event| {
            format!(
                "nebula-hook/1 source=claude pane=7\n{{\"hook_event_name\":\"{event}\",\"session_id\":\"after-clear\"}}"
            )
        };
        client_live.store(true, Ordering::SeqCst);
        connect_and_write(&pipe, hook("SessionStart").as_bytes()).unwrap();
        assert_eq!(
            resolved_rx.recv_timeout(Duration::from_secs(2)).unwrap(),
            (self_pid, Some(200))
        );

        client_live.store(false, Ordering::SeqCst);
        release_tx.send(()).unwrap();

        let event = events_rx.recv_timeout(Duration::from_secs(2)).expect("SessionStart delivered");
        assert_eq!((event.client_pid, event.agent_pid), (Some(self_pid), Some(200)));
        assert_eq!(event.session_id.as_deref(), Some("after-clear"));

        // Negative control: once gone, a later connect carries no agent ancestry.
        connect_and_write(&pipe, hook("Stop").as_bytes()).unwrap();
        assert_eq!(resolved_rx.recv_timeout(Duration::from_secs(2)).unwrap(), (self_pid, None));
        let later = events_rx.recv_timeout(Duration::from_secs(2)).expect("later hook dispatched");
        assert_eq!((later.client_pid, later.agent_pid), (Some(self_pid), None));
        drop(server);
    }

    #[test]
    fn shutdown_cancels_queued_parser_backlog_without_draining_it() {
        const BACKLOG: usize = 24;
        let pipe = unique_pipe_name("shutdown-backlog");
        let (entered_tx, entered_rx) = mpsc::channel();
        let (release_tx, release_rx) = mpsc::channel();
        let processed = Arc::new(AtomicUsize::new(0));
        let processed_parser = Arc::clone(&processed);

        let server = start_server_with_resolver(
            &pipe,
            |_| None,
            move |_message| {
                if processed_parser.fetch_add(1, Ordering::SeqCst) == 0 {
                    let _ = entered_tx.send(());
                    let _ = release_rx.recv();
                } else {
                    std::thread::sleep(Duration::from_millis(100));
                }
                true
            },
        )
        .expect("pipe server should start");

        connect_and_write(&pipe, b"first").unwrap();
        entered_rx.recv_timeout(Duration::from_secs(2)).expect("parser entered first message");
        for idx in 0..BACKLOG {
            connect_and_write(&pipe, format!("queued-{idx}").as_bytes()).unwrap();
        }
        std::thread::sleep(Duration::from_millis(40));

        let stop = Arc::clone(&server.stop);
        let dropper = std::thread::spawn(move || {
            let started = Instant::now();
            drop(server);
            started.elapsed()
        });
        wait_until(|| stop.is_stopped(), "Server::drop must signal stop promptly");
        release_tx.send(()).unwrap();
        let elapsed = dropper.join().unwrap();
        assert_eq!(processed.load(Ordering::SeqCst), 1);
        assert!(elapsed < Duration::from_millis(500), "shutdown drained backlog ({elapsed:?})");
    }
}
