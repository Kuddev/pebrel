"""Build a fixed production source and verify the downloaded public control."""
from pathlib import Path
import hashlib
import json
import os
import shutil
import subprocess
import sys
import zipfile

if os.environ.get("RUNNER_ENVIRONMENT") != "github-hosted":
    raise SystemExit("Run only in the disposable hosted native QA job")
source = "5b27da71845a4dd21ebe25c3ecd8679bf6e89412"
subprocess.run(["git", "diff", "--exit-code", source, "HEAD", "--", "nebula_app", "nebula_hook", "nebula_settings", "Cargo.toml", "Cargo.lock"], check=True)
if len(sys.argv) > 2:
    previous = Path(sys.argv[2])
    receipt = json.loads((previous / "admin-workspace-source.json").read_text(encoding="utf-8"))
    binary = previous / "target/ci/pebrel.exe"
    assert receipt["product_source"] == source
    assert hashlib.file_digest(binary.open("rb"), "sha256").hexdigest() == receipt["product_sha256"]
    Path("target/ci").mkdir(parents=True, exist_ok=True)
    shutil.copy2(binary, "target/ci/pebrel.exe")
else:
    subprocess.run(["cargo", "build", "--locked", "--config", ".github/ci-profile.toml", "--profile", "ci", "-p", "nebula", "--bin", "pebrel", "--features", "gpui-shell"], check=True)
for name in ("conpty.dll", "OpenConsole.exe"):
    shutil.copy2(Path("assets/windows/conhost") / name, Path("target/ci") / name)
arch = sys.argv[1]
name = f"Pebrel-v2.6.3-windows-{arch}.zip"
subprocess.run(["gh", "release", "download", "v2.6.3", "-R", "Kuddev/pebrel", "-p", name, "-p", "SHA256SUMS", "-D", "baseline-download"], check=True)
archive = Path("baseline-download") / name
actual = hashlib.file_digest(archive.open("rb"), "sha256").hexdigest()
sums = Path("baseline-download/SHA256SUMS").read_text()
rows = [line.split() for line in sums.splitlines() if line.strip()]
expected = [parts[0] for parts in rows if len(parts) == 2 and parts[1].lstrip("*") == name]
assert expected == [actual], (name, expected, actual)
with zipfile.ZipFile(archive) as package:
    assert package.testzip() is None
    package.extractall("baseline-unpacked")
apps = list(Path("baseline-unpacked").rglob("pebrel.exe"))
assert len(apps) == 1
shutil.copytree(apps[0].parent, "baseline")
Path("admin-workspace-source.json").write_text(json.dumps({
    "qa_source": subprocess.check_output(["git", "rev-parse", "HEAD"], text=True).strip(),
    "product_source": source,
    "product_sha256": hashlib.file_digest(Path("target/ci/pebrel.exe").open("rb"), "sha256").hexdigest(),
    "baseline_tag": "v2.6.3", "baseline_asset": name,
    "baseline_asset_sha256": actual,
    "baseline_executable_sha256": hashlib.file_digest(Path("baseline/pebrel.exe").open("rb"), "sha256").hexdigest(),
    "product_instrumentation": False,
    "reused_build_run": 46548546074 if len(sys.argv) > 2 else None,
}, indent=2) + "\n", encoding="utf-8")
