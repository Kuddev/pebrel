#!/usr/bin/env python3
"""Compile exact production adapters and compare them on an isolated D-Bus."""
from pathlib import Path
import hashlib
import json
import os
import subprocess
import sys
import time
import tomllib
import urllib.request

ROOT = Path(__file__).resolve().parents[3]
OUT = ROOT / "portal-evidence"
BASELINE = "5b906f73"
CANDIDATE = "117b1da9"
ADAPTER = "pebrel_app/src/platform/global_shortcut/portal.rs"


def command(args, **kwargs):
    return subprocess.run(args, text=True, encoding="utf-8", errors="replace", capture_output=True, **kwargs)


def session(binary, output):
    provider = subprocess.Popen(["/usr/bin/python3", str(Path(__file__).with_name("provider.py")), str(output / "provider.jsonl")])
    try:
        for _ in range(100):
            if (output / "provider.jsonl").exists():
                break
            if provider.poll() is not None:
                raise RuntimeError("portal provider exited")
            time.sleep(.02)
        result = command([binary], timeout=60)
        (output / "native.log").write_text(result.stdout + result.stderr, encoding="utf-8")
        return result.returncode
    finally:
        provider.terminate()
        provider.wait(timeout=3)


def main():
    OUT.mkdir(exist_ok=True)
    build = ROOT / "tmp/portal-shortcut-probe"
    build.mkdir(parents=True, exist_ok=True)
    packages = tomllib.loads((ROOT / "Cargo.lock").read_text())["package"]
    versions = {pkg["name"]: pkg["version"] for pkg in packages}
    manifest = '[package]\nname="pebrel-portal-probe"\nversion="0.0.0"\nedition="2024"\n[workspace]\n[[bin]]\nname="portal-probe"\npath="main.rs"\n[[test]]\nname="dispatch"\npath="dispatch.rs"\n[[test]]\nname="focus"\npath="focus.rs"\n[[test]]\nname="parse"\npath="parse.rs"\n[dependencies]\n'
    for name in ("futures", "global-hotkey", "serde_json", "log", "x11rb"):
        manifest += f'{name}="={versions[name]}"\n'
    manifest += f'ashpd={{version="={versions["ashpd"]}",default-features=false,features=["global_shortcuts","async-io"]}}\n'
    manifest += f'tokio={{version="={versions["tokio"]}",features=["rt","time","sync","macros"]}}\n'
    (build / "Cargo.toml").write_text(manifest)
    (build / "main.rs").write_bytes(Path(__file__).with_name("harness.rs").read_bytes())
    dispatcher_path = "pebrel_app/src/gpui_shell/workspace/quick_terminal.rs"
    dispatcher = subprocess.check_output(["git", "show", f"{CANDIDATE}:{dispatcher_path}"], cwd=ROOT).decode()
    declarations = dispatcher[dispatcher.index("#[derive(Clone, Copy, Debug, PartialEq, Eq)]"):dispatcher.index("const POLL_INTERVAL:")]
    functions = dispatcher[dispatcher.index("fn dispatch_events("):]
    (build / "dispatch.rs").write_text("use global_hotkey::{hotkey::HotKey, GlobalHotKeyEvent, HotKeyState};\n" + declarations + functions)
    (OUT / "dispatcher-source.txt").write_text(f"{CANDIDATE}\n{dispatcher_path}\nsha256 {hashlib.sha256(dispatcher.encode()).hexdigest()}\n")
    fork = "8088bac944afedf2fc3056bf968fbbcea3cdc87d"
    with urllib.request.urlopen(f"https://raw.githubusercontent.com/Kuddev/zed/{fork}/crates/gpui_linux/src/linux/x11/client.rs", timeout=30) as response:
        client = response.read().decode()
    helper = client[client.index("fn changes_keyboard_focus("):client.index("// Adapted from:", client.index("fn changes_keyboard_focus("))]
    test_start = client.index("    #[test]\n    fn passive_grabs_preserve_focus_but_real_focus_changes_are_applied")
    test_end = client.index("\n    fn test_keymap", test_start)
    (build / "focus.rs").write_text("use x11rb::protocol::xproto;\n" + helper + client[test_start:test_end])
    assert "Event::FocusIn(event) if changes_keyboard_focus(event.mode)" in client
    assert "Event::FocusOut(event) if changes_keyboard_focus(event.mode)" in client
    (OUT / "focus-source.txt").write_text(f"{fork}\ncrates/gpui_linux/src/linux/x11/client.rs\nsha256 {hashlib.sha256(client.encode()).hexdigest()}\n")
    summary = []
    for variant, revision in (("baseline", BASELINE), ("candidate", CANDIDATE)):
        output = OUT / variant
        output.mkdir(exist_ok=True)
        source = subprocess.check_output(["git", "show", f"{revision}:{ADAPTER}"], cwd=ROOT)
        (build / "portal-source.rs").write_bytes(source)
        adapter = subprocess.check_output(["git", "show", f"{CANDIDATE}:pebrel_app/src/platform/global_shortcut.rs"], cwd=ROOT).decode()
        parser = adapter[adapter.index("pub(crate) fn parse("):]
        (build / "main.rs").write_text(Path(__file__).with_name("harness.rs").read_text() + "\n" + parser)
        (build / "parse.rs").write_text(parser)
        (output / "source.txt").write_text(f'{subprocess.check_output(["git","rev-parse",revision],cwd=ROOT,text=True).strip()}\n{ADAPTER}\nsha256 {hashlib.sha256(source).hexdigest()}\n')
        compiled = command(["cargo", "build", "--manifest-path", str(build / "Cargo.toml")], cwd=ROOT, timeout=900)
        (output / "compile.log").write_text(compiled.stdout + compiled.stderr)
        if compiled.returncode:
            raise RuntimeError(f"{variant}: production adapter did not compile")
        witness = command(["dbus-run-session", "--", "/usr/bin/python3", __file__, "--session", str(build / "target/debug/portal-probe"), str(output)], cwd=ROOT, timeout=90)
        (output / "session.log").write_text(witness.stdout + witness.stderr)
        summary.append({"variant": variant, "source": revision, "compileExit": compiled.returncode, "nativeExit": witness.returncode, "nativeOutput": (output / "native.log").read_text() if (output / "native.log").exists() else "missing"})
        (OUT / "summary.json").write_text(json.dumps(summary, indent=2))
        print(json.dumps(summary[-1]), flush=True)
    dispatch = command(["cargo", "test", "--manifest-path", str(build / "Cargo.toml"), "--test", "dispatch", "--", "--nocapture"], cwd=ROOT, timeout=120)
    (OUT / "dispatcher-tests.log").write_text(dispatch.stdout + dispatch.stderr)
    summary.append({"scope": "production dispatcher and its original regression tests", "source": CANDIDATE, "exit": dispatch.returncode, "output": dispatch.stdout})
    (OUT / "summary.json").write_text(json.dumps(summary, indent=2))
    print(json.dumps(summary[-1]), flush=True)
    focus = command(["cargo", "test", "--manifest-path", str(build / "Cargo.toml"), "--test", "focus", "--", "--nocapture"], cwd=ROOT, timeout=120)
    (OUT / "focus-tests.log").write_text(focus.stdout + focus.stderr)
    summary.append({"scope": "exact pinned X11 focus mode helper and original positive/negative regression", "source": fork, "exit": focus.returncode, "output": focus.stdout})
    (OUT / "summary.json").write_text(json.dumps(summary, indent=2))
    print(json.dumps(summary[-1]), flush=True)
    parser_test = command(["cargo", "test", "--manifest-path", str(build / "Cargo.toml"), "--test", "parse", "--", "--nocapture"], cwd=ROOT, timeout=120)
    (OUT / "parser-tests.log").write_text(parser_test.stdout + parser_test.stderr)
    summary.append({"scope": "production recorded modifier parser regression", "source": CANDIDATE, "exit": parser_test.returncode, "output": parser_test.stdout})
    (OUT / "summary.json").write_text(json.dumps(summary, indent=2))
    print(json.dumps(summary[-1]), flush=True)
    assert parser_test.returncode == 0, "recorded Command/Windows modifier failed"
    assert focus.returncode == 0, "X11 focus mode regression failed"
    assert summary[0]["nativeExit"] != 0, "baseline failed to reproduce unordered signal consumption"
    assert summary[1]["nativeExit"] == 0, "candidate portal contract failed"
    assert dispatch.returncode == 0, "native event routing regressions failed"


if __name__ == "__main__":
    if len(sys.argv) > 1 and sys.argv[1] == "--session":
        sys.exit(session(sys.argv[2], Path(sys.argv[3])))
    main()
