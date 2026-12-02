"""Add source selection and timestamps only to the diagnostic product build."""
from pathlib import Path
import os
import runpy
import subprocess

if os.environ.get("RUNNER_ENVIRONMENT") != "github-hosted":
    raise SystemExit("Requires an isolated hosted Windows runner")
# Use the product revision before the unsuccessful AppsFolder experiment.
revision = "0b68fcd82b7cc9598a0e9ec82038e0534edf183e"
subprocess.run(["git", "fetch", "--depth=1", "https://github.com/Kuddev/pebrel.git", revision], check=True)
for file in ("nebula_app/src/app_icon.rs", "nebula_app/src/app_icon/windows/taskbar/shortcuts.rs"):
    Path(file).write_bytes(subprocess.check_output(["git", "show", revision + ":" + file]))
path = Path("nebula_app/src/app_icon.rs")
source = path.read_text(encoding="utf-8")
anchor = "        taskbar::set_window(hwnd, variant);"
assert source.count(anchor) == 1
source = source.replace(anchor, anchor + '''
        let variant = std::env::var("PEBREL_QA_WINDOW_PALETTE").ok()
            .and_then(|name| AppIconName::from_settings(&name)).unwrap_or(variant);
''')
anchor = "                    unsafe { SendMessageW(hwnd, WM_SETICON, slot as usize, icon.0 as isize) };"
assert source.count(anchor) == 1
source = source.replace(anchor, anchor + '''
                    super::qa_event(&format!("window hwnd={hwnd:p} slot={slot} variant={variant:?}"));
''')
source += '''
#[cfg(windows)]
fn qa_event(message: &str) {
    use std::io::Write as _;
    let Some(path) = std::env::var_os("PEBREL_QA_TRAY_EVENTS") else {return};
    let path = std::path::PathBuf::from(path).with_file_name("shell-events.txt");
    if let Ok(mut stream) = std::fs::OpenOptions::new().append(true).create(true).open(path) {
        let ms = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_millis();
        let _ = writeln!(stream, "{ms} {:?} {message}", std::thread::current().id());
    }
}
'''
path.write_text(source, encoding="utf-8")
path = Path("nebula_app/src/app_icon/windows/taskbar/shortcuts.rs")
source = path.read_text(encoding="utf-8")
anchor = '    if !owned.is_empty() && changed {'
assert source.count(anchor) == 1
source = source.replace(anchor, '''    crate::app_icon::qa_event(&format!("owned={owned:?}, changed={changed}, variant={variant:?}"));
''' + anchor)
start = source.index("fn notify_resource_change(")
prefix, notify = source[:start], source[start:]
for anchor, detail in (("    let path = HSTRING::from(icon.as_os_str());","resource-start"),
                       ("        SHChangeNotify(SHCNE_ASSOCCHANGED,","resource-return"),
                       ("        for shortcut in shortcuts {","association-return"),
                       ("            let path = HSTRING::from(shortcut.as_os_str());","link-start")):
    assert notify.count(anchor) == 1
    notify = notify.replace(anchor, f'        crate::app_icon::qa_event("{detail}");\n' + anchor)
anchor = '        }\n    }\n}\n\n#[cfg(test)]'
assert notify.count(anchor) == 1
notify = notify.replace(anchor, '            crate::app_icon::qa_event("link-return");\n' + anchor)
path.write_text(prefix + notify, encoding="utf-8")
build = Path(".github/qa/windows_tray_build.py")
text = build.read_text(encoding="utf-8").replace('"product_logic_changed_by_probe": False',
    '"product_logic_changed_by_probe": True, "source_probe": "optional HWND palette override and notification timing"')
text = text.replace('a7a292f0cc455880a0bb4f2699eb2e1032ae68ad', revision)
exec(compile(text, str(build), "exec"))
