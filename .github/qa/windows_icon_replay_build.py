"""Let the timing observer request the ordinary Rust notification on its original worker."""
from pathlib import Path
import os

if os.environ.get("RUNNER_ENVIRONMENT") != "github-hosted":
    raise SystemExit("Requires an isolated hosted Windows runner")
source_build = Path(".github/qa/windows_icon_source_build.py")
source = source_build.read_text(encoding="utf-8")
anchor = 'path.write_text(prefix + notify, encoding="utf-8")'
assert source.count(anchor) == 1
target = '''        notify_resource_change(resource.path(), &owned);'''
after_original = '''
        let location = resource.path().to_path_buf();
        drop(resource);
        let Some(events) = std::env::var_os("PEBREL_QA_TRAY_EVENTS") else { return Ok(()) };
        let marker = std::path::PathBuf::from(events).with_file_name(
            format!("replay-{}.request", variant.settings_value()));
        for _ in 0..150 {
            if std::fs::remove_file(&marker).is_ok() {
                crate::app_icon::qa_event("replay-start");
                notify_resource_change(&location, &owned);
                crate::app_icon::qa_event("replay-finished");
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(100));
        }
'''
replacement = (f'assert prefix.count({target!r}) == 1\n'
               f'prefix = prefix.replace({target!r}, {target + after_original!r})\n' + anchor)
exec(compile(source.replace(anchor, replacement), str(source_build), "exec"))
