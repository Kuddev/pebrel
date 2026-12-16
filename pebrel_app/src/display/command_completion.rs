//! Shared command discovery and first-token completion primitives.
//!
//! This module owns no window or renderer state. Both the legacy shell and the
//! GPUI product use the same process-wide command snapshot and matching rules.

use std::path::Path;
use std::sync::{Once, OnceLock};

/// Cap on ghost-text length so a deeply nested path cannot spill across the
/// whole row and cover surrounding UI.
pub(crate) const NEBULA_GHOST_MAX: usize = 96;

/// First word of a committed command line, normalized to a program identity:
/// lowercase, without path prefix or common Windows launcher extensions.
pub(crate) fn extract_program(line: &str) -> Option<String> {
    let first = line.trim().split_whitespace().next()?;
    let base = first.trim_matches('"').rsplit(['/', '\\']).next().unwrap_or(first);
    let mut name = base.to_ascii_lowercase();
    for ext in [".exe", ".cmd", ".bat", ".ps1", ".com"] {
        if let Some(stripped) = name.strip_suffix(ext) {
            name = stripped.to_owned();
            break;
        }
    }
    (!name.is_empty()).then_some(name)
}

#[cfg(windows)]
fn nebula_pathexts() -> Vec<String> {
    std::env::var("PATHEXT")
        .unwrap_or_else(|_| ".COM;.EXE;.BAT;.CMD;.PS1".to_owned())
        .split(';')
        .filter_map(|ext| {
            let ext = ext.trim();
            if ext.is_empty() {
                None
            } else if ext.starts_with('.') {
                Some(ext.to_ascii_lowercase())
            } else {
                Some(format!(".{}", ext.to_ascii_lowercase()))
            }
        })
        .collect()
}

#[cfg(windows)]
fn nebula_command_name(path: &Path, pathexts: &[String]) -> Option<String> {
    let ext = path.extension()?.to_str()?;
    let ext = format!(".{ext}").to_ascii_lowercase();
    if !pathexts.iter().any(|known| known == &ext) {
        return None;
    }
    path.file_stem()?.to_str().filter(|name| !name.is_empty()).map(ToOwned::to_owned)
}

#[cfg(not(windows))]
fn nebula_command_name(path: &Path) -> Option<String> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let target = path.metadata().ok()?;
        if !target.is_file() || target.permissions().mode() & 0o111 == 0 {
            return None;
        }
    }
    path.file_name()?.to_str().filter(|name| !name.is_empty()).map(ToOwned::to_owned)
}

fn visit_path_commands(path_env: &std::ffi::OsStr, add: &mut dyn FnMut(String)) {
    #[cfg(windows)]
    let pathexts = nebula_pathexts();

    for dir in std::env::split_paths(path_env).filter(|dir| !dir.as_os_str().is_empty()) {
        let Ok(entries) = std::fs::read_dir(dir) else {
            continue;
        };

        for entry in entries.flatten() {
            let Ok(file_type) = entry.file_type() else {
                continue;
            };
            // Unix launchers often link to a shared executable. Keep the PATH spelling.
            let candidate = file_type.is_file() || (cfg!(unix) && file_type.is_symlink());
            if !candidate {
                continue;
            }

            #[cfg(windows)]
            let command = nebula_command_name(&entry.path(), &pathexts);
            #[cfg(not(windows))]
            let command = nebula_command_name(&entry.path());

            if let Some(command) = command {
                add(command);
            }
        }
    }
}

#[cfg(any(windows, test))]
fn windows_catalog(discover: impl FnOnce(&mut dyn FnMut(String))) -> Vec<String> {
    // Fold once per name. The first PATH spelling wins over later aliases.
    let mut commands = std::collections::BTreeMap::new();
    discover(&mut |name| {
        commands.entry(name.to_ascii_lowercase()).or_insert(name);
    });
    commands.into_values().collect()
}

fn nebula_collect_commands() -> Vec<String> {
    let path_env = std::env::var_os("PATH").unwrap_or_default();
    #[cfg(windows)]
    {
        windows_catalog(|add| {
            visit_path_commands(&path_env, add);
            visit_powershell_commands(add);
        })
    }
    #[cfg(not(windows))]
    {
        let mut commands = std::collections::BTreeSet::new();
        visit_path_commands(&path_env, &mut |name| {
            commands.insert(name);
        });
        commands.into_iter().collect()
    }
}

