"""Instrument only the disposable Windows QA build with tray observations."""
from pathlib import Path
import hashlib
import json
import os
import subprocess

if os.environ.get("RUNNER_ENVIRONMENT") != "github-hosted":
    raise SystemExit("This probe builds only on an isolated hosted Windows runner")
subprocess.run(["git", "diff", "--exit-code", "f4e42e4e6e0e6baf515fe4299eecde3a862b55b9", "HEAD", "--", ".", ":(exclude).github/qa", ":(exclude).github/workflows/qa-main-icon.yml"], check=True)
path = Path("pebrel_app/src/tray.rs")
source = path.read_text(encoding="utf-8")
anchor = "        match msg {\n            WM_APP_TRAY =>"
assert source.count(anchor) == 1
probe = """        if msg == 0x804e {
            use windows_sys::Win32::UI::Shell::{NOTIFYICONIDENTIFIER, Shell_NotifyIconGetRect};
            let data = notify_data(hwnd);
            let identity = NOTIFYICONIDENTIFIER {
                cbSize: std::mem::size_of::<NOTIFYICONIDENTIFIER>() as u32,
                hWnd: hwnd, uID: data.uID, guidItem: data.guidItem,
            };
            let mut rect: windows_sys::Win32::Foundation::RECT = unsafe { std::mem::zeroed() };
            let registered = unsafe { Shell_NotifyIconGetRect(&identity, &mut rect) } >= 0;
            let added = ICONS.with(|slot| slot.borrow().as_ref().is_some_and(|icons| icons.added));
            return 0x100 | ((crate::app_icon::selected() as isize) << 1) | isize::from(registered)
                | (isize::from(state().enabled) << 9) | (isize::from(added) << 10);
        }
        if msg == 0x804f {
            // Synthetic attention input; the icon rendering and shell update stay production code.
            super::update(if wparam != 0 {
                vec![super::TrayAgent {
                    window: winit::window::WindowId::dummy(),
                    pane: 1,
                    label: "QA attention fixture".to_owned(),
                    needs_attention: true,
                }]
            } else { Vec::new() });
            return 0;
        }
"""
instrumented = source.replace(anchor, probe + anchor)
instrumented = instrumented.replace("windows_sys::Win32::UI::Shell::Shell_NotifyIconW(", "qa_notify_icon(")
instrumented = instrumented.replace("Shell_NotifyIconW(", "qa_notify_icon(")
trace = r'''    fn qa_notify_icon(action: u32, data: *const windows_sys::Win32::UI::Shell::NOTIFYICONDATAW) -> i32 {
        use std::io::Write as _;
        unsafe { windows_sys::Win32::Foundation::SetLastError(0) };
        let result = unsafe { windows_sys::Win32::UI::Shell::Shell_NotifyIconW(action, data) };
        let error = unsafe { windows_sys::Win32::Foundation::GetLastError() };
        if let Some(path) = std::env::var_os("PEBREL_QA_TRAY_EVENTS")
            && let Ok(mut file) = std::fs::OpenOptions::new().create(true).append(true).open(path) {
            let data = unsafe { &*data };
            let _ = writeln!(file, "action={} result={} error={} size={} flags={} hwnd={} icon={}",
                action, result, error, data.cbSize, data.uFlags, data.hWnd as usize, data.hIcon as usize);
        }
        result
    }

'''
instrumented = instrumented.replace("    fn post(message: u32) {", trace + "    fn post(message: u32) {")
path.write_text(instrumented, encoding="utf-8")
Path("tray-source.json").write_text(json.dumps({
    "source_commit": subprocess.check_output(["git", "rev-parse", "HEAD"], text=True).strip(),
    "tray_source_sha256": hashlib.sha256(source.encode()).hexdigest(),
    "probe": "native call results, registration/selection readout and synthetic attention fixture",
    "product_logic_changed_by_probe": False,
    "product_revision": "f4e42e4e6e0e6baf515fe4299eecde3a862b55b9",
}, indent=2) + "\n", encoding="utf-8")
subprocess.run(["cargo", "build", "--locked", "--config", ".github/ci-profile.toml",
                "--profile", "ci", "-p", "pebrel", "--bin", "pebrel",
                "--features", "gpui-shell"], check=True)

exe = Path("target/ci/pebrel.exe")
manifest = Path("tray-source.json")
record = json.loads(manifest.read_text())
record["exe_sha256"] = hashlib.file_digest(exe.open("rb"), "sha256").hexdigest()
manifest.write_text(json.dumps(record, indent=2), encoding="utf-8")
