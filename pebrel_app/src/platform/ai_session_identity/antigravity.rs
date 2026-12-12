//! Find the foreground Antigravity conversation when its hook has not reported an ID.
//!
//! Antigravity CLI does not fire `SessionStart` when resuming an idle session or
//! selecting a conversation interactively, but every live foreground process
//! holds an open disk lock at `~/.gemini/antigravity-cli/presence/<uuid>.lock`.
//! Inspect only open handles belonging to pane-owned Antigravity processes and
//! fail closed whenever more than one distinct presence lock is open.

use std::process::Command;

pub(super) const RECORD_MARKER: &str = "antigravity_presence";

const PROBE_SCRIPT: &str = r###"
pane="$1"
instance="$2"
for proc in /proc/[0-9]*; do
    pid=${proc##*/}
    IFS= read -r comm < "$proc/comm" 2>/dev/null || continue
    case "$comm" in
        agy|agy.exe|antigravity|antigravity.exe|antigravity-cli) ;;
        *) continue ;;
    esac
    # The pane environment is inherited by background jobs on the same terminal.
    IFS= read -r stat < "$proc/stat" 2>/dev/null || continue
    IFS=' ' read -r state ppid pgrp sid tty tpgid rest <<EOF
${stat##*) }
EOF
    [ "${tty:-0}" -ne 0 ] && [ "${pgrp:-0}" -gt 0 ] && [ "$pgrp" = "$tpgid" ] || continue
    [ -r "$proc/environ" ] || continue
    environment=$(tr "\0" "\n" < "$proc/environ" 2>/dev/null || true)
    pane_id=$(printf '%s\n' "$environment" | sed -n "s/^PEBREL_PANE_ID=//p" | head -n 1)
    if [ "$pane_id" != "$pane" ]; then
        pane_id=$(printf '%s\n' "$environment" | sed -n "s/^NEBULA_PANE_ID=//p" | head -n 1)
    fi
    process_id=$(printf '%s\n' "$environment" | sed -n "s/^PEBREL_PROCESS_ID=//p" | head -n 1)
    [ "$pane_id" = "$pane" ] && [ "$process_id" = "$instance" ] || continue
    guest_home=$(printf '%s\n' "$environment" | sed -n "s/^HOME=//p" | head -n 1)
    [ -n "$guest_home" ] || continue
    case "$guest_home" in
        /*) ;;
        *) guest_home="$proc/cwd/$guest_home" ;;
    esac
    presence_root=$(CDPATH= cd -P "$guest_home/.gemini/antigravity-cli/presence" 2>/dev/null && pwd -P) || continue
    for fd in "$proc"/fd/*; do
        link=$(readlink "$fd" 2>/dev/null || true)
        case "$link" in
            "$presence_root"/*.lock)
                rel=${link#"$presence_root"/}
                case "$rel" in
                    */*) continue ;;
                esac
                [ -f "$fd" ] || continue
                printf '%s\t%s\t%s\t%s\n' "$pid" "${fd##*/}" "$link" "antigravity_presence"
                ;;
        esac
    done
done
"###;

/// Verified foreground conversation lock held by a pane-owned Antigravity process.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct AntigravitySession {
    pub pid: u32,
    pub session_id: String,
    pub annotation: Option<String>,
}

/// Distinct Antigravity presence locks verified against processes in this pane.
#[derive(Debug, PartialEq, Eq)]
pub(crate) struct AntigravityPresence(Vec<AntigravitySession>);

impl AntigravityPresence {
    #[cfg(all(test, feature = "gpui-test-support"))]
    pub(crate) fn from_test_records(output: &str) -> Self {
        parse_probe_output(output).expect("fixture must include a valid Antigravity presence lock")
    }

    pub(crate) fn with_annotation(mut self, read: impl FnOnce(&str) -> Option<String>) -> Self {
        if let [session] = self.0.as_mut_slice() {
            session.annotation = read(&session.session_id);
        }
        self
    }

