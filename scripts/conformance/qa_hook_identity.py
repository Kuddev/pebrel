#!/usr/bin/env python3
"""Verify hook identity after queued input outlives its native client process."""
from __future__ import annotations

import hashlib
import json
import os
from pathlib import Path
import shutil
import subprocess
import sys
import tempfile

ROOT = Path(__file__).resolve().parents[2]
OUT = ROOT / "tmp/hook-identity-evidence"

PROBE = r"""
pub fn review_queued_client_identity() {
    use std::io::Write as _;
    let directory = std::path::PathBuf::from(std::env::var_os("PEBREL_IDENTITY_QA_DIR").unwrap());
    let pipe = format!(r"\\.\pipe\pebrel-identity-review-{}", std::process::id());
    let (blocked_tx, blocked_rx) = mpsc::channel();
    let (release_tx, release_rx) = mpsc::channel();
    let (event_tx, event_rx) = mpsc::channel();
    let server = start_server(&pipe, move |message| {
        if message.bytes == b"blocker" {
            blocked_tx.send(()).unwrap();
            return release_rx.recv_timeout(Duration::from_secs(8)).is_ok();
        }
        dispatch_raw(&message, &|event| event_tx.send(event).is_ok())
    }).unwrap();
    {
        let mut stream = std::fs::OpenOptions::new().write(true).open(&pipe).unwrap();
        stream.write_all(b"blocker").unwrap();
    }
    blocked_rx.recv_timeout(Duration::from_secs(2)).unwrap();
    let helper = directory.join("pebrel-hook-fixture.exe");
    std::fs::copy(std::env::current_exe().unwrap(), &helper).unwrap();
    let mut child = std::process::Command::new(&helper)
        .arg("--client").arg(&pipe).arg(&directory).spawn().unwrap();
    let deadline = Instant::now() + Duration::from_secs(3);
    while !directory.join("client-ready").exists() {
        assert!(Instant::now() < deadline, "helper readiness timed out");
        std::thread::sleep(Duration::from_millis(5));
    }
    let live_owner = crate::process_tree::nearest_agent_ancestor(child.id());
    assert_eq!(live_owner.as_ref().map(|value| value.0), Some(std::process::id()));
    std::fs::write(directory.join("client-exit"), b"go").unwrap();
    assert!(child.wait().unwrap().success());
    // Expire the production process snapshot TTL before queued dispatch.
    std::thread::sleep(Duration::from_millis(300));
    release_tx.send(()).unwrap();
    let event = event_rx.recv_timeout(Duration::from_secs(3)).unwrap();
    println!("QUEUE_IDENTITY live_owner={:?} queued_owner={:?} client_pid={:?}",
        live_owner.as_ref().map(|value| value.0), event.agent_pid, event.client_pid);
    assert_eq!(event.client_pid, Some(child.id()));
    assert_eq!(event.agent_pid, Some(std::process::id()), "queued event lost its live owner");
    drop(server);
}
"""

WRAPPER = r"""
#![allow(dead_code)]
mod ai_agents {
    pub struct AgentKind;
    impl AgentKind {
        pub fn parse(name: &str) -> Option<Self> {
            name.eq_ignore_ascii_case("claude").then_some(Self)
        }
        pub fn slug(self) -> &'static str { "claude" }
    }
}
#[path = "__PROCESS_TREE__"]
mod process_tree;
mod platform {
    #[path = "__PROCESS_SNAPSHOT__"]
    pub mod process_snapshot;
}
mod ai_hook {
    pub const HOOK_EXE_ENV: &str = "PEBREL_HOOK_EXE";
    pub const LEGACY_HOOK_EXE_ENV: &str = "NEBULA_HOOK_EXE";
    pub const PIPE_ENV: &str = "PEBREL_NOTIFY_PIPE";
    pub const LEGACY_PIPE_ENV: &str = "NEBULA_NOTIFY_PIPE";
    #[derive(Debug)]
    pub struct AiHookEvent { pub client_pid: Option<u32>, pub agent_pid: Option<u32> }
    pub fn parse_envelope(_: &[u8]) -> Option<AiHookEvent> {
        Some(AiHookEvent { client_pid: None, agent_pid: None })
    }
    pub mod local {
        pub fn helper_path() -> Option<std::path::PathBuf> { None }
    }
    #[path = "__TRANSPORT__"]
    pub mod windows;
}
fn main() {
    use std::io::Write;
    let args: Vec<_> = std::env::args_os().collect();
    if args.get(1).is_some_and(|value| value == "--client") {
        let directory = std::path::PathBuf::from(&args[3]);
        {
            use std::os::windows::io::AsRawHandle;
            let mut stream = std::fs::OpenOptions::new().write(true).open(&args[2]).unwrap();
            stream.write_all(b"nebula-hook/1 source=claude pane=1\n{}").unwrap();
            // Wait for the listener to read the bytes, while the parser is still blocked.
            let flushed = unsafe { windows_sys::Win32::Storage::FileSystem::FlushFileBuffers(stream.as_raw_handle()) };
            assert_ne!(flushed, 0, "{}", std::io::Error::last_os_error());
        }
        std::fs::write(directory.join("client-ready"), b"ready").unwrap();
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
        while !directory.join("client-exit").exists() {
            assert!(std::time::Instant::now() < deadline);
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        return;
    }
    ai_hook::windows::review_queued_client_identity();
}
"""


