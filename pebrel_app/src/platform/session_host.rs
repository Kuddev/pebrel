//! Each host owns a locked discovery record in the caller's session storage scope.
//! Only the public id crosses the bootstrap pipe. A reused port sees a fresh
//! challenge and must prove possession of the record key before the UI replies.

use std::fs::{self, File, TryLockError};
use std::io::{self, Read, Write};
use std::net::{Ipv4Addr, SocketAddr, TcpListener, TcpStream};
#[cfg(unix)]
use std::os::unix::process::ExitStatusExt as _;
#[cfg(windows)]
use std::os::windows::process::ExitStatusExt as _;
use std::path::{Path, PathBuf};
use std::process::{Command, ExitStatus};
use std::time::{Duration, Instant};

#[cfg(target_os = "macos")]
mod macos;
#[cfg(target_os = "macos")]
pub(crate) use macos::command;

pub(crate) const CONPTY: bool = cfg!(windows);

pub(crate) fn status(code: i64) -> ExitStatus {
    ExitStatus::from_raw(code as _)
}

pub(crate) fn encode_status(status: ExitStatus) -> i64 {
    #[cfg(unix)]
    let raw = status.into_raw();
    // Win32 has no signal termination field. Preserve the high bit of NTSTATUS.
    #[cfg(windows)]
    let raw = status.code().expect("Windows always supplies an exit code") as u32;
    raw.into()
}

#[test]
fn raw_child_status_survives_an_ipc_round_trip() {
    for code in [0, 256, 0xc000_0005] {
        assert_eq!(status(encode_status(status(code))), status(code));
    }
}

pub(crate) fn isolate() -> io::Result<()> {
    #[cfg(unix)]
    // SAFETY: freshly exec'd before workers start; no shared process group or controlling tty.
    if unsafe { libc::setsid() } < 0 {
        return Err(io::Error::last_os_error());
    }
    Ok(())
}

#[cfg(not(target_os = "macos"))]
pub(crate) fn command(root: &Path) -> io::Result<(Command, Option<tempfile::TempDir>)> {
    let executable = std::env::current_exe()?;
    #[cfg(unix)]
    {
        let _ = root;
        Ok((Command::new(executable), None))
    }
    #[cfg(windows)]
    {
        // Do not pin the installed image or the installer-owned ConPTY pair.
        // Never execute a profile-writable image with administrator privileges.
        if super::startup::instance::is_private() {
            return Err(io::ErrorKind::PermissionDenied.into());
        }
        let images = root.join("session-images");
        fs::create_dir_all(&images)?;
        check_directory(&images, 0o077)?;
        // UI crashes bypass TempDir drop. Windows refuses to unlink a live
        // image. Clean only our known filenames and never follow a reparse point.
        for entry in fs::read_dir(&images)?.flatten() {
            let path = entry.path();
            if entry.file_name().to_string_lossy().starts_with("host-")
                && check_directory(&path, 0o077).is_ok()
                && fs::remove_file(path.join("session.exe")).is_ok()
            {
                for name in ["OpenConsole.exe", "conpty.dll"] {
                    let _ = fs::remove_file(path.join(name));
                }
                let _ = fs::remove_dir(path);
            }
        }
        let image = tempfile::Builder::new().prefix("host-").tempdir_in(images)?;
        let program = image.path().join("session.exe");
        let parent = executable.parent().ok_or(io::ErrorKind::InvalidInput)?;
        fs::copy(&executable, &program)?;
        for source in [parent.join("runtime"), parent.to_owned()] {
            let pair = ["conpty.dll", "OpenConsole.exe"];
            if pair.iter().all(|name| source.join(name).is_file()) {
                for name in pair {
                    fs::copy(source.join(name), image.path().join(name))?;
                }
                break;
            }
        }
        let mut command = Command::new(program);
        super::process::hidden_command_with(
            &mut command,
            windows_sys::Win32::System::Threading::CREATE_NEW_PROCESS_GROUP,
        );
        Ok((command, Some(image)))
    }
}

use hmac::{Hmac, KeyInit as _, Mac as _};
use sha2::Sha256;
use zeroize::Zeroizing;

use crate::ai_hook::remote::new_token;
use crate::platform::regular_file::open_regular_under_verified_root;

const DIRECTORY: &str = "session-hosts";
const MAX_DISCOVERY_ENTRIES: usize = 4096;
const HANDSHAKE: Duration = Duration::from_secs(2);

#[derive(Clone)]
pub(crate) struct Endpoint {
    id: String,
    port: u16,
    token: Zeroizing<String>,
}

pub(crate) struct Server {
    listener: TcpListener,
    endpoint: Endpoint,
    directory: PathBuf,
    _record: File,
}