/// PowerShell cmdlets, functions and aliases do not appear on PATH. Collect
/// them once without loading the user's profile; failures simply leave PATH
/// commands as the available completion source.
#[cfg(windows)]
fn visit_powershell_commands(add: &mut dyn FnMut(String)) {
    let mut command = std::process::Command::new("powershell");
    command.args([
        "-NoProfile",
        "-NonInteractive",
        "-Command",
        "Get-Command -CommandType Cmdlet,Function,Alias -ErrorAction SilentlyContinue \
         | Select-Object -ExpandProperty Name",
    ]);
    visit_shell_commands(command, std::time::Duration::from_secs(10), 2 * 1024 * 1024, add);
}

#[cfg(any(windows, test))]
fn visit_shell_commands(
    command: std::process::Command,
    timeout: std::time::Duration,
    limit: usize,
    add: &mut dyn FnMut(String),
) {
    // Publish PATH entries even if a shell stalls or a descendant inherits its output.
    let Ok(output) =
        crate::platform::process_output::read_cancellable(command, timeout, limit, &|| false)
    else {
        return;
    };
    for name in String::from_utf8_lossy(&output).lines().map(str::trim).filter(|s| !s.is_empty()) {
        add(name.to_owned());
    }
}

/// Process-wide command list populated on a background thread, so discovery
/// never blocks window startup.
pub(crate) fn nebula_commands_handle() -> &'static OnceLock<Vec<String>> {
    static START: Once = Once::new();
    static COMMANDS: OnceLock<Vec<String>> = OnceLock::new();
    START.call_once(|| {
        std::thread::spawn(|| {
            let _ = COMMANDS.set(nebula_collect_commands());
        });
    });
    &COMMANDS
}

pub(crate) fn nebula_command_hint<'a>(commands: &'a [String], prefix: &str) -> Option<&'a str> {
    if prefix.is_empty() {
        return None;
    }

    #[cfg(windows)]
    let exact = commands.iter().any(|command| command.eq_ignore_ascii_case(prefix));
    #[cfg(not(windows))]
    let exact = commands.iter().any(|command| command == prefix);
    if exact {
        return None;
    }

    commands.iter().find_map(|command| {
        if command.len() <= prefix.len() || !command.is_char_boundary(prefix.len()) {
            return None;
        }
        let (head, rem) = command.split_at(prefix.len());
        #[cfg(windows)]
        let matches = head.eq_ignore_ascii_case(prefix);
        #[cfg(not(windows))]
        let matches = head == prefix;

        matches.then_some(rem)
    })
}

/// Return up to `limit` full command names extending `prefix`. An exact match
/// is placed first but does not suppress longer neighbors in the popup list.
pub(crate) fn nebula_command_hints<'a>(
    commands: &'a [String],
    prefix: &str,
    limit: usize,
) -> Vec<&'a str> {
    if prefix.is_empty() || limit == 0 {
        return Vec::new();
    }
    let mut query = pebrel_completions::command_search::CommandQuery::new(prefix);
    let mut matches: Vec<_> = commands
        .iter()
        .filter_map(|command| query.score(command).map(|score| (score, command.as_str())))
        .collect();
    matches.sort_by(|(a_score, a), (b_score, b)| {
        b_score.cmp(a_score).then(a.len().cmp(&b.len())).then(a.cmp(b))
    });
    matches.dedup_by(|a, b| a.1 == b.1);
    matches.into_iter().take(limit).map(|(_, command)| command).collect()
}

pub(crate) fn nebula_is_command_position(line: &str) -> bool {
    !line.contains([' ', '\t'])
        && !line.contains(['/', '\\'])
        && line.as_bytes().get(1) != Some(&b':')
}

