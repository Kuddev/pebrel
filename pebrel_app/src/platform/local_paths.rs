//! Native host and drive observations used when resolving local file links.
//! URI parsing and the decision to open a link remain in the file-link layer.

/// Canonical native path with Windows extended prefixes normalized for identities.
pub(crate) fn canonical(path: &std::path::Path) -> std::io::Result<std::path::PathBuf> {
    let path = std::fs::canonicalize(path)?;
    #[cfg(windows)]
    {
        let text = path.to_string_lossy();
        if let Some(unc) = text.strip_prefix(r"\\?\UNC\") {
            return Ok(std::path::PathBuf::from(format!(r"\\{unc}")));
        }
        if let Some(local) = text.strip_prefix(r"\\?\") {
            return Ok(std::path::PathBuf::from(local));
        }
    }
    Ok(path)
}

pub(crate) fn completion_case_sensitive() -> bool {
    !cfg!(windows)
}

pub(crate) fn completion_spelling(
    path: &str,
    syntax: pebrel_completions::command_context::ShellSyntax,
) -> String {
    use pebrel_completions::command_context::ShellSyntax;
    // PowerShell 5.1 给原生程序重建 argv 时，也会误解带空格目录尾部的反斜杠。
    if cfg!(windows)
        && (matches!(syntax, ShellSyntax::Posix | ShellSyntax::Cmd)
            || syntax == ShellSyntax::PowerShell && path.chars().any(char::is_whitespace))
    {
        path.replace('\\', "/")
    } else {
        path.to_owned()
    }
}

/// Determine the desktop host's system volume using its own OS environment.
pub(crate) fn is_system_mount(mount: &std::path::Path) -> bool {
    if cfg!(target_os = "windows") {
        let drive = std::env::var("SystemDrive").ok();
        drive.is_some_and(|drive| {
            mount.to_string_lossy().trim_end_matches(['\\', '/']).eq_ignore_ascii_case(&drive)
        })
    } else {
        mount == std::path::Path::new("/")
    }
}

/// Match the machine names supplied by the native terminal environment.
pub(crate) fn matches_hostname(host: &str) -> bool {
    #[cfg(windows)]
    if std::env::var("COMPUTERNAME").is_ok_and(|name| name.eq_ignore_ascii_case(host)) {
        return true;
    }
    #[cfg(unix)]
    {
        for variable in ["HOSTNAME", "HOST"] {
            if std::env::var(variable).is_ok_and(|name| name.eq_ignore_ascii_case(host)) {
                return true;
            }
        }
        if system_hostname().is_some_and(|name| name.eq_ignore_ascii_case(host)) {
            return true;
        }
    }
    false
}

/// Whether a Windows drive is mounted; Unix paths never imply a Windows drive.
pub(crate) fn drive_exists(letter: char) -> bool {
    #[cfg(windows)]
    {
        letter.is_ascii_alphabetic() && std::path::Path::new(&format!("{letter}:\\")).exists()
    }
    #[cfg(not(windows))]
    {
        let _ = letter;
        false
    }
}

/// Whether `symlink_metadata` / unfollowed handle metadata describes a symlink
/// or Windows reparse point (including directory junctions).
pub(crate) fn is_symlink_or_reparse(metadata: &std::fs::Metadata) -> bool {
    #[cfg(unix)]
    {
        metadata.file_type().is_symlink()
    }
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        const FILE_ATTRIBUTE_REPARSE_POINT: u32 = 0x0400;
        metadata.file_type().is_symlink()
            || (metadata.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT != 0)
    }
}

/// Open a regular file for reading without following a leaf symlink or Windows
/// reparse point, closing the check-to-open race on the final path component.
pub(crate) fn open_regular_file_no_follow(
    path: &std::path::Path,
) -> std::io::Result<std::fs::File> {
    #[cfg(unix)]
    let file = {
        use std::os::unix::fs::OpenOptionsExt;
        std::fs::OpenOptions::new().read(true).custom_flags(libc::O_NOFOLLOW).open(path)?
    };
    #[cfg(windows)]
    let file = {
        use std::os::windows::fs::OpenOptionsExt;
        const FILE_FLAG_OPEN_REPARSE_POINT: u32 = 0x0020_0000;
        std::fs::OpenOptions::new()
            .read(true)
            .custom_flags(FILE_FLAG_OPEN_REPARSE_POINT)
            .open(path)?
    };
    let metadata = file.metadata()?;
    if !metadata.is_file() || is_symlink_or_reparse(&metadata) {
        return Err(std::io::Error::new(
            std::io::ErrorKind::InvalidInput,
            "not a regular non-reparse file",
        ));
    }
    Ok(file)
}

