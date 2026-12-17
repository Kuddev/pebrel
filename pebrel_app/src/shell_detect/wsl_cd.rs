//! Translate WSL 1 `/mnt/<drive>` startup paths to Windows drive paths for `wsl.exe --cd`.
//!
//! WSL 1's `/init` can spin at 100% CPU when `wsl.exe --cd` receives a mounted Linux
//! path such as `/mnt/c/...`, whereas passing the equivalent Windows path (`C:\...`)
//! lands in the same guest directory and stays idle (#1290).

use std::borrow::Cow;
use std::path::Path;

use super::{WslDistribution, wsl_launch};

/// Map a standard WSL automount path (`/mnt/<drive>[/...]`) to its Windows drive path.
///
/// Rejects relative segments (`.` / `..`), duplicate slashes, backslashes, colons,
/// quotes, and control characters so a Linux path can never escape or change meaning
/// when handed to `wsl.exe --cd`.
pub(super) fn mounted_drive_windows_path(guest: &str) -> Option<String> {
    if guest.chars().any(char::is_control) {
        return None;
    }
    let suffix = guest.strip_prefix("/mnt/")?;
    let mut bytes = suffix.bytes();
    let drive = bytes.next()?;
    if !drive.is_ascii_alphabetic() {
        return None;
    }
    let rest = match bytes.next() {
        None => "",
        Some(b'/') => &suffix[2..],
        Some(_) => return None,
    };
    let rest = rest.trim_end_matches('/');
    let drive = drive.to_ascii_uppercase() as char;
    if rest.is_empty() {
        return Some(format!("{drive}:\\"));
    }
    let mut path = format!("{drive}:");
    for segment in rest.split('/') {
        if segment.is_empty() || matches!(segment, "." | "..") || segment.contains(['\\', '"', ':'])
        {
            return None;
        }
        path.push('\\');
        path.push_str(segment);
    }
    Some(path)
}

pub(super) fn effective_wsl_cd<'a>(program: &str, args: &[String], cwd: &'a str) -> Cow<'a, str> {
    effective_wsl_cd_with(
        program,
        args,
        cwd,
        crate::platform::shell::default_wsl_distro,
        crate::platform::shell::is_wsl1_distro,
        |host_path| Path::new(host_path).is_dir(),
    )
}

/// Returns `Some(windows_path)` only when `cwd` is a WSL 1 `/mnt/<drive>` directory
/// that resolves to an existing host directory.
pub(crate) fn wsl1_host_cd_path(program: &str, args: &[String], cwd: &str) -> Option<String> {
    match effective_wsl_cd(program, args, cwd) {
        Cow::Owned(host_path) => Some(host_path),
        Cow::Borrowed(_) => None,
    }
}

fn target_wsl_distro(
    program: &str,
    args: &[String],
    default_distro: impl FnOnce() -> Option<String>,
) -> Option<String> {
    let launch = wsl_launch(program, args)?;
    match launch.distribution {
        WslDistribution::Name(name) => Some(name.to_owned()),
        WslDistribution::Id(id) => Some(id.to_owned()),
        WslDistribution::Default => default_distro(),
        WslDistribution::System => None,
    }
}

