//! Private, profile-scoped local terminal service. The runtime owner discovers
//! survivors before building windows. Fresh PTYs share a helper launched by this
//! UI, so a new version never sends new launch options to an old executable.
mod client;
mod command;
mod protocol;
mod publisher;
mod server;
use crate::platform::session_host as transport;

use std::collections::BTreeMap;
use std::io::{self, BufRead};
use std::net::TcpStream;
use std::path::PathBuf;
use std::process::Stdio;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, OnceLock};
use std::time::Duration;

pub(crate) use client::{connect, drain};
pub(crate) use command::SessionCommand;
use protocol::{Request, receive, send};
use transport::Endpoint;

const HELPER: &str = "--pebrel-session-host-v1";
static DIRECTORY: OnceLock<Directory> = OnceLock::new();
static UPDATING: AtomicBool = AtomicBool::new(false);

struct Directory {
    survivors: Mutex<BTreeMap<u64, (Endpoint, String)>>,
    identities: Mutex<BTreeMap<u64, String>>,
    current: Mutex<Option<Endpoint>>,
}

fn root() -> io::Result<PathBuf> {
    if crate::platform::startup::instance::is_private() {
        return Err(io::ErrorKind::PermissionDenied.into());
    }
    let mut path = crate::platform::session_storage::path()?;
    path.pop();
    Ok(path)
}

pub(crate) fn run_helper() -> Option<io::Result<()>> {
    (std::env::args_os().nth(1).as_deref() == Some(std::ffi::OsStr::new(HELPER))).then(server::run)
}

fn inventory() -> io::Result<BTreeMap<u64, (Endpoint, String)>> {
    let mut panes = BTreeMap::new();
    for endpoint in transport::discover(&root()?)? {
        let stream = endpoint.connect()?;
        stream.set_read_timeout(Some(Duration::from_secs(3)))?;
        send(&stream, &Request::List)?;
        for (id, identity) in receive::<Vec<(u64, String)>>(&stream)? {
            if panes.insert(id, (endpoint.clone(), identity)).is_some() {
                return Err(io::Error::other("ambiguous session host identity"));
            }
        }
    }
    Ok(panes)
}

/// Only called by the primary Runtime owner, before entering the GPUI loop.
pub(crate) fn initialize() -> io::Result<()> {
    if crate::platform::startup::instance::is_private()
        || std::env::var_os("PEBREL_SESSION_HOST").is_some_and(|s| s == "0")
        || std::env::var_os("PEBREL_PTY_RECORD").is_some()
    {
        return Ok(());
    }
    let survivors = inventory()?;
    let identities = survivors.iter().map(|(&id, (_, identity))| (id, identity.clone())).collect();
    let _ = DIRECTORY.set(Directory {
        survivors: Mutex::new(survivors),
        identities: Mutex::new(identities),
        current: Mutex::new(None),
    });
    Ok(())
}

pub(crate) fn recoverable_ids() -> Vec<u64> {
    DIRECTORY.get().map_or_else(Vec::new, |d| d.survivors.lock().unwrap().keys().copied().collect())
}

pub(crate) fn has_live(id: u64) -> bool {
    DIRECTORY.get().is_some_and(|d| d.survivors.lock().unwrap().contains_key(&id))
}

/// This opaque pane incarnation is not an attachment credential. A stale
/// workspace may reuse a numeric pane ID after a prior cold launch.
pub(crate) fn identity(id: u64) -> Option<String> {
    DIRECTORY.get()?.identities.lock().unwrap().get(&id).cloned()
}

pub(crate) fn detach_for_update() {
    UPDATING.store(true, Ordering::Release);
}

pub(crate) fn enabled() -> bool {
    DIRECTORY.get().is_some()
}

/// A stale cached helper may have retired after its last pane. Retry discovery
/// only *before* sending Create: a lost response is not evidence of no child.
fn new_connection() -> io::Result<TcpStream> {
    let mut slot = DIRECTORY.get().unwrap().current.lock().unwrap();
    if let Some(endpoint) = slot.as_ref()
        && let Ok(socket) = endpoint.connect()
    {
        return Ok(socket);
    }
    let endpoint = launch()?;
    let socket = endpoint.connect()?;
    *slot = Some(endpoint);
    Ok(socket)
}

fn launch() -> io::Result<Endpoint> {
    let (mut command, image) = transport::command(&root()?)?;
    let mut child = command
        .arg(HELPER)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()?;
    let pipe = child.stdout.take().unwrap();
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::Builder::new().name("session-bootstrap".into()).spawn(move || {
        let mut id = String::new();
        let result = io::BufReader::new(pipe).read_line(&mut id).map(|_| id);
        let _ = tx.send(result);
    })?;
    let result = (|| {
        let id =
            rx.recv_timeout(Duration::from_secs(10)).map_err(|_| io::ErrorKind::TimedOut)??;
        transport::discover(&root()?)?
            .into_iter()
            .find(|e| e.id() == id.trim())
            .ok_or_else(|| io::Error::other("session host unavailable"))
    })();
    if result.is_err() {
        let _ = child.kill();
    }
    std::thread::Builder::new().name("session-helper".into()).spawn(move || {
        let _ = child.wait();
        drop(image);
    })?;
    result
}
