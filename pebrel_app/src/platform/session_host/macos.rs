//! The updater identifies UI processes by executable path. Give the host a
//! separate image until it has exec'd and published its discovery record.
use std::ops::{Deref, DerefMut};
use std::os::unix::fs::PermissionsExt;

use super::{Command, Path, check_directory, fs, io, prepare_directory};

const PREFIX: &str = "session-image-";
const RANDOM_LENGTH: usize = 16;
const PROGRAM: &str = "host";

// launch() drops the command after bootstrap. Waiting for host exit would
// strand the copy when the UI exits first, including during an update.
pub(crate) struct Bootstrap {
    command: Command,
    _image: tempfile::TempDir,
}

impl Deref for Bootstrap {
    type Target = Command;

    fn deref(&self) -> &Command {
        &self.command
    }
}

impl DerefMut for Bootstrap {
    fn deref_mut(&mut self) -> &mut Command {
        &mut self.command
    }
}

pub(crate) fn command(root: &Path) -> io::Result<(Bootstrap, Option<tempfile::TempDir>)> {
    prepare_directory(root, 0o022)?;
    reap_interrupted_launches(root)?;
    let image = tempfile::Builder::new()
        .prefix(&format!("{PREFIX}{}-", std::process::id()))
        .rand_bytes(RANDOM_LENGTH)
        .permissions(fs::Permissions::from_mode(0o700))
        .tempdir_in(root)?;
    check_directory(image.path(), 0o077)?;
    let program = image.path().join(PROGRAM);
    fs::copy(std::env::current_exe()?, &program)?;
    fs::set_permissions(&program, fs::Permissions::from_mode(0o500))?;
    Ok((Bootstrap { command: Command::new(program), _image: image }, None))
}

