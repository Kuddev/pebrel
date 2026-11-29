//! Windows named-pipe transport. Supplies kernel process identity to parsed events.
//!
//! Keeps multiple overlapped listening pipe instances armed at all times and
//! decouples pipe I/O from envelope parsing (`parse_envelope` / process-tree
//! lookup) so simultaneous multi-session startup bursts never hit `ERROR_PIPE_BUSY`.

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

struct StopSignal(usize);

impl StopSignal {
    fn new() -> Option<Self> {
        // SAFETY: manual-reset, initially unsignaled anonymous event.
        let handle = unsafe { CreateEventW(std::ptr::null(), 1, 0, std::ptr::null()) };
        (!handle.is_null()).then_some(Self(handle as usize))
    }

    fn handle(&self) -> HANDLE {
        self.0 as HANDLE
    }

    fn signal(&self) {
        // SAFETY: `self.0` stays a valid event handle until `Drop`.
        unsafe {
            SetEvent(self.handle());
        }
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
    match start_server(&name, move |bytes, client_pid| dispatch_raw(&bytes, client_pid, &sink)) {
        Some(server) => {
            *SERVER.get_or_init(|| Mutex::new(None)).lock().unwrap_or_else(|e| e.into_inner()) =
                Some(server);
        },
        None => log::warn!("ai_hook: failed to spawn pipe server"),
    }
}

fn dispatch_raw(
    bytes: &[u8],
    client_pid: Option<u32>,
    sink: &impl Fn(AiHookEvent) -> bool,
) -> bool {
    // Resolve the nearest AI CLI ancestor before `parse_envelope` performs any
    // bounded disk verification so short-lived hook helpers are caught while
    // still present in the live/cached process snapshot.
    let agent_pid =
        client_pid.and_then(crate::process_tree::nearest_agent_ancestor).map(|(pid, _)| pid);
    let Some(mut event) = parse_envelope(bytes) else {
        return true;
    };
    event.client_pid = client_pid;
    event.agent_pid = agent_pid;
    log::debug!("ai_hook: {event:?}");
    sink(event)
}

struct RawHookMessage {
    bytes: Vec<u8>,
    client_pid: Option<u32>,
}

fn start_server(
    name: &str,
    handler: impl Fn(Vec<u8>, Option<u32>) -> bool + Send + 'static,
) -> Option<Server> {
    let stop = Arc::new(StopSignal::new()?);
    let (raw_tx, raw_rx) = mpsc::sync_channel::<RawHookMessage>(RAW_QUEUE_CAPACITY);

    let wide: Vec<u16> = name.encode_utf16().chain(Some(0)).collect();
    // Arm the initial listening pool synchronously so callers can connect
    // immediately once `start_server` returns.
    let mut listeners = Vec::with_capacity(LISTEN_INSTANCES);
    let mut preconnected = Vec::new();
    for _ in 0..LISTEN_INSTANCES {
        match PipeHandle::arm_listener(&wide)? {
            ArmOutcome::Pending(slot) => listeners.push(slot),
            ArmOutcome::Connected(connected) => preconnected.push(connected),
        }
    }

    let parser_stop = Arc::clone(&stop);
    let parser_thread = std::thread::Builder::new()
        .name("pebrel-ai-parse".into())
        .spawn(move || {
            while let Ok(message) = raw_rx.recv() {
                if !handler(message.bytes, message.client_pid) {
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
            serve_overlapped(wide, listeners, preconnected, accept_stop, raw_tx);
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
    Connected((PipeHandle, Option<u32>)),
}

impl PipeHandle {
    fn arm_listener(wide: &[u16]) -> Option<ArmOutcome> {
        // SAFETY: `wide` is NUL-terminated; null security attributes = default same-user DACL.
        let pipe = unsafe {
            CreateNamedPipeW(
                wide.as_ptr(),
                PIPE_ACCESS_INBOUND | FILE_FLAG_OVERLAPPED,
                PIPE_TYPE_BYTE | PIPE_READMODE_BYTE | PIPE_WAIT,
                PIPE_UNLIMITED_INSTANCES,
                0,
                64 * 1024,
                0,
                std::ptr::null(),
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
        if ok != 0 {
            handle.connected = true;
            let pid = handle.client_pid();
            return Some(ArmOutcome::Connected((handle, pid)));
        }
        let err = unsafe { GetLastError() };
        if err == ERROR_IO_PENDING {
            handle.io_pending = true;
            Some(ArmOutcome::Pending(handle))
        } else if err == ERROR_PIPE_CONNECTED || err == ERROR_NO_DATA {
            handle.connected = true;
            let pid = handle.client_pid();
            Some(ArmOutcome::Connected((handle, pid)))
        } else {
            log::warn!("ai_hook: ConnectNamedPipe failed; error={err}");
            None
        }
    }

    fn complete_connect(mut self) -> Option<(Self, Option<u32>)> {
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
        let pid = self.client_pid();
        Some((self, pid))
    }

    fn client_pid(&self) -> Option<u32> {
        let mut pid = 0u32;
        // SAFETY: `self.pipe` is a live connected pipe handle.
        let ok = unsafe { GetNamedPipeClientProcessId(self.pipe, &mut pid) };
        (ok != 0 && pid != 0).then_some(pid)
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
    client_pid: Option<u32>,
    deadline: Instant,
}

impl ReadingSlot {
    fn new(handle: PipeHandle, client_pid: Option<u32>, timeout: Duration) -> Self {
        Self {
            handle,
            chunk: Box::new([0u8; 4096]),
            buf: Vec::with_capacity(4096),
            client_pid,
            deadline: Instant::now() + timeout,
        }
    }

    fn finish(&mut self) -> ReadStep {
        ReadStep::Finished(RawHookMessage {
            bytes: std::mem::take(&mut self.buf),
            client_pid: self.client_pid,
        })
    }

    fn append(&mut self, count: usize) -> bool {
        let count = count.min(self.chunk.len());
        if self.buf.len().saturating_add(count) > MAX_MESSAGE_BYTES {
            return false;
        }
        self.buf.extend_from_slice(&self.chunk[..count]);
        true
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
                let err = unsafe { GetLastError() };
                if err == ERROR_IO_PENDING {
                    self.handle.io_pending = true;
                    return ReadStep::Pending;
                }
                if err == ERROR_BROKEN_PIPE {
                    return self.finish();
                }
                if err != ERROR_MORE_DATA {
                    return ReadStep::Discarded;
                }
            }
            if let Some(step) = self.consume_completed_chunk() {
                return step;
            }
        }
    }

    fn complete_read(&mut self) -> ReadStep {
        self.handle.io_pending = false;
        if let Some(step) = self.consume_completed_chunk() {
            return step;
        }
        self.pump_read()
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
        if !self.append(read as usize) {
            return Some(ReadStep::Discarded);
        }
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
    (handle, client_pid): (PipeHandle, Option<u32>),
    readers: &mut Vec<ReadingSlot>,
    raw_tx: &mpsc::SyncSender<RawHookMessage>,
) -> bool {
    let mut reader = ReadingSlot::new(handle, client_pid, READ_TIMEOUT);
    match reader.pump_read() {
        ReadStep::Pending => {
            if readers.len() < MAX_CONCURRENT_READERS {
                readers.push(reader);
            } else {
                log::warn!("ai_hook: too many concurrent slow pipe writers; dropping connection");
            }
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
    raw_tx: &mpsc::SyncSender<RawHookMessage>,
) -> bool {
    while listeners.len() < LISTEN_INSTANCES {
        match PipeHandle::arm_listener(wide) {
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
    preconnected: Vec<(PipeHandle, Option<u32>)>,
    stop: Arc<StopSignal>,
    raw_tx: mpsc::SyncSender<RawHookMessage>,
) {
    let mut readers: Vec<ReadingSlot> = Vec::new();
    for connected in preconnected {
        if !accept_connected(connected, &mut readers, &raw_tx) {
            return;
        }
    }
    if !refill_listeners(&wide, &mut listeners, &mut readers, &raw_tx) {
        return;
    }

    let mut handles: Vec<HANDLE> =
        Vec::with_capacity(1 + LISTEN_INSTANCES + MAX_CONCURRENT_READERS);
    loop {
        if listeners.is_empty() && readers.is_empty() {
            log::warn!("ai_hook: no Windows pipe instances available; AI turn events disabled");
            return;
        }
        handles.clear();
        handles.push(stop.handle());
        handles.extend(listeners.iter().map(|slot| slot.event));
        handles.extend(readers.iter().map(|slot| slot.handle.event));

        let timeout_ms = if readers.is_empty() {
            INFINITE
        } else {
            let now = Instant::now();
            let remaining = readers
                .iter()
                .map(|r| r.deadline.saturating_duration_since(now))
                .min()
                .unwrap_or(Duration::ZERO);
            u32::try_from(remaining.as_millis()).unwrap_or(u32::MAX - 1)
        };

        // SAFETY: `handles` holds <= 33 (<= MAXIMUM_WAIT_OBJECTS 64) live event handles.
        let wait = unsafe {
            WaitForMultipleObjects(handles.len() as u32, handles.as_ptr(), 0, timeout_ms)
        };
        if wait == WAIT_OBJECT_0 {
            return;
        }
        let listener_start = WAIT_OBJECT_0 + 1;
        let reader_start = listener_start + listeners.len() as u32;
        let reader_end = reader_start + readers.len() as u32;

        if wait >= listener_start && wait < reader_start {
            let slot = listeners.swap_remove((wait - listener_start) as usize);
            if !refill_listeners(&wide, &mut listeners, &mut readers, &raw_tx) {
                return;
            }
            if let Some(connected) = slot.complete_connect()
                && !accept_connected(connected, &mut readers, &raw_tx)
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
    use std::sync::atomic::{AtomicU64, Ordering};

    fn unique_pipe_name(label: &str) -> String {
        static NEXT: AtomicU64 = AtomicU64::new(1);
        let id = NEXT.fetch_add(1, Ordering::Relaxed);
        format!(r"\\.\pipe\pebrel-test-{label}-{}-{id}", std::process::id())
    }

    fn connect_and_write(pipe: &str, payload: &[u8]) -> std::io::Result<()> {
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

    #[test]
    fn burst_clients_never_fail_while_parser_is_slow() {
        const CLIENTS: usize = 16;
        let pipe = unique_pipe_name("burst");
        let (tx, rx) = mpsc::channel();
        let server = start_server(&pipe, move |bytes, client_pid| {
            // Simulate a slow Antigravity disk verification / process snapshot.
            std::thread::sleep(Duration::from_millis(30));
            tx.send((bytes, client_pid)).is_ok()
        })
        .expect("pipe server should start");

        let barrier = Arc::new(std::sync::Barrier::new(CLIENTS));
        let mut threads = Vec::with_capacity(CLIENTS);
        for idx in 0..CLIENTS {
            let pipe = pipe.clone();
            let barrier = Arc::clone(&barrier);
            threads.push(std::thread::spawn(move || {
                let payload = format!(
                    "nebula-hook/1 source=claude pane={idx}\n{{\"hook_event_name\":\"SessionStart\",\"session_id\":\"burst-{idx}\"}}"
                );
                barrier.wait();
                connect_and_write(&pipe, payload.as_bytes()).unwrap_or_else(|err| {
                    panic!("client {idx} failed to deliver hook during burst: {err}");
                });
            }));
        }
        for handle in threads {
            handle.join().unwrap();
        }

        let mut received = Vec::with_capacity(CLIENTS);
        for _ in 0..CLIENTS {
            let (bytes, client_pid) = rx
                .recv_timeout(Duration::from_secs(5))
                .expect("every burst client event must be parsed and delivered");
            assert_eq!(client_pid, Some(std::process::id()));
            received.push(String::from_utf8(bytes).unwrap());
        }
        assert_eq!(received.len(), CLIENTS);
        for idx in 0..CLIENTS {
            assert!(
                received.iter().any(|msg| msg.contains(&format!("burst-{idx}"))),
                "missing burst-{idx}"
            );
        }
        drop(server);
    }

    #[test]
    fn stalled_client_does_not_block_other_clients_or_shutdown() {
        let pipe = unique_pipe_name("stalled");
        let (tx, rx) = mpsc::channel();
        let server = start_server(&pipe, move |bytes, _pid| tx.send(bytes).is_ok())
            .expect("pipe server should start");

        let _stalled = std::fs::OpenOptions::new().write(true).open(&pipe).unwrap();
        let payload = b"nebula-hook/1 source=claude pane=9\n{\"hook_event_name\":\"Stop\",\"session_id\":\"healthy\"}";
        connect_and_write(&pipe, payload).expect("healthy client must bypass stalled writer");

        let received = rx.recv_timeout(Duration::from_secs(2)).expect("healthy event delivered");
        assert_eq!(received, payload);

        let started = Instant::now();
        drop(server);
        assert!(
            started.elapsed() < Duration::from_secs(2),
            "shutdown must cancel stalled reader promptly"
        );
        drop(_stalled);
    }
}