def main() -> None:
    source_root = Path(sys.argv[1]).resolve()
    revision = subprocess.check_output(["git", "-C", str(source_root), "rev-parse", "HEAD"], text=True).strip()
    if revision != sys.argv[2]:
        raise ValueError(f"expected {sys.argv[2]}, checked out {revision}")
    OUT.mkdir(parents=True, exist_ok=True)
    directory = Path(tempfile.mkdtemp(prefix="pebrel-identity-review-"))
    (directory / "src").mkdir()
    source = source_root / "pebrel_app/src/ai_hook/windows.rs"
    transport = directory / "src/transport.rs"
    transport.write_text(source.read_text(encoding="utf-8") + PROBE, encoding="utf-8")
    manifest = """[package]
name = "pebrel-hook-identity-review"
version = "0.1.0"
edition = "2024"
[dependencies]
log = "=0.4.33"
windows-sys = { version = "=0.59.0", features = ["Win32_Foundation", "Win32_Storage_FileSystem", "Win32_System_IO", "Win32_System_Pipes", "Win32_System_Threading", "Win32_Security", "Wdk_System_SystemInformation", "Wdk_System_Threading"] }
[features]
legacy-shell = []
"""
    (directory / "Cargo.toml").write_text(manifest, encoding="utf-8")
    wrapper = WRAPPER.replace("__TRANSPORT__", transport.as_posix())
    wrapper = wrapper.replace("__PROCESS_TREE__", (source_root / "pebrel_app/src/process_tree.rs").as_posix())
    wrapper = wrapper.replace("__PROCESS_SNAPSHOT__", (source_root / "pebrel_app/src/platform/process_snapshot.rs").as_posix())
    (directory / "src/main.rs").write_text(wrapper, encoding="utf-8")
    build = subprocess.run(
        ["cargo", "+1.97.1", "build", "--manifest-path", str(directory / "Cargo.toml")],
        text=True, encoding="utf-8", errors="replace", capture_output=True, timeout=300,
    )
    (OUT / "build.log").write_text(build.stdout + build.stderr, encoding="utf-8")
    assert build.returncode == 0, "native build failed; inspect build.log"
    parent = directory / "claude.exe"
    shutil.copyfile(directory / "target/debug/pebrel-hook-identity-review.exe", parent)
    env = os.environ.copy()
    env["PEBREL_IDENTITY_QA_DIR"] = str(directory)
    result = subprocess.run([str(parent)], env=env, text=True, encoding="utf-8", errors="replace", capture_output=True, timeout=20)
    (OUT / "identity.log").write_text(result.stdout + result.stderr, encoding="utf-8")
    summary = {"source_commit": revision, "source_sha256": hashlib.sha256(source.read_bytes()).hexdigest(), "exit_code": result.returncode, "witness": result.stdout.strip(), "scope": "Unmodified transport, process_tree and native Windows process snapshot source; minimal envelope parser and AgentKind adapter."}
    (OUT / "summary.json").write_text(json.dumps(summary, indent=2), encoding="utf-8")
    print(json.dumps(summary), flush=True)
    assert result.returncode == 0
    assert "queued_owner=Some(" in result.stdout


if __name__ == "__main__":
    main()
