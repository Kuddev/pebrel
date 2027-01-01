//! Opt in on a native desktop with PEBREL_TEST_HOST_CRASH=1.
#![cfg(all(feature = "gpui-shell", any(windows, target_os = "linux", target_os = "macos")))]

use serde_json::Value;
use std::path::Path;
use std::process::Stdio;
use std::time::{Duration, Instant};
use std::{env, fs, thread};
use sysinfo::{Pid, ProcessesToUpdate, System};
use tokio::process::Command;
use tokio::time::timeout;

#[cfg(target_os = "linux")]
fn desktop_available() -> bool {
    if let Some(display) = env::var_os("WAYLAND_DISPLAY").filter(|s| !s.is_empty()) {
        let path = Path::new(&env::var_os("XDG_RUNTIME_DIR").unwrap_or_default()).join(display);
        return path.is_absolute() && std::os::unix::net::UnixStream::connect(path).is_ok();
    }
    x11rb::connect(None).is_ok()
}

#[cfg(windows)]
fn desktop_available() -> bool {
    use windows_sys::Win32::UI::{Shell::IsUserAnAdmin, WindowsAndMessaging::GetShellWindow};
    // Elevated launches use a shared administrator store outside the test profile.
    unsafe { !GetShellWindow().is_null() && IsUserAnAdmin() == 0 }
}

#[cfg(target_os = "macos")]
fn desktop_available() -> bool {
    #[link(name = "CoreGraphics", kind = "framework")]
    unsafe extern "C" {
        fn CGMainDisplayID() -> u32;
        fn CGDisplayIsActive(display: u32) -> u32;
    }
    unsafe { CGDisplayIsActive(CGMainDisplayID()) != 0 }
}

// The PTY root itself answers both prompts. Bound its lifetime even if the test loses the UI.
#[cfg(unix)]
const SCRIPT: &str = r#"
alive() { [[ -f pebrel_settings.txt && $SECONDS -lt 120 ]] || exit 1; }
receive() { until read -rt 1 input; do alive; done; }
echo HOST_READY
receive
[[ $input = start ]] || exit 1
echo BEFORE_$$
until [[ -f release ]]; do alive; sleep 0.1; done
printf 'history-%d\n' {1..160}
echo DETACHED_$$
echo "$$" > done
receive
echo REPLY_$input
receive
"#;

#[cfg(windows)]
const SCRIPT: &str = r#"
$timer = [Diagnostics.Stopwatch]::StartNew()
function Pause-Fixture {
    if ($timer.Elapsed.TotalSeconds -gt 120 -or !(Test-Path pebrel_settings.txt)) { exit 1 }
    Start-Sleep -Milliseconds 100
}
function Read-Fixture {
    $line = ''
    while ($true) {
        if (![Console]::KeyAvailable) { Pause-Fixture; continue }
        $key = [Console]::ReadKey()
        if ($key.Key -eq 'Enter') { return $line }
        $line += $key.KeyChar
    }
}
'HOST_READY'
if ((Read-Fixture) -ne 'start') { exit 1 }
'BEFORE_' + $PID
while (!(Test-Path release)) { Pause-Fixture }
1..160 | ForEach-Object { 'history-' + $_ }
'DETACHED_' + $PID
Set-Content -LiteralPath done -Value $PID -Encoding Ascii
'REPLY_' + (Read-Fixture)
Read-Fixture
"#;