    /// Only a single distinct presence lock identifies the active conversation.
    /// Multiple distinct locks fail closed as ambiguous rather than guessing.
    pub(crate) fn unique(mut self) -> Option<AntigravitySession> {
        if self.0.len() == 1 { self.0.pop() } else { None }
    }
}

#[cfg(any(windows, target_os = "macos"))]
pub(super) fn presence_root() -> Option<std::path::PathBuf> {
    let root = crate::platform::antigravity_annotations::directory()?.join("presence");
    std::fs::canonicalize(root).ok()
}

pub(super) fn parse_probe_output(output: &str) -> Option<AntigravityPresence> {
    let mut candidates: Vec<AntigravitySession> = Vec::new();
    for line in output.lines() {
        let mut fields = line.splitn(4, '\t');
        let Some(pid) = fields.next().and_then(|value| value.parse::<u32>().ok()) else {
            continue;
        };
        let Some(_fd) = fields.next().and_then(|value| value.parse::<u32>().ok()) else {
            continue;
        };
        let Some(link) = fields.next() else { continue };
        let Some(marker) = fields.next() else { continue };
        if pid == 0 || marker != RECORD_MARKER {
            continue;
        }
        let Some(id) = crate::session::antigravity_presence_lock_id(link) else {
            continue;
        };
        if !candidates.iter().any(|existing| existing.session_id == id) {
            candidates.push(AntigravitySession {
                pid,
                session_id: id.to_owned(),
                annotation: None,
            });
        }
    }
    (!candidates.is_empty()).then_some(AntigravityPresence(candidates))
}

pub(super) fn probe_wsl(
    distro: Option<&str>,
    user: Option<&str>,
    pane_id: &str,
    instance: &str,
) -> Option<AntigravityPresence> {
    let mut command = Command::new("wsl.exe");
    command.args(super::wsl_probe_args_for(PROBE_SCRIPT, distro, user, pane_id, instance));
    crate::platform::process::hidden_command(&mut command);
    parse_probe_output(&String::from_utf8_lossy(&super::run_probe_output(command)?))
}

#[cfg(target_os = "linux")]
pub(super) fn probe_local_proc(
    pane_id: &str,
    instance: &str,
    shell_pid: u32,
) -> Option<AntigravityPresence> {
    use super::super::process_snapshot::{is_antigravity_process_name, linux_process};
    use super::{MAX_PROBE_OUTPUT, MAX_PROBE_RECORDS, PROBE_TIMEOUT};
    use std::ffi::OsStr;
    use std::os::unix::ffi::OsStrExt as _;
    use std::time::Instant;

    let terminal = linux_process(shell_pid)?.terminal;
    if !terminal.is_attached() {
        return None;
    }
    let deadline = Instant::now() + PROBE_TIMEOUT;
    let mut output = String::new();
    let mut records = 0;
    for entry in std::fs::read_dir("/proc").ok()?.flatten() {
        if Instant::now() >= deadline {
            return None;
        }
        let name = entry.file_name();
        let Some(pid) = name.to_str().and_then(|name| name.parse::<u32>().ok()) else {
            continue;
        };
        let proc_dir = entry.path();
        let Ok(comm) = std::fs::read_to_string(proc_dir.join("comm")) else { continue };
        if !is_antigravity_process_name(comm.trim()) {
            continue;
        }
        if linux_process(pid)
            .is_none_or(|process| process.terminal != terminal || !process.in_foreground)
        {
            continue;
        }
        let Ok(environment) = std::fs::read(proc_dir.join("environ")) else { continue };
        if !super::environment_has_value(&environment, b"PEBREL_PANE_ID", pane_id.as_bytes())
            && !super::environment_has_value(&environment, b"NEBULA_PANE_ID", pane_id.as_bytes())
        {
            continue;
        }
        if !super::environment_has_value(
            &environment,
            crate::agent_env::PROCESS_ENV.as_bytes(),
            instance.as_bytes(),
        ) {
            continue;
        }
        let Some(home_bytes) = super::environment_value(&environment, b"HOME") else {
            continue;
        };
        let home = std::path::PathBuf::from(OsStr::from_bytes(home_bytes));
        let Ok(presence_root) = proc_dir
            .join("cwd")
            .join(home)
            .join(".gemini")
            .join("antigravity-cli")
            .join("presence")
            .canonicalize()
        else {
            continue;
        };
        let Ok(fds) = std::fs::read_dir(proc_dir.join("fd")) else { continue };
        scan_descriptors(
            fds,
            || Instant::now() >= deadline,
            |fd| {
                let fd_path = fd.path();
                let Ok(link) = std::fs::read_link(&fd_path) else { return Some(()) };
                if link.parent() != Some(presence_root.as_path()) {
                    return Some(());
                }
                if link.to_str().and_then(crate::session::antigravity_presence_lock_id).is_none() {
                    return Some(());
                }
                if !std::fs::metadata(&fd_path).is_ok_and(|meta| meta.is_file()) {
                    return Some(());
                }
                let Some(fd_number) = fd.file_name().to_string_lossy().parse::<u32>().ok() else {
                    return Some(());
                };
                use std::fmt::Write as _;
                let _ = writeln!(output, "{pid}\t{fd_number}\t{}\t{RECORD_MARKER}", link.display());
                records += 1;
                (records < MAX_PROBE_RECORDS && output.len() < MAX_PROBE_OUTPUT).then_some(())
            },
        )?;
    }
    parse_probe_output(&output)
}

