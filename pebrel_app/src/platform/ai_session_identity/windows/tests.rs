use super::*;
use std::io::{Read as _, Seek as _, SeekFrom, Write as _};
use std::os::windows::process::CommandExt as _;
use std::process::Child;

const ID: &str = "0199a213-c2a4-7cf5-8f6b-d746fbb6e86c";
const OTHER: &str = "0199a213-c2a4-7cf5-8f6b-d746fbb6e86d";
const HOLDER: &str = "platform::ai_session_identity::windows::tests::hold_rollouts";

#[test]
fn probe_helper() {
    let Ok(parameters) = std::env::var("PEBREL_TEST_PROBE_ROOT") else { return };
    if parameters == "stall" {
        std::thread::sleep(Duration::from_secs(30));
        return;
    }
    let (pid, created) = parameters.split_once(':').unwrap();
    // Exit directly so the production parent also observes helper failure.
    std::process::exit(emit_records(pid.parse().unwrap(), created.parse().unwrap()));
}

#[test]
fn hold_rollouts() {
    let Ok(paths) = std::env::var("PEBREL_TEST_ROLLOUT_FILES") else { return };
    let paths: Vec<String> = serde_json::from_str(&paths).unwrap();
    let writable = std::env::var_os("PEBREL_TEST_ROLLOUT_WRITE").is_some();
    let mut files: Vec<_> = paths
        .iter()
        .map(|path| {
            let mut file = if writable {
                std::fs::OpenOptions::new().read(true).write(true).open(path).unwrap()
            } else {
                std::fs::File::open(path).unwrap()
            };
            file.seek(SeekFrom::Start(7)).unwrap();
            file
        })
        .collect();
    std::fs::write(
        std::env::var_os("PEBREL_TEST_ROLLOUT_READY").unwrap(),
        std::process::id().to_string(),
    )
    .unwrap();
    let mut input = [0];
    std::io::stdin().read_exact(&mut input).unwrap();
    for file in &mut files {
        assert_eq!(file.stream_position().unwrap(), 7, "probing changed the live file cursor");
    }
}

struct Fixture {
    child: Child,
    worker: OwnedHandle,
}

impl Fixture {
    fn launch(directory: &Path, executable: &Path, paths: &[&Path], powershell: bool) -> Self {
        let ready = directory.join("ready");
        let mut command = if powershell {
            let mut command = Command::new("powershell.exe");
            command.args([
                "-NoProfile",
                "-NonInteractive",
                "-Command",
                &format!("& $env:PEBREL_TEST_ROLLOUT_EXE --exact {HOLDER} --nocapture | Out-Null"),
            ]);
            command
        } else {
            let mut command = Command::new("cmd.exe");
            // The product test binary is a GUI executable. Unlike real Codex,
            // CMD will not wait for it implicitly, so keep this shell alive
            // explicitly until the owned stand-in exits.
            command.args(["/d", "/s", "/c"]).raw_arg(format!(
                "start \"\" /b /wait \"{}\" --exact {HOLDER} --nocapture",
                executable.display()
            ));
            command
        };
        command
            .env("PEBREL_TEST_ROLLOUT_EXE", executable)
            .env("PEBREL_TEST_ROLLOUT_FILES", serde_json::to_string(paths).unwrap())
            .env("PEBREL_TEST_ROLLOUT_READY", &ready)
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .stderr(Stdio::null());
        crate::platform::process::hidden_command(&mut command);
        let mut child = command.spawn().unwrap();
        let deadline = Instant::now() + Duration::from_secs(10);
        let worker = loop {
            if let Ok(pid) = std::fs::read_to_string(&ready) {
                if let Ok(pid) = pid.parse() {
                    break open_process(
                        pid,
                        windows_sys::Win32::System::Threading::PROCESS_TERMINATE,
                    )
                    .unwrap();
                }
            }
            if child.try_wait().unwrap().is_some() || Instant::now() >= deadline {
                let _ = child.kill();
                let _ = child.wait();
                panic!("owned rollout fixture did not become ready");
            }
            std::thread::sleep(Duration::from_millis(10));
        };
        Self { child, worker }
    }