fn pebrel(root: &Path) -> Command {
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_pebrel"));
    // Both prefixes can supply routing, pane identity and configuration overrides.
    cmd.env_clear().envs(env::vars_os().filter(|(key, _)| {
        let name = key.to_string_lossy().to_ascii_uppercase();
        !name.starts_with("PEBREL_")
            && !name.starts_with("NEBULA_")
            && !name.starts_with("TERM_PROGRAM")
            && !matches!(name.as_str(), "CODEX_HOME" | "CLAUDE_CONFIG_DIR" | "BASH_ENV")
    }));
    #[cfg(target_os = "linux")]
    if env::var_os("XAUTHORITY").is_none()
        && let Some(home) = env::var_os("HOME")
    {
        cmd.env("XAUTHORITY", Path::new(&home).join(".Xauthority"));
    }
    for key in ["PEBREL_CONFIG_DIR", "NEBULA_CONFIG_DIR", "HOME", "USERPROFILE", "APPDATA"] {
        cmd.env(key, root);
    }
    cmd.current_dir(root).env("PEBREL_SESSION_HOST", "1").stdin(Stdio::null()).kill_on_drop(true);
    cmd
}

fn wait_for<T>(what: &str, mut probe: impl FnMut() -> Option<T>) -> T {
    let deadline = Instant::now() + Duration::from_secs(20);
    loop {
        if let Some(value) = probe() {
            return value;
        }
        assert!(Instant::now() < deadline, "timed out waiting for {what}");
        thread::sleep(Duration::from_millis(50));
    }
}

