//! Real process checkpoint/termination/restart against the selected native store.
use super::{SaveReason, SessionPersistence};
use crate::session::{Session, TabSession};
use std::path::Path;
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

const PHASE: &str = "PEBREL_SCOPED_SESSION_TEST_PHASE";
const FILTER: &str = "gpui_shell::workspace::session_persistence::scope_native_tests::native_scoped_workspace_survives_process_kill_and_normal_quit";

fn expected() -> Session {
    Session::new(
        1,
        vec![
            TabSession::single("synthetic-first-directory".into(), Some("First".into()), None),
            TabSession::single("synthetic-second-directory".into(), Some("Second".into()), None),
        ],
    )
}

fn command(config: &Path, phase: &str) -> Command {
    let mut command = Command::new(std::env::current_exe().unwrap());
    command
        .args(["--exact", FILTER, "--nocapture"])
        .env(PHASE, phase)
        .env("PEBREL_CONFIG_DIR", config)
        .env("NEBULA_CONFIG_DIR", config)
        .env_remove("PEBREL_UPDATE_RESTORE");
    command
}

struct OwnedChild(Child);
impl Drop for OwnedChild {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

fn run(config: &Path, phase: &str) {
    let mut child = OwnedChild(
        command(config, phase).stdout(Stdio::inherit()).stderr(Stdio::inherit()).spawn().unwrap(),
    );
    let deadline = Instant::now() + Duration::from_secs(15);
    loop {
        if let Some(status) = child.0.try_wait().unwrap() {
            assert!(status.success(), "{phase}: {status}");
            return;
        }
        assert!(Instant::now() < deadline, "{phase} did not finish");
        std::thread::sleep(Duration::from_millis(20));
    }
}

#[test]
fn native_scoped_workspace_survives_process_kill_and_normal_quit() {
    if let Ok(phase) = std::env::var(PHASE) {
        child(&phase);
        return;
    }
    let config = tempfile::tempdir().unwrap();
    let mut writer = OwnedChild(
        command(config.path(), "checkpoint-wait")
            .stdout(Stdio::null())
            .stderr(Stdio::inherit())
            .spawn()
            .unwrap(),
    );
    let deadline = Instant::now() + Duration::from_secs(15);
    while !config.path().join("checkpoint-ready").exists() {
        assert!(
            writer.0.try_wait().unwrap().is_none(),
            "writer exited before a durable checkpoint"
        );
        assert!(Instant::now() < deadline, "checkpoint did not finish");
        std::thread::sleep(Duration::from_millis(20));
    }
    writer.0.kill().unwrap();
    writer.0.wait().unwrap();
    run(config.path(), "read-crash-and-quarantine");
    run(config.path(), "save-quit");
    run(config.path(), "read-quit-and-clean");
}

fn child(phase: &str) {
    let config = crate::display::nebula_data_dir();
    let elevated = crate::platform::elevation::is_elevated().unwrap();
    let ordinary = config.join("session.json");
    let selected = crate::platform::session_storage::path().unwrap();
    let expected = expected();
    if elevated {
        assert_ne!(selected, ordinary, "administrator selected ordinary workspace storage");
    } else {
        assert_eq!(selected, ordinary);
    }
    match phase {
        "checkpoint-wait" => {
            if elevated {
                std::fs::write(&ordinary, b"ordinary workspace sentinel").unwrap();
            }
            assert!(
                crate::session::load().is_none(),
                "new isolated scope unexpectedly had a snapshot"
            );
            let mut state = SessionPersistence::default();
            state.save(Some(expected), SaveReason::Checkpoint).unwrap();
            std::fs::write(config.join("checkpoint-ready"), b"ready").unwrap();
            loop {
                std::thread::sleep(Duration::from_secs(1));
            }
        },
        "read-crash-and-quarantine" => {
            let mut loaded = crate::session::load().expect("checkpoint survived force termination");
            assert_eq!(loaded.tabs, expected.tabs);
            assert!(!loaded.clean_exit);
            assert!(crate::session::should_restore(&loaded));
            crate::session::mark_boot_attempt(&mut loaded);
            assert_eq!(crate::session::load().unwrap().boot_attempts, 1);
            let quarantine = crate::session::quarantine().unwrap();
            assert_eq!(quarantine.parent(), selected.parent());
            assert_eq!(crate::session::load_from(&quarantine).unwrap().tabs, expected.tabs);
            assert!(!selected.exists());
            std::fs::remove_file(quarantine).unwrap();
        },
        "save-quit" => {
            let mut state = SessionPersistence::default();
            state.save(Some(expected), SaveReason::Checkpoint).unwrap();
            state.save(None, SaveReason::Quit).unwrap();
        },
        "read-quit-and-clean" => {
            let loaded = crate::session::load().unwrap();
            assert_eq!(loaded.tabs, expected.tabs);
            assert!(loaded.clean_exit && crate::session::should_restore(&loaded));
            std::fs::remove_file(&selected).unwrap();
            if elevated {
                std::fs::remove_dir(selected.parent().unwrap()).unwrap();
            }
        },
        other => panic!("unknown phase {other}"),
    }
    if elevated {
        assert_eq!(std::fs::read(&ordinary).unwrap(), b"ordinary workspace sentinel");
    }
}