    fn finish(mut self) {
        self.child.stdin.take().unwrap().write_all(b"x\n").unwrap();
        let deadline = Instant::now() + Duration::from_secs(5);
        loop {
            if let Some(status) = self.child.try_wait().unwrap() {
                assert!(status.success(), "the live file cursor must be unchanged");
                return;
            }
            assert!(Instant::now() < deadline, "fixture did not exit");
            std::thread::sleep(Duration::from_millis(10));
        }
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        unsafe { windows_sys::Win32::System::Threading::TerminateProcess(self.worker.0, 1) };
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

fn rollout(
    directory: &Path,
    filename_id: &str,
    metadata_id: &str,
    source: &str,
) -> std::path::PathBuf {
    let path = directory.join(format!("rollout-date-{filename_id}.jsonl"));
    let meta = serde_json::json!({"type":"session_meta", "payload": {
        "id": metadata_id, "cwd": directory, "source": source,
        "thread_source": "user", "private_context": "do not transport",
    }});
    std::fs::write(&path, format!("{meta}\n{{\"conversation\":\"do not read\"}}\n")).unwrap();
    path
}

#[test]
fn native_shells_bind_only_their_own_open_rollout_and_keep_the_id_and_file_cursor() {
    let temp = tempfile::tempdir_in(std::env::current_exe().unwrap().parent().unwrap()).unwrap();
    let executable = temp.path().join("codex.exe");
    std::fs::hard_link(std::env::current_exe().unwrap(), &executable).unwrap();
    let file = rollout(temp.path(), ID, ID, "cli");
    let second = tempfile::tempdir().unwrap();
    let other = rollout(second.path(), OTHER, OTHER, "cli");
    let unrelated = Fixture::launch(second.path(), &executable, &[&other], false);
    for powershell in [false, true] {
        let root = tempfile::tempdir().unwrap();
        let fixture = Fixture::launch(root.path(), &executable, &[&file], powershell);
        let found = probe(fixture.child.id())
            .and_then(|rollouts| rollouts.select(None))
            .expect("read the unique owned CMD/PowerShell child rollout");
        assert_eq!(found.session_id, ID);
        assert_eq!(Path::new(&found.session_file), file);
        assert_eq!(found.cwd.as_deref(), temp.path().to_str());
        let shell = open_process(fixture.child.id(), PROCESS_QUERY_INFORMATION).unwrap();
        let output =
            collect_records(ProbeKind::Codex, fixture.child.id(), creation_time(shell.0).unwrap())
                .unwrap();
        assert!(!output.contains("do not"));
        assert_eq!(
            collect_records(ProbeKind::Codex, fixture.child.id(), 1),
            None,
            "reject recycled shell identity"
        );
        let alias = serde_json::json!({"type":"session_meta", "payload": {
            "session_id":ID, "originator":"codex-tui", "source":"vscode",
            "thread_source":"user", "private_context":"do not transport",
        }});
        std::fs::write(&file, format!("{alias}\n")).unwrap();
        let refreshed = probe(fixture.child.id()).and_then(|rollouts| rollouts.select(None));
        assert_eq!(refreshed.unwrap().session_id, ID);
        let updated = serde_json::json!({"type":"session_meta", "payload": {
            "id": ID, "cwd": root.path(), "source": "cli", "thread_source": "user",
        }});
        std::fs::write(&file, format!("{updated}\n")).unwrap();
        let refreshed = probe(fixture.child.id())
            .and_then(|rollouts| rollouts.select(None))
            .expect("a reused worker reads current metadata");
        assert_eq!(refreshed.session_id, ID);
        assert_eq!(refreshed.cwd.as_deref(), root.path().to_str());
        fixture.finish();
        rollout(temp.path(), ID, ID, "cli");
    }
    unrelated.finish();
}

#[test]
fn native_probe_requires_selection_for_multiple_rollouts_and_rejects_mismatched_ids() {
    let temp = tempfile::tempdir_in(std::env::current_exe().unwrap().parent().unwrap()).unwrap();
    let executable = temp.path().join("codex.exe");
    std::fs::hard_link(std::env::current_exe().unwrap(), &executable).unwrap();
    let first = rollout(temp.path(), ID, ID, "cli");
    let second = rollout(temp.path(), OTHER, OTHER, "cli");
    let fixture = Fixture::launch(temp.path(), &executable, &[&first, &second], false);
    let rollouts = probe(fixture.child.id()).expect("both owned rollouts have valid metadata");
    assert!(rollouts.select(None).is_none());
    let selected = probe(fixture.child.id()).unwrap().select(Some(OTHER)).unwrap();
    assert_eq!(Path::new(&selected.session_file), second);
    fixture.finish();
    std::fs::remove_file(temp.path().join("ready")).unwrap();
    rollout(temp.path(), ID, OTHER, "cli");
    let fixture = Fixture::launch(temp.path(), &executable, &[&first], false);
    assert!(probe(fixture.child.id()).is_none());
    fixture.finish();
}

#[test]
fn native_helper_is_terminated_at_the_probe_deadline() {
    let mut command = helper_command(0, 0).unwrap();
    command.env("PEBREL_TEST_PROBE_ROOT", "stall");
    let started = Instant::now();
    assert!(run_probe_command(command).is_none());
    assert!(started.elapsed() < Duration::from_secs(5));
}

#[test]
fn native_shells_bind_antigravity_presence_lock_within_trusted_home() {
    // Isolate USERPROFILE in a child test process so the shared probe worker
    // reads our temporary home without touching the host's Antigravity state.
    if std::env::var_os("PEBREL_TEST_ANTIGRAVITY_HOME").is_none() {
        let home = tempfile::tempdir().unwrap();
        let mut command = Command::new(std::env::current_exe().unwrap());
        command
            .args([
                "--exact",
                "platform::ai_session_identity::windows::tests::native_shells_bind_antigravity_presence_lock_within_trusted_home",
                "--nocapture",
            ])
            .env("USERPROFILE", home.path())
            .env("PEBREL_TEST_ANTIGRAVITY_HOME", "1")
            .env("PEBREL_TEST_ROLLOUT_WRITE", "1");
        let output = crate::platform::process::hidden_command(&mut command).output().unwrap();
        assert!(
            output.status.success(),
            "stdout={} stderr={}",
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr)
        );
        return;
    }

    let presence = crate::platform::dirs::home_dir()
        .unwrap()
        .join(".gemini")
        .join("antigravity-cli")
        .join("presence");
    std::fs::create_dir_all(&presence).unwrap();
    let active = presence.join(format!("{ID}.lock"));
    let second = presence.join(format!("{OTHER}.lock"));
    std::fs::write(&active, b"").unwrap();
    std::fs::write(&second, b"").unwrap();

    let decoy_root = tempfile::tempdir().unwrap();
    let decoy_dir = decoy_root.path().join("presence");
    std::fs::create_dir_all(&decoy_dir).unwrap();
    let decoy = decoy_dir.join(format!("{OTHER}.lock"));
    std::fs::write(&decoy, b"").unwrap();

    let temp = tempfile::tempdir_in(std::env::current_exe().unwrap().parent().unwrap()).unwrap();
    let executable = temp.path().join("agy.exe");
    std::fs::hard_link(std::env::current_exe().unwrap(), &executable).unwrap();

    let unrelated_root = tempfile::tempdir().unwrap();
    let unrelated = Fixture::launch(unrelated_root.path(), &executable, &[&second], false);
    for powershell in [false, true] {
        let root = tempfile::tempdir().unwrap();
        let fixture = Fixture::launch(root.path(), &executable, &[&active, &decoy], powershell);
        let found = probe_antigravity(fixture.child.id())
            .and_then(AntigravityPresence::unique)
            .expect("read unique presence lock while ignoring decoy outside USERPROFILE");
        assert_eq!(found.session_id, ID);
        assert_eq!(
            collect_records(ProbeKind::Antigravity, fixture.child.id(), 1),
            None,
            "reject recycled shell identity"
        );
        fixture.finish();
    }

    let multi_root = tempfile::tempdir().unwrap();
    let multi = Fixture::launch(multi_root.path(), &executable, &[&active, &second], false);
    let presence_multi =
        probe_antigravity(multi.child.id()).expect("both owned presence locks are visible");
    assert_eq!(presence_multi.unique(), None, "multiple distinct locks fail closed");
    multi.finish();

    let decoy_only_root = tempfile::tempdir().unwrap();
    let decoy_only = Fixture::launch(decoy_only_root.path(), &executable, &[&decoy], false);
    assert_eq!(probe_antigravity(decoy_only.child.id()), None);
    decoy_only.finish();

    unrelated.finish();
}
