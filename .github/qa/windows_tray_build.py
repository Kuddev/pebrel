"""Instrument only the disposable Windows QA build with tray observations."""
from pathlib import Path
import hashlib
import json
import os
import subprocess

if os.environ.get("RUNNER_ENVIRONMENT") != "github-hosted":
    raise SystemExit("This probe builds only on an isolated hosted Windows runner")
path = Path("pebrel_app/src/tray.rs")
source = path.read_text(encoding="utf-8")
anchor = "        match msg {\n            WM_APP_TRAY =>"
assert source.count(anchor) == 1
probe = """        if msg == 0x804e {
            use windows_sys::Win32::UI::Shell::{NIM_MODIFY, Shell_NotifyIconW};
            let data = notify_data(hwnd);
            let registered = unsafe { Shell_NotifyIconW(NIM_MODIFY, &data) } != 0;
            return 0x100 | ((crate::app_icon::selected() as isize) << 1) | isize::from(registered);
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
path.write_text(source.replace(anchor, probe + anchor), encoding="utf-8")
Path("tray-source.json").write_text(json.dumps({
    "source_commit": subprocess.check_output(["git", "rev-parse", "HEAD"], text=True).strip(),
    "tray_source_sha256": hashlib.sha256(source.encode()).hexdigest(),
    "probe": "read-only registration/palette query plus synthetic attention fixture",
    "product_logic_changed": False,
}, indent=2) + "\n", encoding="utf-8")
subprocess.run(["cargo", "build", "--locked", "--config", ".github/ci-profile.toml",
                "--profile", "ci", "-p", "pebrel", "--bin", "pebrel",
                "--features", "gpui-shell"], check=True)