#[cfg(unix)]
fn private(meta: &fs::Metadata, forbidden: u32) -> bool {
    use std::os::unix::fs::MetadataExt as _;
    // SAFETY: geteuid has no preconditions.
    meta.uid() == unsafe { libc::geteuid() }
        && meta.mode() & forbidden == 0
        && (meta.is_dir() || meta.nlink() == 1)
}

#[cfg(windows)]
fn private(meta: &fs::Metadata, _forbidden: u32) -> bool {
    use std::os::windows::fs::MetadataExt as _;
    use windows_sys::Win32::Storage::FileSystem::FILE_ATTRIBUTE_REPARSE_POINT;
    // Files inherit the profile or protected administrator ACL selected by session_storage.
    meta.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT == 0
}

fn check_directory(path: &Path, forbidden: u32) -> io::Result<()> {
    let meta = fs::symlink_metadata(path)?;
    if meta.is_dir() && private(&meta, forbidden) {
        Ok(())
    } else {
        Err(io::ErrorKind::PermissionDenied.into())
    }
}

/// Do not rely on a profile's umask (a legitimate Unix profile may be 0775).
/// The sticky system runtime parent prevents other users swapping a directory
/// we own. `bind` and `discover` verify ownership and reject links before use.
pub(crate) fn discovery_root(profile: PathBuf) -> io::Result<PathBuf> {
    #[cfg(unix)]
    {
        use sha2::Digest as _;
        use std::os::unix::ffi::OsStrExt as _;
        let profile = profile.canonicalize()?;
        use std::fmt::Write as _;
        let mut digest = String::with_capacity(64);
        for byte in Sha256::digest(profile.as_os_str().as_bytes()) {
            write!(digest, "{byte:02x}").expect("writing to a String");
        }
        // SAFETY: geteuid has no preconditions.
        let uid = unsafe { libc::geteuid() };
        Ok(Path::new("/tmp").join(format!("pebrel-runtime-{uid}-{digest}")))
    }
    #[cfg(windows)]
    Ok(profile)
}

fn prepare_directory(path: &Path, forbidden: u32) -> io::Result<()> {
    let mut builder = fs::DirBuilder::new();
    #[cfg(unix)]
    std::os::unix::fs::DirBuilderExt::mode(&mut builder, 0o700);
    builder.recursive(true).create(path)?;
    check_directory(path, forbidden)
}

pub(crate) fn bind(root: &Path) -> io::Result<Server> {
    prepare_directory(root, 0o022)?;
    let directory = root.join(DIRECTORY);
    prepare_directory(&directory, 0o077)?;

    let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0))?;
    let endpoint = Endpoint {
        id: new_token()?,
        port: listener.local_addr()?.port(),
        token: Zeroizing::new(new_token()?),
    };
    // Lock before publication. A shared lock permits Windows readers and is released
    // by the kernel even if the host dies without running Drop.
    let mut staged = tempfile::NamedTempFile::new_in(&directory)?;
    write!(staged, "{} {}", endpoint.port, endpoint.token.as_str())?;
    staged.as_file().try_lock_shared()?;
    let path = directory.join(endpoint.filename());
    let record = staged.persist_noclobber(path).map_err(|err| err.error)?;
    Ok(Server { listener, endpoint, directory, _record: record })
}

fn read_record(directory: &Path, name: &str) -> Option<(Endpoint, File)> {
    let valid = |s: &str| s.len() == 32 && s.bytes().all(|b| b.is_ascii_hexdigit());
    let id = name.strip_suffix(".v1")?;
    if !valid(id) {
        return None;
    }
    let file = open_regular_under_verified_root(directory, &[name]).ok()?;
    if !private(&file.metadata().ok()?, 0o077) {
        return None;
    }
    // Five port digits, a space, 32 hex digits and one byte to detect overflow.
    let mut text = Zeroizing::new(String::with_capacity(39));
    (&file).take(39).read_to_string(&mut text).ok()?;
    let (port, key) = text.split_once(' ')?;
    let number = port.parse::<u16>().ok()?;
    if number == 0 || port != number.to_string() || !valid(key) {
        return None;
    }
    let endpoint =
        Endpoint { id: id.to_owned(), port: number, token: Zeroizing::new(key.to_owned()) };
    Some((endpoint, file))
}

fn acquired(result: Result<(), TryLockError>) -> io::Result<bool> {
    match result {
        Ok(()) => Ok(true),
        Err(TryLockError::WouldBlock) => Ok(false),
        Err(TryLockError::Error(err)) => Err(err),
    }
}

