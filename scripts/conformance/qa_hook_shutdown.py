#!/usr/bin/env python3
"""Run the PR's Windows pipe implementation with a queued-parser shutdown witness."""
from __future__ import annotations

import hashlib
import json
import os
from pathlib import Path
import subprocess
import tempfile

ROOT = Path(__file__).resolve().parents[2]
SOURCE = ROOT / "pebrel_app/src/ai_hook/windows.rs"
OUT = ROOT / "tmp/hook-shutdown-evidence"

PROBE = r"""
#[cfg(test)]
mod queued_shutdown_review {
    use super::*;
    use std::io::Write;
    use std::sync::atomic::{AtomicUsize, Ordering};

    #[test]
    fn shutdown_cancels_queued_parser_work() {
        const QUEUED: usize = 24;
        let name = format!(r"\\.\pipe\pebrel-review-shutdown-{}", std::process::id());
        let parsed = Arc::new(AtomicUsize::new(0));
        let count = Arc::clone(&parsed);
        let (entered_tx, entered_rx) = mpsc::channel();
        let (release_tx, release_rx) = mpsc::channel();
        let server = start_server(&name, move |_bytes, _pid| {
            let n = count.fetch_add(1, Ordering::SeqCst);
            if n == 0 {
                entered_tx.send(()).unwrap();
                release_rx.recv().unwrap();
            } else {
                std::thread::sleep(Duration::from_millis(100));
            }
            true
        }).unwrap();
        let write = || {
            let deadline = Instant::now() + Duration::from_secs(2);
            loop {
                match std::fs::OpenOptions::new().write(true).open(&name) {
                    Ok(mut file) => {
                        file.write_all(b"queued-hook").unwrap();
                        return;
                    },
                    Err(error) if error.raw_os_error() == Some(231)
                        && Instant::now() < deadline => {
                        std::thread::sleep(Duration::from_millis(5));
                    },
                    Err(error) => panic!("pipe connect failed: {error}"),
                }
            }
        };
        write();
        entered_rx.recv_timeout(Duration::from_secs(2)).unwrap();
        for _ in 0..QUEUED { write(); }
        // The first parse stays blocked while the real accept thread queues the burst.
        std::thread::sleep(Duration::from_millis(250));
        server.stop.signal();
        release_tx.send(()).unwrap();
        let started = Instant::now();
        drop(server);
        let elapsed_ms = started.elapsed().as_millis();
        let handled = parsed.load(Ordering::SeqCst);
        println!("QUEUE_SHUTDOWN queued={QUEUED} handled={handled} elapsed_ms={elapsed_ms}");
        assert!(handled <= 1, "shutdown parsed {handled} messages after stop was signaled");
    }
}
"""


def run_variant(directory: Path, label: str, source: str) -> dict:
    crate = directory / label
    (crate / "src").mkdir(parents=True)
    (crate / "Cargo.toml").write_text('''[package]
name = "pebrel-hook-shutdown-review"
version = "0.1.0"
edition = "2024"

[dependencies]
log = "=0.4.33"
windows-sys = { version = "=0.59.0", features = ["Win32_Foundation", "Win32_Storage_FileSystem", "Win32_System_IO", "Win32_System_Pipes", "Win32_System_Threading", "Win32_Security"] }

[features]
legacy-shell = []
''', encoding="utf-8")
    transport = crate / "src/transport.rs"
    transport.write_text(source + PROBE, encoding="utf-8")
    wrapper = r"""
#![allow(dead_code)]
mod process_tree {
    pub fn nearest_agent_ancestor(_: u32) -> Option<(u32, String)> { None }
}
mod ai_hook {
    pub const HOOK_EXE_ENV: &str = "PEBREL_HOOK_EXE";
    pub const LEGACY_HOOK_EXE_ENV: &str = "NEBULA_HOOK_EXE";
    pub const PIPE_ENV: &str = "PEBREL_NOTIFY_PIPE";
    pub const LEGACY_PIPE_ENV: &str = "NEBULA_NOTIFY_PIPE";
    #[derive(Debug)]
    pub struct AiHookEvent { pub client_pid: Option<u32>, pub agent_pid: Option<u32> }
    pub fn parse_envelope(_: &[u8]) -> Option<AiHookEvent> { None }
    pub mod local {
        pub fn helper_path() -> Option<std::path::PathBuf> { None }
    }
    #[path = "__TRANSPORT__"]
    pub mod windows;
}
"""
    (crate / "src/lib.rs").write_text(
        wrapper.replace("__TRANSPORT__", transport.as_posix()), encoding="utf-8"
    )
    env = os.environ.copy()
    env["CARGO_TARGET_DIR"] = str(directory / "target")
    result = subprocess.run(
        ["cargo", "+1.97.1", "test", "--manifest-path", str(crate / "Cargo.toml"),
         "--", "--test-threads=1", "--nocapture"],
        env=env, text=True, encoding="utf-8", errors="replace", capture_output=True,
        timeout=300,
    )
    output = result.stdout + result.stderr
    (OUT / f"{label}.log").write_text(output, encoding="utf-8")
    witnesses = [line for line in output.splitlines() if "QUEUE_SHUTDOWN" in line]
    summary = {"variant": label, "exit_code": result.returncode, "witnesses": witnesses}
    print(json.dumps(summary), flush=True)
    if not witnesses:
        raise RuntimeError(f"{label}: witness did not execute; inspect {label}.log")
    return summary


def main() -> None:
    OUT.mkdir(parents=True, exist_ok=True)
    source = SOURCE.read_text(encoding="utf-8")
    needle = "while let Ok(message) = raw_rx.recv() {\n"
    assert source.count(needle) == 1
    revised = source.replace(needle, needle + """                if unsafe {
                    windows_sys::Win32::System::Threading::WaitForSingleObject(
                        parser_stop.handle(), 0,
                    )
                } == WAIT_OBJECT_0 {
                    break;
                }
""")
    directory = Path(tempfile.mkdtemp(prefix="pebrel-hook-shutdown-"))
    baseline = run_variant(directory, "pr-2eeab577", source)
    candidate = run_variant(directory, "stop-aware-parser", revised)
    summary = {
        "source_commit": "2eeab57745902cba3565b7eace412491ce898f24",
        "source_sha256": hashlib.sha256(SOURCE.read_bytes()).hexdigest(),
        "baseline": baseline, "candidate": candidate,
        "scope": "Unmodified Windows pipe source, its two existing transport tests, and one queued-parser shutdown regression; parser and process ancestry dependencies stubbed.",
    }
    (OUT / "summary.json").write_text(json.dumps(summary, indent=2), encoding="utf-8")
    assert baseline["exit_code"] != 0, "baseline did not reproduce the shutdown queue defect"
    assert candidate["exit_code"] == 0, "stop-aware parser did not pass the regression"


if __name__ == "__main__":
    main()
