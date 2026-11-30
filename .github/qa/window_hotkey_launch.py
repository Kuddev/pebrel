"""Launch only the product under the existing ordinary-user conformance adapter."""
import json
from pathlib import Path
import subprocess
import sys

request = json.loads(Path(sys.argv[1]).read_text(encoding="utf-8"))
process = subprocess.Popen(request["arguments"])
Path(sys.argv[2]).write_text(json.dumps({"pid": process.pid}), encoding="utf-8")
raise SystemExit(process.wait())