pub(crate) fn discover(root: &Path) -> io::Result<Vec<Endpoint>> {
    let directory = root.join(DIRECTORY);
    for (path, forbidden) in [(root, 0o022), (directory.as_path(), 0o077)] {
        match check_directory(path, forbidden) {
            Err(err) if err.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
            result => result?,
        }
    }
    let mut endpoints = Vec::new();
    for (index, entry) in fs::read_dir(&directory)?.enumerate() {
        if index == MAX_DISCOVERY_ENTRIES {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "Too many session host records",
            ));
        }
        let name = entry?.file_name();
        let Some((endpoint, record)) = name.to_str().and_then(|n| read_record(&directory, n))
        else {
            continue;
        };
        // Only an exclusive lock proves the publisher is gone. Another UI may
        // already hold that lock for cleanup, so confirm shared access too.
        let path = directory.join(name);
        if acquired(record.try_lock())? {
            let _ = fs::remove_file(path);
        } else if acquired(record.try_lock_shared())? && path.try_exists()? {
            endpoints.push(endpoint);
        }
    }
    Ok(endpoints)
}

impl Drop for Server {
    fn drop(&mut self) {
        let name = self.endpoint.filename();
        if let Some((current, _)) = read_record(&self.directory, &name)
            && current.port == self.endpoint.port
            && crate::bearer_token::matches(&self.endpoint.token, Some(&current.token))
        {
            let _ = fs::remove_file(self.directory.join(name));
        }
    }
}

impl Server {
    pub(crate) fn endpoint(&self) -> Endpoint {
        self.endpoint.clone()
    }

    pub(crate) fn listen(&self) -> io::Result<TcpListener> {
        self.listener.try_clone()
    }

    #[cfg(test)]
    fn accept(&self) -> io::Result<TcpStream> {
        let (stream, _) = self.listener.accept()?;
        self.endpoint.authenticate(stream, Role::Host)
    }
}

enum Role {
    Host,
    Client,
}

impl Endpoint {
    pub(crate) fn id(&self) -> &str {
        &self.id
    }

    fn filename(&self) -> String {
        format!("{}.v1", self.id)
    }

    pub(crate) fn incoming(&self, socket: TcpStream) -> io::Result<TcpStream> {
        self.authenticate(socket, Role::Host)
    }

    pub(crate) fn connect(&self) -> io::Result<TcpStream> {
        let addr = SocketAddr::from((Ipv4Addr::LOCALHOST, self.port));
        let stream = TcpStream::connect_timeout(&addr, Duration::from_millis(500))?;
        self.authenticate(stream, Role::Client)
    }

    fn authenticate(&self, mut stream: TcpStream, role: Role) -> io::Result<TcpStream> {
        let local = stream.local_addr()?;
        let peer = stream.peer_addr()?;
        if !local.ip().is_loopback() || !peer.ip().is_loopback() {
            return Err(io::ErrorKind::PermissionDenied.into());
        }
        let deadline = Instant::now() + HANDSHAKE;
        stream.set_nodelay(true)?;
        stream.set_write_timeout(Some(HANDSHAKE))?;
        let nonce = new_token()?;
        stream.write_all(nonce.as_bytes())?;
        let remote = receive(&stream, deadline)?;
        let (client, host, client_port) = match role {
            Role::Host => (remote.as_slice(), nonce.as_bytes(), peer.port()),
            Role::Client => (nonce.as_bytes(), remote.as_slice(), local.port()),
        };
        // Bind both challenges, the socket pair and the sender role to each proof.
        let mut mac = Hmac::<Sha256>::new_from_slice(self.token.as_bytes()).expect("HMAC key");
        mac.update(b"pebrel-session-host-v1");
        mac.update(self.id.as_bytes());
        mac.update(&self.port.to_be_bytes());
        mac.update(&client_port.to_be_bytes());
        mac.update(client);
        mac.update(host);
        let host_proof = mac.clone().chain_update(b"host");
        let client_proof = mac.chain_update(b"client");
        let verify = |mac: Hmac<Sha256>, proof: [u8; 32]| {
            mac.verify_slice(&proof).map_err(|_| io::Error::from(io::ErrorKind::PermissionDenied))
        };
        match role {
            Role::Host => {
                stream.write_all(&host_proof.finalize().into_bytes())?;
                verify(client_proof, receive(&stream, deadline)?)?;
            },
            Role::Client => {
                verify(host_proof, receive(&stream, deadline)?)?;
                stream.write_all(&client_proof.finalize().into_bytes())?;
            },
        }
        stream.set_read_timeout(None)?;
        stream.set_write_timeout(None)?;
        Ok(stream)
    }
}

// Recompute the remaining budget even when the peer drips individual bytes.
fn receive(mut stream: &TcpStream, deadline: Instant) -> io::Result<[u8; 32]> {
    let mut block = [0; 32];
    let mut remaining = block.as_mut_slice();
    while !remaining.is_empty() {
        let timeout = deadline.saturating_duration_since(Instant::now());
        if timeout.is_zero() {
            return Err(io::ErrorKind::TimedOut.into());
        }
        stream.set_read_timeout(Some(timeout))?;
        let n = stream.read(remaining)?;
        if n == 0 {
            return Err(io::ErrorKind::UnexpectedEof.into());
        }
        remaining = &mut remaining[n..];
    }
    Ok(block)
}

