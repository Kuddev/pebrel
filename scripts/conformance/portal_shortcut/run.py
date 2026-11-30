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

ROOT = Path(__file__).resolve().parents[3]
OUT = ROOT / "portal-evidence"
BASELINE = "5b906f73"
CANDIDATE = "108527e4"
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
    manifest = '[package]\nname="pebrel-portal-probe"\nversion="0.0.0"\nedition="2024"\n[workspace]\n[[bin]]\nname="portal-probe"\npath="main.rs"\n[dependencies]\n'
    for name in ("futures", "global-hotkey", "serde_json", "log"):
        manifest += f'{name}="={versions[name]}"\n'
    manifest += f'ashpd={{version="={versions["ashpd"]}",default-features=false,features=["global_shortcuts","async-io"]}}\n'
    manifest += f'tokio={{version="={versions["tokio"]}",features=["rt","time","sync","macros"]}}\n'
    (build / "Cargo.toml").write_text(manifest)
    (build / "main.rs").write_bytes(Path(__file__).with_name("harness.rs").read_bytes())
    summary = []
    for variant, revision in (("baseline", BASELINE), ("candidate", CANDIDATE)):
        output = OUT / variant
        output.mkdir(exist_ok=True)
        source = subprocess.check_output(["git", "show", f"{revision}:{ADAPTER}"], cwd=ROOT)
        (build / "portal-source.rs").write_bytes(source)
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
    assert summary[0]["nativeExit"] != 0, "baseline failed to reproduce unordered signal consumption"
    assert summary[1]["nativeExit"] == 0, "candidate portal contract failed"


if __name__ == "__main__":
    if len(sys.argv) > 1 and sys.argv[1] == "--session":
        sys.exit(session(sys.argv[2], Path(sys.argv[3])))
    main()