pub(crate) fn nebula_path_wants_directory(line: &str) -> bool {
    let command = line.split([' ', '\t']).next().unwrap_or("");
    matches!(
        command.to_ascii_lowercase().as_str(),
        "cd" | "chdir" | "pushd" | "sl" | "set-location"
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn strings(values: &[&str]) -> Vec<String> {
        values.iter().map(|value| (*value).to_owned()).collect()
    }

    #[cfg(unix)]
    #[test]
    fn path_aliases_require_executable_regular_targets_and_keep_the_link_name() {
        use std::fs;
        use std::os::unix::fs::{PermissionsExt, symlink};

        let root = tempfile::tempdir().unwrap();
        let bin = root.path().join("bin");
        fs::create_dir(&bin).unwrap();
        for (name, mode) in [("tool", 0o755), ("data", 0o644)] {
            let path = root.path().join(name);
            fs::write(&path, b"").unwrap();
            fs::set_permissions(path, fs::Permissions::from_mode(mode)).unwrap();
        }
        symlink("../tool", bin.join("alias")).unwrap();
        symlink("alias", bin.join("chain")).unwrap();
        symlink("../data", bin.join("not-executable")).unwrap();
        symlink("missing", bin.join("broken")).unwrap();
        symlink(".", bin.join("directory")).unwrap();
        symlink("loop", bin.join("loop")).unwrap();

        let mut names = Vec::new();
        visit_path_commands(bin.as_os_str(), &mut |name| names.push(name));
        names.sort();
        assert_eq!(names, ["alias", "chain"]);
    }

    #[test]
    fn shell_probe_only_extends_path_with_complete_successful_results() {
        use std::time::{Duration, Instant};

        use crate::platform::process::test_shell_command as shell;

        let catalog = |command, timeout, limit| {
            windows_catalog(|add| {
                add("git".into());
                visit_shell_commands(command, timeout, limit, add);
            })
        };
        let timeout = Duration::from_secs(10);
        let success =
            || shell("echo Get-Item& echo GIT& echo gci", "printf 'Get-Item\nGIT\ngci\n'");
        assert_eq!(catalog(success(), timeout, 1024), ["gci", "Get-Item", "git"]);
        assert_eq!(catalog(success(), timeout, 4), ["git"]);
        let failed = shell("echo partial& exit /b 1", "printf partial; exit 1");
        assert_eq!(catalog(failed, timeout, 1024), ["git"]);

        let slow = shell("ping -n 30 127.0.0.1 >nul", "exec sleep 30");
        let started = Instant::now();
        assert_eq!(catalog(slow, Duration::from_millis(100), 1024), ["git"]);
        assert!(started.elapsed() < timeout);
    }

    #[test]
    fn windows_catalog_keeps_first_spelling_and_sorts_by_ascii_key() {
        let commands = windows_catalog(|add| {
            for name in ["Zed", "git", "GIT", "Alpha", "Git", "Get-Item", "zed", "\u{c4}", "\u{e4}"]
            {
                add(name.into());
            }
        });
        assert_eq!(commands, ["Alpha", "Get-Item", "git", "Zed", "\u{c4}", "\u{e4}"]);
    }

    #[test]
    fn program_identity_strips_paths_and_launcher_extensions() {
        assert_eq!(extract_program(r#"D:\tools\Claude.EXE --resume"#).as_deref(), Some("claude"));
        assert_eq!(extract_program("/usr/local/bin/cargo test").as_deref(), Some("cargo"));
        assert_eq!(extract_program(""), None);
    }

    #[test]
    fn exact_command_suppresses_only_the_inline_remainder() {
        let commands = strings(&["claude", "claude-agent-acp"]);
        assert_eq!(nebula_command_hint(&commands, "clau"), Some("de"));
        assert_eq!(nebula_command_hint(&commands, "claude"), None);

        #[cfg(windows)]
        assert_eq!(nebula_command_hint(&commands, "CLAUDE"), None);
    }

    #[test]
    fn popup_keeps_exact_and_longer_commands_without_duplicates() {
        let commands = strings(&["claude", "claude-agent-acp", "claude", "cargo"]);
        assert_eq!(
            nebula_command_hints(&commands, "claude", 8),
            vec!["claude", "claude-agent-acp"]
        );
        assert_eq!(nebula_command_hints(&commands, "c", 2), vec!["cargo", "claude"]);
        assert_eq!(nebula_command_hints(&strings(&["LsaIso", "lsass", "ls"]), "ls", 8)[0], "ls");
        assert!(nebula_command_hints(&commands, "", 8).is_empty());
    }

    #[test]
    fn command_and_directory_positions_are_explicit() {
        assert!(nebula_is_command_position("cargo"));
        assert!(!nebula_is_command_position("cargo test"));
        assert!(!nebula_is_command_position("./cargo"));
        assert!(nebula_path_wants_directory("cd src"));
        assert!(nebula_path_wants_directory("Set-Location src"));
        assert!(!nebula_path_wants_directory("cat src"));
    }
}
