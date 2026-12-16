//! Choose automatic workspace storage from the process token.
//! Administrator snapshots are never read from ordinary writable profile files.

use std::io;
use std::path::PathBuf;
use std::sync::OnceLock;

pub(crate) fn path() -> io::Result<PathBuf> {
    if super::startup::instance::explicitly_requested() {
        return Err(io::Error::new(
            io::ErrorKind::Unsupported,
            "Independent instances do not use automatic workspace storage",
        ));
    }
    static PATH: OnceLock<PathBuf> = OnceLock::new();
    if let Some(path) = PATH.get() {
        return Ok(path.clone());
    }
    // Process identity and profile are fixed. Validate native storage once,
    // without caching a transient preparation failure or repeating ACL I/O at 1 Hz.
    let ordinary = super::dirs::data_dir().join("session.json");
    let path = select_path(super::elevation::is_elevated(), ordinary, elevated_path)?;
    let _ = PATH.set(path.clone());
    Ok(path)
}

fn elevated_path() -> io::Result<PathBuf> {
    #[cfg(windows)]
    {
        super::privileged_storage::directory(
            super::privileged_storage::Namespace::Workspaces,
            std::path::Path::new(""),
        )
        .map(|directory| directory.join("session.json"))
    }
    #[cfg(not(windows))]
    Err(io::Error::new(
        io::ErrorKind::Unsupported,
        "Administrator workspace storage requires Windows",
    ))
}

fn select_path(
    elevated: io::Result<bool>,
    ordinary: PathBuf,
    protected: impl FnOnce() -> io::Result<PathBuf>,
) -> io::Result<PathBuf> {
    if elevated? { protected() } else { Ok(ordinary) }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ordinary_and_administrator_workspaces_have_distinct_owners() {
        let ordinary = PathBuf::from("ordinary/session.json");
        let protected = PathBuf::from("protected/session.json");
        assert_eq!(
            select_path(Ok(false), ordinary.clone(), || panic!(
                "ordinary process requested administrator storage"
            ))
            .unwrap(),
            ordinary
        );
        assert_eq!(
            select_path(Ok(true), ordinary.clone(), || Ok(protected.clone())).unwrap(),
            protected
        );
        assert_ne!(ordinary, protected);
    }

    #[test]
    fn failed_token_or_protected_store_never_falls_back_to_ordinary_files() {
        let ordinary = PathBuf::from("ordinary/session.json");
        let denied = || io::Error::new(io::ErrorKind::PermissionDenied, "synthetic denied");
        assert_eq!(
            select_path(Err(denied()), ordinary.clone(), || panic!(
                "failed identity selected a store"
            ))
            .unwrap_err()
            .kind(),
            io::ErrorKind::PermissionDenied
        );
        assert_eq!(
            select_path(Ok(true), ordinary, || Err(denied())).unwrap_err().kind(),
            io::ErrorKind::PermissionDenied
        );
    }
}