fn effective_wsl_cd_with<'a>(
    program: &str,
    args: &[String],
    cwd: &'a str,
    default_distro: impl FnOnce() -> Option<String>,
    is_wsl1: impl FnOnce(&str) -> bool,
    host_dir_exists: impl FnOnce(&str) -> bool,
) -> Cow<'a, str> {
    if !cwd.starts_with("/mnt/") {
        return Cow::Borrowed(cwd);
    }
    let Some(distro) = target_wsl_distro(program, args, default_distro) else {
        return Cow::Borrowed(cwd);
    };
    if !is_wsl1(&distro) {
        return Cow::Borrowed(cwd);
    }
    match mounted_drive_windows_path(cwd) {
        Some(host_path) if host_dir_exists(&host_path) => Cow::Owned(host_path),
        _ => Cow::Borrowed(cwd),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn owned(items: &[&str]) -> Vec<String> {
        items.iter().map(|item| (*item).to_owned()).collect()
    }

    #[test]
    fn mounted_drive_windows_path_maps_only_clean_drive_paths() {
        assert_eq!(mounted_drive_windows_path("/mnt/c").as_deref(), Some(r"C:\"));
        assert_eq!(mounted_drive_windows_path("/mnt/c/").as_deref(), Some(r"C:\"));
        assert_eq!(
            mounted_drive_windows_path("/mnt/c/Windows/System32").as_deref(),
            Some(r"C:\Windows\System32")
        );
        assert_eq!(
            mounted_drive_windows_path("/mnt/d/My Projects/app/").as_deref(),
            Some(r"D:\My Projects\app")
        );
        for rejected in [
            "/home/alice",
            "/mnt",
            "/mnt/",
            "/mnt/cat/foo",
            "/mnt/1/foo",
            "/mnt/c/foo/../bar",
            "/mnt/c/foo/./bar",
            "/mnt/c/foo//bar",
            "/mnt/c/foo\\bar",
            "/mnt/c/foo:bar",
            "/mnt/c/foo\"bar",
            "/mnt/c/foo\nbar",
        ] {
            assert_eq!(mounted_drive_windows_path(rejected), None, "{rejected:?}");
        }
    }

    #[test]
    fn wsl1_maps_existing_mounted_directories_without_touching_wsl2_or_linux_paths() {
        let debian = owned(&["-d", "Debian", "-u", "alice"]);
        let wsl1 = |distro: &str| distro.eq_ignore_ascii_case("Debian");
        let existing =
            |path: &str| matches!(path, r"C:\" | r"C:\Windows\System32" | r"D:\My Projects\app");

        assert_eq!(
            effective_wsl_cd_with(
                "wsl.exe",
                &debian,
                "/mnt/c/Windows/System32",
                || None,
                wsl1,
                existing,
            )
            .as_ref(),
            r"C:\Windows\System32"
        );
        assert_eq!(
            effective_wsl_cd_with("wsl.exe", &debian, "/mnt/c/", || None, wsl1, existing).as_ref(),
            r"C:\"
        );
        // Trailing slash is stripped so quoting `"D:\My Projects\app"` never ends with `\"`.
        let spaced = effective_wsl_cd_with(
            "wsl.exe",
            &debian,
            "/mnt/d/My Projects/app/",
            || None,
            wsl1,
            existing,
        );
        assert_eq!(spaced.as_ref(), r"D:\My Projects\app");
        assert_eq!(super::super::wsl_raw_arg(&spaced).as_deref(), Some(r#""D:\My Projects\app""#));

        // Default distribution resolves through the registry callback too.
        assert_eq!(
            effective_wsl_cd_with(
                "wsl.exe",
                &[],
                "/mnt/c/Windows/System32",
                || Some("Debian".into()),
                wsl1,
                existing,
            )
            .as_ref(),
            r"C:\Windows\System32"
        );

        // Non-existent host directory, non-mounted Linux path, and WSL 2 stay untouched.
        assert_eq!(
            effective_wsl_cd_with(
                "wsl.exe",
                &debian,
                "/mnt/c/does-not-exist",
                || None,
                wsl1,
                existing,
            )
            .as_ref(),
            "/mnt/c/does-not-exist"
        );
        assert_eq!(
            effective_wsl_cd_with("wsl.exe", &debian, "/home/alice", || None, wsl1, existing)
                .as_ref(),
            "/home/alice"
        );
        let ubuntu = owned(&["-d", "Ubuntu"]);
        assert_eq!(
            effective_wsl_cd_with(
                "wsl.exe",
                &ubuntu,
                "/mnt/c/Windows/System32",
                || None,
                wsl1,
                existing,
            )
            .as_ref(),
            "/mnt/c/Windows/System32"
        );
    }

    #[test]
    fn wsl1_cd_preserves_distro_user_and_legacy_guid_arguments() {
        let args = owned(&["-d", "Debian", "-u", "alice", "--cd", "/old"]);
        let target = effective_wsl_cd_with(
            "wsl.exe",
            &args,
            "/mnt/c/Windows/System32",
            || None,
            |distro| distro == "Debian",
            |path| path == r"C:\Windows\System32",
        );
        let updated =
            super::super::wsl_args_with_directory("wsl.exe", &args, Some(&target)).unwrap();
        assert_eq!(updated, ["--cd", r"C:\Windows\System32", "-d", "Debian", "-u", "alice"]);

        let guid = owned(&["{12345678-1234-1234-1234-123456789abc}"]);
        let guid_target = effective_wsl_cd_with(
            "wsl.exe",
            &guid,
            "/mnt/c/Windows/System32",
            || None,
            |distro| distro == "{12345678-1234-1234-1234-123456789abc}",
            |path| path == r"C:\Windows\System32",
        );
        let guid_updated =
            super::super::wsl_args_with_directory("wsl.exe", &guid, Some(&guid_target)).unwrap();
        assert_eq!(
            guid_updated,
            ["{12345678-1234-1234-1234-123456789abc}", "--cd", r"C:\Windows\System32"]
        );
    }
}
