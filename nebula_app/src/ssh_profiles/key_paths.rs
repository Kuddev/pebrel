//! Key selection preserves native path identity before authentication starts.
use std::ffi::OsString;
use std::path::Path;

pub(crate) fn identity(path: &Path) -> OsString {
    if let Some(text) = path.to_str() {
        let bytes = text.as_bytes();
        let windows_path = text.starts_with("\\\\")
            || bytes.len() >= 3
                && bytes[0].is_ascii_alphabetic()
                && bytes[1] == b':'
                && matches!(bytes[2], b'/' | b'\\');
        if cfg!(windows) || windows_path {
            return text.to_lowercase().into();
        }
    }
    path.as_os_str().to_os_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(unix)]
    #[test]
    fn unix_keys_with_different_case_or_native_bytes_remain_distinct() {
        use std::os::unix::ffi::OsStrExt;
        assert_ne!(
            identity(Path::new("/keys/Production")),
            identity(Path::new("/keys/production"))
        );
        let first = Path::new(std::ffi::OsStr::from_bytes(b"/keys/\xff"));
        let second = Path::new(std::ffi::OsStr::from_bytes(b"/keys/\xfe"));
        assert_ne!(identity(first), identity(second));
        assert_eq!(identity(first), first.as_os_str());
    }

    #[test]
    fn explicit_windows_key_paths_keep_the_existing_case_equivalence() {
        assert_eq!(identity(Path::new(r"C:\Keys\ID_RSA")), identity(Path::new(r"c:\keys\id_rsa")));
        assert_eq!(identity(Path::new("same-key")), identity(Path::new("same-key")));
    }
}
