//! Materialize the standalone bridge for provider commands that outlive an AppImage mount.

use std::fmt::Write as _;
use std::fs::{self, DirBuilder, File, Metadata, OpenOptions, Permissions};
use std::io::{self, Read as _, Write as _};
use std::os::unix::fs::{
    DirBuilderExt as _, MetadataExt as _, OpenOptionsExt as _, PermissionsExt as _,
};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};

use sha2::{Digest as _, Sha256};

type Identity = (u64, u64, i64, i64);

fn identity(metadata: &Metadata) -> Identity {
    (metadata.dev(), metadata.ino(), metadata.ctime(), metadata.ctime_nsec())
}

pub(crate) fn provider_helper(executable: &Path, helper: PathBuf) -> io::Result<PathBuf> {
    static MOUNTED: OnceLock<bool> = OnceLock::new();
    if !MOUNTED.get_or_init(|| {
        super::image_for(
            executable,
            std::env::var_os("APPIMAGE").as_deref().map(Path::new),
            std::env::var_os("APPDIR").as_deref().map(Path::new),
        )
        .is_some()
    }) {
        return Ok(helper);
    }

    // The mounted package is immutable. Recheck a replaced or deleted destination,
    // while repeated configuration inspections only need its inode change time.
    static INSTALLED: Mutex<Option<(PathBuf, Identity)>> = Mutex::new(None);
    let mut installed = INSTALLED.lock().unwrap_or_else(|error| error.into_inner());
    if let Some((path, previous)) = installed.as_ref()
        && fs::symlink_metadata(path).is_ok_and(|meta| identity(&meta) == *previous)
    {
        return Ok(path.clone());
    }
    let data = std::env::var_os("XDG_DATA_HOME").map(PathBuf::from);
    let home = crate::platform::dirs::home_dir();
    let (path, stamp) = install(data.as_deref(), home.as_deref(), &helper)?;
    *installed = Some((path.clone(), stamp));
    Ok(path)
}

fn owned(metadata: &Metadata) -> bool {
    // SAFETY: geteuid has no arguments or preconditions.
    metadata.uid() == unsafe { libc::geteuid() } && metadata.mode() & 0o022 == 0
}

fn ensure_directory(path: &Path) -> io::Result<()> {
    match DirBuilder::new().mode(0o700).create(path) {
        Ok(()) => {},
        Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {},
        Err(error) => return Err(error),
    }
    let meta = fs::symlink_metadata(path)?;
    if !meta.is_dir() || !owned(&meta) {
        return Err(io::Error::new(
            io::ErrorKind::PermissionDenied,
            "hook data directory is not user-owned or is writable by others",
        ));
    }
    Ok(())
}

fn existing(path: &Path, bytes: &[u8]) -> io::Result<Option<Identity>> {
    let file = match OpenOptions::new()
        .read(true)
        .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK)
        .open(path)
    {
        Ok(file) => file,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(error) => return Err(error),
    };
    let meta = file.metadata()?;
    if meta.is_file()
        && owned(&meta)
        && meta.mode() & 0o100 != 0
        && meta.len() == bytes.len() as u64
    {
        let mut previous = Vec::with_capacity(bytes.len());
        file.take(bytes.len() as u64 + 1).read_to_end(&mut previous)?;
        if previous == bytes {
            return Ok(Some(identity(&meta)));
        }
    }
    Err(io::Error::new(
        io::ErrorKind::InvalidData,
        "existing AppImage hook helper differs from its packaged content",
    ))
}

fn data_directory(data: Option<&Path>, home: Option<&Path>) -> io::Result<PathBuf> {
    let fallback = home.map(|home| home.join(".local/share"));
    for path in data.into_iter().chain(fallback.as_deref()) {
        if !path.is_absolute() || path.to_str().is_none() {
            continue;
        }
        DirBuilder::new().recursive(true).mode(0o700).create(path)?;
        let directory = path.canonicalize()?;
        if directory.to_str().is_some() {
            return Ok(directory);
        }
    }
    Err(io::Error::new(
        io::ErrorKind::InvalidData,
        "XDG_DATA_HOME and HOME provide no absolute UTF-8 path for provider hook commands",
    ))
}

fn install(
    data: Option<&Path>,
    home: Option<&Path>,
    source: &Path,
) -> io::Result<(PathBuf, Identity)> {
    let mut directory = data_directory(data, home)?;
    let bytes = fs::read(source)?;
    let mut digest = String::with_capacity(64);
    for byte in Sha256::digest(&bytes) {
        let _ = write!(digest, "{byte:02x}");
    }
    if !owned(&directory.metadata()?) {
        return Err(io::Error::new(
            io::ErrorKind::PermissionDenied,
            "user data directory is writable by another user",
        ));
    }
    for component in ["pebrel", "appimage-hooks", &digest] {
        directory.push(component);
        ensure_directory(&directory)?;
    }
    let path = directory.join("pebrel-hook");
    if let Some(stamp) = existing(&path, &bytes)? {
        return Ok((path, stamp));
    }
    let mut temporary = tempfile::NamedTempFile::new_in(&directory)?;
    temporary.write_all(&bytes)?;
    temporary.as_file().set_permissions(Permissions::from_mode(0o700))?;
    temporary.as_file().sync_all()?;
    let stamp = match temporary.persist_noclobber(&path) {
        Ok(file) => {
            File::open(&directory)?.sync_all()?;
            identity(&file.metadata()?)
        },
        Err(error) if error.error.kind() == io::ErrorKind::AlreadyExists => {
            existing(&path, &bytes)?.ok_or_else(|| {
                io::Error::new(
                    io::ErrorKind::NotFound,
                    "AppImage hook helper was removed during installation",
                )
            })?
        },
        Err(error) => return Err(error.error),
    };
    Ok((path, stamp))
}

#[cfg(test)]
mod tests;
