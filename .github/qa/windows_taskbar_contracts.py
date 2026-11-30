"""Compile and execute the actual shortcut module against temporary native Shell links."""
from pathlib import Path
import json
import os
import subprocess
import tempfile

if os.environ.get("RUNNER_ENVIRONMENT") != "github-hosted" or os.name != "nt":
    raise SystemExit("Requires an isolated Windows GitHub runner")
repo = Path.cwd()
source = repo / "pebrel_app/src/app_icon/windows/taskbar.rs"
body = source.read_text(encoding="utf-8")
set_string = body[body.index("fn set_string("):body.index("\nfn apply(")]
with tempfile.TemporaryDirectory(prefix="pebrel-shortcut-contracts-") as directory:
    root = Path(directory)
    (root / "Cargo.toml").write_text('''[package]
name = "taskbar-shortcut-contracts"
version = "0.1.0"
edition = "2024"
[lib]
path = "lib.rs"
[dependencies]
windows = { version = "=0.61.3", features = ["Win32_Foundation", "Win32_System_Com", "Win32_System_Com_StructuredStorage", "Win32_System_Variant", "Win32_UI_Shell", "Win32_UI_Shell_PropertiesSystem", "Win32_Storage_FileSystem"] }
tempfile = "3.12.0"
log = "0.4"
''', encoding="utf-8")
    code = '''#![allow(dead_code, unused_imports)]
mod brand { pub const NAME: &str = "Pebrel"; pub const WINDOWS_APP_ID: &str = "com.pebrel.terminal"; }
mod display { pub fn nebula_data_dir() -> std::path::PathBuf { std::env::temp_dir() } }
#[derive(Clone, Copy, PartialEq, Eq)]
enum AppIconName { Titanium }
mod app_icon { pub fn selected() -> crate::AppIconName { crate::AppIconName::Titanium } }
mod taskbar {
use crate::AppIconName;
use std::path::{Path,PathBuf};
use windows::core::{GUID,HSTRING};
use windows::Win32::Foundation::PROPERTYKEY;
use windows::Win32::System::Com::StructuredStorage::{PROPVARIANT,PROPVARIANT_0,PROPVARIANT_0_0,PROPVARIANT_0_0_0};
use windows::Win32::System::Variant::VT_LPWSTR;
use windows::Win32::UI::Shell::PropertiesSystem::IPropertyStore;
use windows::Win32::UI::Shell::SHStrDupW;
const APP_ID: PROPERTYKEY = PROPERTYKEY { fmtid: GUID::from_u128(0x9f4c2855_9f79_4b39_a8d0_e1d42de1d5f3), pid: 5 };
fn materialize(p:&Path,_v:AppIconName)->std::io::Result<PathBuf>{Ok(p.join("fixture.ico"))}
''' + set_string
    path = str(repo / "pebrel_app/src/app_icon/windows/taskbar/shortcuts.rs")
    code += "\n#[path=" + json.dumps(path) + "]\nmod shortcuts;\n}\n"
    (root / "lib.rs").write_text(code, encoding="utf-8")
    subprocess.run(["cargo", "test", "--manifest-path", str(root / "Cargo.toml"),
                    "--", "--test-threads=1"], check=True)