#[cfg(test)]
pub(crate) use tests::profile as test_profile;

#[cfg(test)]
mod tests {
    use super::*;

    pub(crate) fn profile() -> tempfile::TempDir {
        let mut builder = tempfile::Builder::new();
        #[cfg(unix)]
        builder.permissions(std::os::unix::fs::PermissionsExt::from_mode(0o700));
        builder.prefix("pebrel-profile-").tempdir().unwrap()
    }

    #[test]
    fn concurrent_hosts_publish_independently_and_reap_only_abandoned_records() {
        let root = profile();
        assert!(discover(root.path()).unwrap().is_empty());
        let first = bind(root.path()).unwrap();
        let second = bind(root.path()).unwrap();
        assert_ne!(first.endpoint().id(), second.endpoint().id());
        let path = first.directory.join(first.endpoint.filename());
        crate::platform::private_file::assert_private(&path);
        let stale = first.directory.join(format!("{}.v1", new_token().unwrap()));
        fs::copy(&path, &stale).unwrap();
        let cleaner = File::open(&stale).unwrap();
        cleaner.try_lock().unwrap();
        assert_eq!(discover(root.path()).unwrap().len(), 2);
        assert!(stale.exists());
        drop(cleaner);
        assert_eq!(discover(root.path()).unwrap().len(), 2);
        assert!(!stale.exists());
        drop(first);
        assert!(!path.exists());
        assert_eq!(discover(root.path()).unwrap()[0].id(), second.endpoint().id());
    }

    #[test]
    fn reflected_host_proof_fails_then_two_clients_can_stay_connected() {
        let root = profile();
        let host = bind(root.path()).unwrap();
        let endpoint = discover(root.path()).unwrap().pop().unwrap();
        std::thread::scope(|scope| {
            let rejected = scope.spawn(|| host.accept());
            let mut peer = TcpStream::connect(host.listener.local_addr().unwrap()).unwrap();
            peer.set_read_timeout(Some(HANDSHAKE)).unwrap();
            peer.write_all(&[1; 32]).unwrap();
            let mut reply = [0; 64];
            peer.read_exact(&mut reply).unwrap();
            peer.write_all(&reply[32..]).unwrap();
            assert_eq!(
                rejected.join().unwrap().unwrap_err().kind(),
                io::ErrorKind::PermissionDenied
            );

            let mut connections = Vec::new();
            for _ in 0..2 {
                let accepted = scope.spawn(|| host.accept().unwrap());
                let client = endpoint.connect().unwrap();
                connections.extend([client, accepted.join().unwrap()]);
            }
            for stream in connections {
                assert_eq!(stream.read_timeout().unwrap(), None);
                assert_eq!(stream.write_timeout().unwrap(), None);
            }
        });
    }

    #[test]
    fn reused_port_receives_only_a_challenge() {
        let root = profile();
        let mut endpoint = bind(root.path()).unwrap().endpoint();
        let impostor = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
        endpoint.port = impostor.local_addr().unwrap().port();
        std::thread::scope(|scope| {
            let client = scope.spawn(|| endpoint.connect());
            let (mut stream, _) = impostor.accept().unwrap();
            stream.set_read_timeout(Some(HANDSHAKE)).unwrap();
            stream.write_all(&[0; 64]).unwrap();
            let mut challenge = [0; 32];
            stream.read_exact(&mut challenge).unwrap();
            assert!(challenge != endpoint.token.as_bytes());
            assert_eq!(client.join().unwrap().unwrap_err().kind(), io::ErrorKind::PermissionDenied);
            assert_eq!(stream.read(&mut [0]).unwrap(), 0);
        });
    }

    #[cfg(unix)]
    #[test]
    fn ignores_redirected_and_exposed_records_and_refuses_an_exposed_directory() {
        use std::os::unix::fs::{PermissionsExt as _, symlink};
        let root = profile();
        let host = bind(root.path()).unwrap();
        let path = host.directory.join(host.endpoint.filename());
        let link = host.directory.join(format!("{}.v1", new_token().unwrap()));
        symlink(&path, link).unwrap();
        assert_eq!(discover(root.path()).unwrap().len(), 1);
        fs::set_permissions(&path, fs::Permissions::from_mode(0o644)).unwrap();
        assert!(discover(root.path()).unwrap().is_empty());
        fs::set_permissions(&host.directory, fs::Permissions::from_mode(0o755)).unwrap();
        assert!(bind(root.path()).is_err());
        assert!(discover(root.path()).is_err());
    }
}
