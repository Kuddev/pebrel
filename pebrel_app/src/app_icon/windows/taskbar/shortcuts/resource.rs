//! One stable Shell resource, serialized across resident processes.

use std::io;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

pub(super) struct CurrentIcon {
    path: PathBuf,
    _lock: crate::atomic_file::LifetimeFileLock,
}

impl CurrentIcon {
    pub(super) fn acquire(directory: &Path) -> io::Result<Self> {
        let path = directory.join("app-icons").join("current.ico");
        let deadline = Instant::now() + Duration::from_secs(2);
        loop {
            if let Some(lock) = crate::atomic_file::try_lifetime_lock(&path)? {
                return Ok(Self { path, _lock: lock });
            }
            if Instant::now() >= deadline {
                return Err(io::Error::new(io::ErrorKind::TimedOut, "Taskbar icon writer is busy"));
            }
            std::thread::sleep(Duration::from_millis(20));
        }
    }

    pub(super) fn path(&self) -> &Path {
        &self.path
    }

    pub(super) fn replace(&self, bytes: &[u8]) -> io::Result<bool> {
        match std::fs::read(&self.path) {
            Ok(current) if current == bytes => return Ok(false),
            Ok(_) => {},
            Err(error) if error.kind() == io::ErrorKind::NotFound => {},
            Err(error) => return Err(error),
        }
        crate::atomic_file::write(&self.path, bytes)?;
        Ok(true)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn repeated_palettes_keep_the_shortcut_path_and_report_only_changed_bytes() {
        let directory = tempfile::tempdir().unwrap();
        let resource = CurrentIcon::acquire(directory.path()).unwrap();
        let path = resource.path().to_path_buf();
        for (bytes, changed) in [
            (b"cobalt".as_slice(), true),
            (b"cobalt".as_slice(), false),
            (b"titanium".as_slice(), true),
            (b"cobalt".as_slice(), true),
        ] {
            assert_eq!(resource.replace(bytes).unwrap(), changed);
            assert_eq!(resource.path(), path);
            assert_eq!(std::fs::read(&path).unwrap(), bytes);
        }
        drop(resource);
        let peer = CurrentIcon::acquire(directory.path()).unwrap();
        assert_eq!(peer.path(), path);
        assert!(!peer.replace(b"cobalt").unwrap());
    }

    #[test]
    fn a_peer_cannot_own_the_resource_until_the_writer_releases_it() {
        let directory = tempfile::tempdir().unwrap();
        let writer = CurrentIcon::acquire(directory.path()).unwrap();
        let path = writer.path().to_path_buf();
        assert!(crate::atomic_file::try_lifetime_lock(&path).unwrap().is_none());
        drop(writer);
        assert!(crate::atomic_file::try_lifetime_lock(&path).unwrap().is_some());
    }

    #[test]
    fn unreadable_resource_is_an_error_instead_of_an_unchanged_success() {
        let directory = tempfile::tempdir().unwrap();
        let resource = CurrentIcon::acquire(directory.path()).unwrap();
        std::fs::create_dir(resource.path()).unwrap();
        assert!(resource.replace(b"cobalt").is_err());
        assert!(resource.path().is_dir());
    }
}