fn reap_interrupted_launches(root: &Path) -> io::Result<()> {
    for entry in fs::read_dir(root)?.flatten() {
        let name = entry.file_name();
        let Some((owner, suffix)) =
            name.to_str().and_then(|s| s.strip_prefix(PREFIX)?.split_once('-'))
        else {
            continue;
        };
        let Ok(pid) = owner.parse::<libc::pid_t>() else { continue };
        // SAFETY: signal zero only probes the launcher. PID reuse defers cleanup.
        if suffix.len() == RANDOM_LENGTH
            && suffix.bytes().all(|b| b.is_ascii_alphanumeric())
            && pid > 0
            && unsafe { libc::kill(pid, 0) } == -1
            && io::Error::last_os_error().raw_os_error() == Some(libc::ESRCH)
            && check_directory(&entry.path(), 0o077).is_ok()
        {
            let _ = fs::remove_file(entry.path().join(PROGRAM));
            let _ = fs::remove_dir(entry.path());
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use std::os::unix::fs::symlink;
    use std::process::{Child, Stdio};
    use std::time::{Duration, Instant};

    use super::*;
    use crate::platform::session_host as transport;
    use crate::platform::update_installation::macos::{process_created, running_copies};

    struct Host(Child);

    impl Drop for Host {
        fn drop(&mut self) {
            let _ = self.0.kill();
            let _ = self.0.wait();
        }
    }

    #[test]
    fn live_host_is_not_a_running_copy_of_the_updating_ui() {
        let profile = transport::test_profile();
        let root = profile.path();
        let ui = std::env::current_exe().unwrap().canonicalize().unwrap();
        let (mut launch, _wait_guard) = transport::command(root).unwrap();
        let program = Path::new(launch.get_program()).canonicalize().unwrap();
        // The same entry used by the PTY recovery tests runs the real headless server.
        let mut host = Host(
            launch
                .args(["--exact", "session_host::process_tests::participant", "--nocapture"])
                .env("PEBREL_LIFETIME_TEST_ROLE", "host")
                .env("PEBREL_CONFIG_DIR", root)
                .env("NEBULA_CONFIG_DIR", root)
                .current_dir(root)
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .spawn()
                .unwrap(),
        );
        let deadline = Instant::now() + Duration::from_secs(10);
        let endpoint = loop {
            assert!(host.0.try_wait().unwrap().is_none(), "host exited during startup");
            if let Some(endpoint) = transport::discover(root).unwrap().pop() {
                break endpoint;
            }
            assert!(Instant::now() < deadline, "host did not publish its record");
            std::thread::sleep(Duration::from_millis(20));
        };

        // Other tests may be running concurrently from the same test executable.
        let copies = running_copies(&ui).unwrap();
        assert!(copies.contains(&std::process::id()));
        assert!(!copies.contains(&host.0.id()));
        assert_eq!(running_copies(&program).unwrap(), [host.0.id()]);
        let created = process_created(host.0.id()).unwrap().expect("live host before unlink");
        let directory = program.parent().unwrap();
        check_directory(directory, 0o077).unwrap();
        assert_eq!(fs::metadata(&program).unwrap().permissions().mode() & 0o777, 0o500);
        reap_interrupted_launches(root).unwrap();
        assert!(program.is_file());
        drop(launch);
        assert!(!directory.try_exists().unwrap());
        drop(endpoint.connect().unwrap());
        assert_eq!(process_created(host.0.id()).unwrap(), Some(created));
        assert!(!running_copies(&ui).unwrap().contains(&host.0.id()));

        // The copied image is gone by the time the first real window sends
        // Create. Exercise the same default login path as packaged boot, not
        // just authentication against an otherwise empty listener.
        let mut client = Host(
            Command::new(&ui)
                .args(["--exact", "session_host::process_tests::participant", "--nocapture"])
                .env("PEBREL_LIFETIME_TEST_ROLE", "default-shell")
                .env("PEBREL_CONFIG_DIR", root)
                .env("NEBULA_CONFIG_DIR", root)
                .current_dir(root)
                .stdin(Stdio::null())
                .spawn()
                .unwrap(),
        );
        let deadline = Instant::now() + Duration::from_secs(30);
        loop {
            if let Some(status) = client.0.try_wait().unwrap() {
                assert!(status.success(), "default login shell was not queryable");
                break;
            }
            assert!(Instant::now() < deadline, "default-shell client timed out");
            std::thread::sleep(Duration::from_millis(20));
        }
        let deadline = Instant::now() + Duration::from_secs(20);
        while host.0.try_wait().unwrap().is_none() {
            assert!(Instant::now() < deadline, "empty host failed to retire");
            std::thread::sleep(Duration::from_millis(50));
        }
        assert!(host.0.wait().unwrap().success());
        assert!(transport::discover(root).unwrap().is_empty());
    }

    #[test]
    fn interrupted_launch_cleanup_rejects_redirected_or_writable_directories() {
        let profile = transport::test_profile();
        let root = profile.path();
        let mut owner = Command::new("/usr/bin/true").spawn().unwrap();
        let pid = owner.id();
        assert!(owner.wait().unwrap().success());
        let staging = |suffix: char| {
            root.join(format!("{PREFIX}{pid}-{}", suffix.to_string().repeat(RANDOM_LENGTH)))
        };
        let orphan = staging('a');
        let exposed = staging('b');
        for directory in [&orphan, &exposed] {
            fs::create_dir(directory).unwrap();
            fs::set_permissions(directory, fs::Permissions::from_mode(0o700)).unwrap();
            fs::write(directory.join(PROGRAM), b"partial copy").unwrap();
        }
        fs::set_permissions(&exposed, fs::Permissions::from_mode(0o777)).unwrap();
        let other = transport::test_profile();
        fs::write(other.path().join(PROGRAM), b"unrelated").unwrap();
        let link = staging('c');
        symlink(other.path(), &link).unwrap();
        reap_interrupted_launches(root).unwrap();
        assert!(!orphan.try_exists().unwrap());
        assert!(exposed.join(PROGRAM).is_file());
        assert!(other.path().join(PROGRAM).is_file());
        assert!(transport::command(&link).is_err());
        assert!(transport::command(&exposed).is_err());
    }
}
