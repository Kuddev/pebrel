"""Launch only the product under the existing ordinary-user conformance adapter."""
import json
import os
from pathlib import Path
import subprocess
import sys

request = json.loads(Path(sys.argv[1]).read_text(encoding="utf-8"))
config = Path(os.environ["PEBREL_CONFIG_DIR"])
try:
    settings = config / "pebrel_settings.txt"
    with settings.open("r+b"):
        pass
    probe = config / "ordinary-write-probe"
    probe.write_text("synthetic probe", encoding="utf-8")
    probe.unlink()
    print("ordinary synthetic settings path is writable", flush=True)
except OSError as error:
    raise RuntimeError(f"ordinary synthetic settings path is not writable: {error}")
process = subprocess.Popen(request["arguments"])
Path(sys.argv[2]).write_text(json.dumps({"pid": process.pid}), encoding="utf-8")
raise SystemExit(process.wait())