#[cfg(target_os = "linux")]
fn scan_descriptors<T>(
    entries: impl Iterator<Item = std::io::Result<T>>,
    mut expired: impl FnMut() -> bool,
    mut inspect: impl FnMut(T) -> Option<()>,
) -> Option<()> {
    for entry in entries {
        if expired() {
            return None;
        }
        if let Ok(entry) = entry {
            inspect(entry)?;
        }
    }
    // The final entry may have consumed the remaining time.
    (!expired()).then_some(())
}

#[cfg(test)]
mod tests {
    use super::*;

    const FIRST_ID: &str = "01a079fa-4a9b-7d93-8a4a-4a7a9edaf247";
    const SECOND_ID: &str = "01a079f7-7e36-7232-882b-f06d3bde9df8";

    #[cfg(target_os = "linux")]
    #[test]
    fn deadline_discards_partial_results_inside_one_process() {
        for descriptors in [1, 3] {
            let visited = std::cell::Cell::new(0);
            let result = scan_descriptors(
                (0..descriptors).map(Ok),
                || visited.get() >= 1,
                |_| {
                    visited.set(visited.get() + 1);
                    Some(())
                },
            );
            assert_eq!(result, None);
            assert_eq!(visited.get(), 1);
        }
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn scan_skips_unreadable_descriptors_within_the_budget() {
        let entries = [Ok(4), Err(std::io::ErrorKind::NotFound.into()), Ok(7)];
        let mut visited = Vec::new();
        let result = scan_descriptors(
            entries.into_iter(),
            || false,
            |fd| {
                visited.push(fd);
                Some(())
            },
        );
        assert_eq!(result, Some(()));
        assert_eq!(visited, [4, 7]);
    }

    #[test]
    fn unique_presence_lock_identifies_the_foreground_conversation() {
        let output = format!(
            "32656\t10\t/home/user/.gemini/antigravity-cli/presence/{FIRST_ID}.lock\t{RECORD_MARKER}\n\
             32656\t11\t/home/user/.gemini/antigravity-cli/presence/{FIRST_ID}.lock\t{RECORD_MARKER}\n"
        );
        let session = parse_probe_output(&output).unwrap().unique().unwrap();
        assert_eq!(
            session,
            AntigravitySession { pid: 32656, session_id: FIRST_ID.to_owned(), annotation: None }
        );
    }

    #[test]
    fn multiple_distinct_presence_locks_fail_closed_as_ambiguous() {
        let output = format!(
            "32656\t10\t/home/user/.gemini/antigravity-cli/presence/{FIRST_ID}.lock\t{RECORD_MARKER}\n\
             32656\t11\t/home/user/.gemini/antigravity-cli/presence/{SECOND_ID}.lock\t{RECORD_MARKER}\n"
        );
        let presence = parse_probe_output(&output).unwrap();
        assert_eq!(presence.unique(), None);
    }

    #[test]
    fn foreign_markers_invalid_paths_and_codex_records_are_rejected() {
        let codex_meta = serde_json::json!({"type":"session_meta","payload":{"id":FIRST_ID}});
        let output = format!(
            "0\t10\t/home/user/.gemini/antigravity-cli/presence/{FIRST_ID}.lock\t{RECORD_MARKER}\n\
             42\t10\t/home/user/.gemini/antigravity-cli/presence/{FIRST_ID}.lock\twrong_marker\n\
             42\t10\trelative/{FIRST_ID}.lock\t{RECORD_MARKER}\n\
             42\t10\t/home/user/.gemini/antigravity-cli/presence/not-a-uuid.lock\t{RECORD_MARKER}\n\
             42\t10\t/home/user/.codex/sessions/rollout-x-{FIRST_ID}.jsonl\t{codex_meta}\n"
        );
        assert_eq!(parse_probe_output(&output), None);
    }

    #[test]
    fn antigravity_wsl_probe_preserves_distribution_and_pane_arguments() {
        let args =
            super::super::wsl_probe_args_for(PROBE_SCRIPT, Some("Ubuntu"), Some("dev"), "9", "77");
        let prefix: Vec<_> = args.iter().map(String::as_str).take(5).collect();
        assert_eq!(prefix, vec!["--distribution", "Ubuntu", "--user", "dev", "--exec"]);
        assert_eq!(args[args.len() - 3], "pebrel-ai-session-probe");
        assert_eq!(args[args.len() - 2], "9");
        assert_eq!(args[args.len() - 1], "77");
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn linux_and_guest_probes_resolve_symlinked_presence_and_reject_detached_processes() {
        use super::super::PROBE_TIMEOUT;
        use std::io::{self, Read as _};
        use std::os::fd::AsRawFd as _;
        use std::os::unix::fs::symlink;
        use std::os::unix::process::CommandExt as _;
        use std::path::Path;
        use std::process::Stdio;
        use std::time::{Duration, Instant};

        struct OwnedChild(std::process::Child);
        impl Drop for OwnedChild {
            fn drop(&mut self) {
                let _ = self.0.kill();
                let _ = self.0.wait();
            }
        }

        let root = tempfile::tempdir().unwrap();
        let home = root.path().join("user");
        let physical = root.path().join("physical agy");
        let presence = physical.join("presence");
        std::fs::create_dir_all(&presence).unwrap();
        std::fs::create_dir_all(home.join(".gemini")).unwrap();
        symlink(&physical, home.join(".gemini/antigravity-cli")).unwrap();
        let active_lock = presence.join(format!("{FIRST_ID}.lock"));
        let other_lock = presence.join(format!("{SECOND_ID}.lock"));
        let decoy_dir = root.path().join("decoy/presence");
        std::fs::create_dir_all(&decoy_dir).unwrap();
        let decoy_lock = decoy_dir.join(format!("{SECOND_ID}.lock"));
        for file in [&active_lock, &other_lock, &decoy_lock] {
            std::fs::write(file, b"").unwrap();
        }
        let program = root.path().join("agy");
        symlink("/bin/sh", &program).unwrap();
        let pane = "agy-presence-fixture";
        let instance = std::process::id().to_string();

        // A detached process sharing pane env must not supply or pollute identity.
        let mut daemon = Command::new(&program);
        daemon
            .args(["-c", "printf D; read -r _"])
            .current_dir(root.path())
            .env_clear()
            .env("HOME", &home)
            .env("PEBREL_PANE_ID", pane)
            .env("NEBULA_PANE_ID", pane)
            .env(crate::agent_env::PROCESS_ENV, &instance)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(std::fs::File::open(&other_lock).unwrap());
        // SAFETY: fresh session reproduces a detached process without controlling PTY.
        unsafe {
            daemon.pre_exec(|| {
                (libc::setsid() >= 0).then_some(()).ok_or_else(io::Error::last_os_error)
            });
        }
        let mut daemon = OwnedChild(daemon.spawn().unwrap());
        let mut daemon_ready = [0];
        daemon.0.stdout.take().unwrap().read_exact(&mut daemon_ready).unwrap();
        assert_eq!(daemon_ready, [b'D']);

        for (lock_file, expected) in [(&active_lock, Some(FIRST_ID)), (&decoy_lock, None)] {
            let mut command = Command::new(&program);
            command
                .args(["-c", "printf R; read -r _"])
                .current_dir(root.path())
                .env_clear()
                .env("HOME", &home)
                .env("PEBREL_PANE_ID", pane)
                .env("NEBULA_PANE_ID", pane)
                .env(crate::agent_env::PROCESS_ENV, &instance)
                .stdin(Stdio::piped())
                .stdout(Stdio::piped())
                .stderr(std::fs::File::open(lock_file).unwrap());
            let _master =
                crate::platform::process_snapshot::test_pty::attach(&mut command).unwrap();
            let mut child = OwnedChild(command.spawn().unwrap());
            let mut ready = child.0.stdout.take().unwrap();
            let mut event =
                libc::pollfd { fd: ready.as_raw_fd(), events: libc::POLLIN, revents: 0 };
            // SAFETY: pollfd is valid for the duration of poll.
            let signaled =
                unsafe { libc::poll(&mut event, 1, PROBE_TIMEOUT.as_millis() as libc::c_int) };
            assert_eq!(signaled, 1, "fixture did not signal readiness");
            let mut signal = [0];
            ready.read_exact(&mut signal).unwrap();
            assert_eq!(signal, [b'R']);
            let deadline = Instant::now() + Duration::from_secs(1);
            let proc_dir = Path::new("/proc").join(child.0.id().to_string());
            while std::fs::read_to_string(proc_dir.join("comm"))
                .map(|comm| comm.trim() != "agy")
                .unwrap_or(true)
            {
                assert!(Instant::now() < deadline, "fixture comm did not become agy");
                std::thread::sleep(Duration::from_millis(5));
            }
            for (query_pane, query_instance, wanted) in [
                (pane, instance.as_str(), expected),
                ("other-pane", instance.as_str(), None),
                (pane, "other-instance", None),
            ] {
                let local = probe_local_proc(query_pane, query_instance, child.0.id())
                    .and_then(AntigravityPresence::unique)
                    .map(|session| session.session_id);
                assert_eq!(local.as_deref(), wanted, "local_proc lock={lock_file:?}");

                let mut guest = Command::new("/bin/sh");
                guest.env_clear().env("PATH", "/usr/bin:/bin").env("HOME", &home).args([
                    "-c",
                    PROBE_SCRIPT,
                    "probe",
                    query_pane,
                    query_instance,
                ]);
                let guest_found = super::super::run_probe_output(guest)
                    .and_then(|bytes| parse_probe_output(&String::from_utf8_lossy(&bytes)))
                    .and_then(AntigravityPresence::unique)
                    .map(|session| session.session_id);
                assert_eq!(guest_found.as_deref(), wanted, "guest_shell lock={lock_file:?}");
            }
        }
    }
}