#[test]
fn shell_survives_owner_crash_until_explicit_close() {
    if env::var("PEBREL_TEST_HOST_CRASH").as_deref() != Ok("1") {
        eprintln!("skipping session host crash test (requires opt-in and a native desktop)");
        return;
    }
    assert!(desktop_available(), "session host crash test requires a native desktop");
    let mut profile = tempfile::Builder::new();
    #[cfg(unix)]
    profile.permissions(std::os::unix::fs::PermissionsExt::from_mode(0o700));
    let dir = profile.prefix("pebrel-crash-").tempdir().unwrap();
    let root = dir.path();
    let settings = "keep_session=0\ntray=0\nrestore_session=1\nresume_ai=0\nfetch=0\n\
                    auto_check_updates=0\nai_hooks=0\nrefresh_environment=0\n";
    fs::write(root.join("pebrel_settings.txt"), settings).unwrap();
    let runtime = tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap();
    let _entered = runtime.enter();
    let ctl = |args: &[&str]| {
        let call = pebrel(root).args(["ctl", "--timeout-ms", "3000"]).args(args).output();
        let output = runtime.block_on(timeout(Duration::from_secs(10), call)).unwrap().unwrap();
        serde_json::from_slice::<Value>(&output.stdout).expect("ctl response")
    };
    let launch = |restore: Option<u64>| {
        let mut cmd = pebrel(root);
        cmd.arg("--gpui");
        if restore.is_none() {
            cmd.arg("--working-directory").arg(root).arg("-e");
            #[cfg(unix)]
            cmd.args(["/bin/bash", "--noprofile", "--norc", "-c", SCRIPT]);
            #[cfg(windows)]
            cmd.args(["powershell.exe", "-NoLogo", "-NoProfile", "-Command", SCRIPT]);
        }
        let mut ui = cmd.spawn().unwrap();
        let pane = wait_for("owned Runtime pane", || {
            assert!(ui.try_wait().unwrap().is_none(), "UI exited during startup");
            let snapshot = &ctl(&["snapshot"])["result"];
            assert_eq!(snapshot["process_id"].as_u64()?, u64::from(ui.id().unwrap()));
            let id = snapshot["windows"][0]["focused_pane_id"].as_u64()?;
            restore.is_none_or(|expected| id == expected).then_some(id)
        });
        (ui, pane)
    };
    let (mut ui, id) = launch(None);
    let pane = id.to_string();
    let procs = || {
        let result = &ctl(&["procs", "--pane", &pane])["result"];
        let pid = result["root_pid"].as_u64()?;
        (result["pane_id"] == id && pid != 0).then_some(pid)
    };
    let pid = wait_for("shell PID", procs);
    let pids = [Pid::from_u32(pid.try_into().unwrap())];
    let alive = || System::new().refresh_processes(ProcessesToUpdate::Some(&pids)) != 0;
    assert!(alive());
    let expect_text = |marker: &str| {
        wait_for(marker, || {
            let output = ctl(&["read", "--pane", &pane, "--lines", "512"]);
            output["result"]["text"].as_str()?.contains(marker).then_some(output)
        })
    };
    let send = |text| {
        let reply = ctl(&["prompt", "--pane", &pane, "--text", text]);
        assert_eq!(reply["result"]["action"]["submitted"], true, "{reply}");
    };
    expect_text("HOST_READY");
    send("start");
    let before = format!("BEFORE_{pid}");
    expect_text(&before);
    let checkpoint = || {
        let saved: Value =
            serde_json::from_slice(&fs::read(root.join("session.json")).ok()?).ok()?;
        let leaf = &saved["tabs"][0]["layout"];
        (saved["clean_exit"] == false
            && leaf["pane_id"] == id
            && leaf["pty_identity"].as_str().is_some_and(|s| !s.is_empty()))
        .then(|| leaf.clone())
    };
    let original = wait_for("live PTY checkpoint", checkpoint);

    // A simultaneous -e process has no Runtime ownership. Its command must
    // run, but neither its autosave nor shutdown may replace our checkpoint.
    let mut secondary = pebrel(root);
    secondary.arg("--gpui").arg("--working-directory").arg(root).arg("-e");
    if cfg!(windows) {
        secondary.args(["cmd.exe", "/d", "/c", "echo started>secondary"]);
    } else {
        secondary.args(["/bin/sh", "-c", "echo started > secondary"]);
    }
    let status =
        runtime.block_on(timeout(Duration::from_secs(20), secondary.status())).unwrap().unwrap();
    assert!(status.success());
    assert_eq!(fs::read_to_string(root.join("secondary")).unwrap().trim(), "started");
    assert_eq!(checkpoint().unwrap()["pty_identity"], original["pty_identity"]);
    assert_eq!(procs(), Some(pid));

    ui.start_kill().unwrap();
    assert!(!wait_for("UI crash", || ui.try_wait().unwrap()).success());
    assert!(!root.join("done").exists());
    fs::write(root.join("release"), "").unwrap();
    wait_for("work without UI", || {
        (fs::read_to_string(root.join("done")).ok()?.trim() == pid.to_string()).then_some(())
    });

    // Query the service with no GPUI owner. A restarted command in the new
    // window cannot produce this observation or recover the original history.
    let inspect = |args: &[&str]| {
        let command = pebrel(root).arg("session").args(args).output();
        let result = runtime.block_on(timeout(Duration::from_secs(10), command)).unwrap().unwrap();
        assert!(result.status.success());
        serde_json::from_slice::<Value>(&result.stdout).unwrap()
    };
    assert_eq!(inspect(&["list"]), serde_json::json!([id]));
    let observed = inspect(&["watch", &pane, "--once"]);
    assert_eq!(observed["pid"], pid);
    assert!(observed["history"].as_u64().unwrap() > 0);
    let (mut restored, _) = launch(Some(id));
    wait_for("original shell", || procs().filter(|p| *p == pid));
    assert_eq!(inspect(&["list"]), serde_json::json!([id]));
    wait_for("reattached checkpoint", || {
        let leaf = checkpoint()?;
        (leaf["pty_identity"] == original["pty_identity"] && leaf["launch"] == original["launch"])
            .then_some(())
    });
    let history = expect_text(&format!("DETACHED_{pid}"));
    assert!(history["result"]["history_available"].as_u64().unwrap() > 0);
    assert!(history["result"]["text"].as_str().unwrap().contains(&before));
    send("resume");
    expect_text("REPLY_resume");
    let close = ctl(&["close-pane", "--pane", &pane]);
    // The last window can tear down the listener before the reply arrives.
    let code = close["error"]["code"].as_str();
    if !matches!(code, Some("runtime_no_response" | "cli_transport_error")) {
        assert_eq!(close["result"]["action"]["closed"], true, "{close}");
    }
    assert!(wait_for("last pane close", || restored.try_wait().unwrap()).success());
    wait_for("shell exit", || (!alive()).then_some(()));
}