#[cfg(unix)]
fn system_hostname() -> Option<String> {
    let mut buffer = [0u8; 256];
    // SAFETY: the writable buffer has the exact length passed to gethostname.
    // Decoding below also rejects an unterminated or invalid UTF-8 response.
    if unsafe { libc::gethostname(buffer.as_mut_ptr().cast(), buffer.len()) } != 0 {
        return None;
    }
    hostname_from_buffer(&buffer).map(str::to_owned)
}

#[cfg(any(unix, test))]
fn hostname_from_buffer(buffer: &[u8]) -> Option<&str> {
    let end = buffer.iter().position(|&byte| byte == 0)?;
    let name = std::str::from_utf8(&buffer[..end]).ok()?;
    (!name.is_empty()).then_some(name)
}

/// Synthetic filesystem alias creation for tests; permission policy stays in
/// the test caller so a Windows runner cannot silently hide other failures.
#[cfg(test)]
pub(crate) fn symlink_file_for_test(
    target: &std::path::Path,
    link: &std::path::Path,
) -> std::io::Result<()> {
    #[cfg(unix)]
    {
        std::os::unix::fs::symlink(target, link)
    }
    #[cfg(windows)]
    {
        std::os::windows::fs::symlink_file(target, link)
    }
}

/// Directory aliases use a distinct Windows API from file aliases.
#[cfg(test)]
pub(crate) fn symlink_directory_for_test(
    target: &std::path::Path,
    link: &std::path::Path,
) -> std::io::Result<()> {
    #[cfg(unix)]
    {
        std::os::unix::fs::symlink(target, link)
    }
    #[cfg(windows)]
    {
        std::os::windows::fs::symlink_dir(target, link)
    }
}

#[cfg(test)]
mod tests {
    use super::hostname_from_buffer;

    #[cfg(windows)]
    #[test]
    fn completion_directory_quotes_survive_native_cmd_and_powershell_arguments() {
        use pebrel_completions::command_context::{CommandContext, ShellSyntax};
        use std::os::windows::process::CommandExt;
        let root = tempfile::tempdir().unwrap();
        let repo = root.path().join("repo name");
        std::fs::create_dir(&repo).unwrap();
        assert!(
            std::process::Command::new("git")
                .args(["init", "-q"])
                .current_dir(&repo)
                .status()
                .unwrap()
                .success()
        );
        for (shell, syntax) in
            [("cmd.exe", ShellSyntax::Cmd), ("powershell.exe", ShellSyntax::PowerShell)]
        {
            let input = CommandContext::parse("git -C re", 9, syntax).unwrap();
            let path = super::completion_spelling("repo name\\", syntax);
            let candidate = input.candidate(&path).unwrap();
            let line = format!("git -C {} rev-parse --is-inside-work-tree", candidate.value);
            let mut command = std::process::Command::new(shell);
            command.current_dir(root.path());
            if syntax == ShellSyntax::Cmd {
                command.args(["/d", "/c"]).raw_arg(&line);
            } else {
                command.args(["-NoProfile", "-NonInteractive", "-Command", &line]);
            }
            let output = crate::platform::process_output::read_cancellable(
                command,
                std::time::Duration::from_secs(15),
                8192,
                &|| false,
            )
            .unwrap();
            assert_eq!(std::str::from_utf8(&output).unwrap().trim(), "true", "{shell}: {line}");
        }
    }

    #[test]
    fn hostname_decoding_stops_at_the_native_terminator() {
        assert_eq!(hostname_from_buffer(b"workstation\0unused"), Some("workstation"));
    }

    #[test]
    fn hostname_decoding_rejects_incomplete_or_invalid_native_data() {
        assert_eq!(hostname_from_buffer(b"unterminated"), None);
        assert_eq!(hostname_from_buffer(b"\xff\0"), None);
        assert_eq!(hostname_from_buffer(b"\0"), None);
        assert_eq!(hostname_from_buffer(b""), None);
    }

    #[test]
    fn open_regular_file_no_follow_accepts_plain_files_and_rejects_symlinks() {
        let dir = tempfile::tempdir().unwrap();
        let plain = dir.path().join("plain.jsonl");
        std::fs::write(&plain, b"{}\n").unwrap();
        assert!(super::open_regular_file_no_follow(&plain).is_ok());
        assert!(super::open_regular_file_no_follow(dir.path()).is_err());

        let link = dir.path().join("linked.jsonl");
        if let Err(error) = super::symlink_file_for_test(&plain, &link) {
            #[cfg(windows)]
            if error.raw_os_error() == Some(1314) {
                return;
            }
            panic!("file symlink fixture: {error}");
        }
        let link_meta = std::fs::symlink_metadata(&link).unwrap();
        assert!(super::is_symlink_or_reparse(&link_meta));
        assert!(super::open_regular_file_no_follow(&link).is_err());
    }
}
