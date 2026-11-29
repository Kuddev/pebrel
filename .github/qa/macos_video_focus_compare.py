"""Compare actual desktop frame samples from the published and corrected macOS apps."""

import argparse
import json
from pathlib import Path
import subprocess
import sys

parser = argparse.ArgumentParser()
parser.add_argument("observer", type=Path)
parser.add_argument("utility", type=Path)
parser.add_argument("published", type=Path)
parser.add_argument("candidate", type=Path)
parser.add_argument("output", type=Path)
args = parser.parse_args()
args.output.mkdir(parents=True, exist_ok=True)
report = {"cases": {}, "errors": []}
for name, app in (("published", args.published), ("candidate", args.candidate)):
    out = args.output / name
    completed = subprocess.run([sys.executable, str(args.observer / "macos_media_focus.py"),
                                str(app), str(args.utility), str(out)])
    result = json.loads((out / "focus.json").read_text(encoding="utf-8"))
    report["cases"][name] = result
    case = result.get("cases", {}).get("video", {})
    if name == "published":
        expected = ["video: the visible desktop region did not hold one wallpaper frame without focus"]
        if completed.returncode != 1 or result.get("errors") != expected or len(set(case.get("away", []))) < 3:
            report["errors"].append("the published package did not reproduce continued playback after focus left")
    elif completed.returncode != 0 or result.get("errors"):
        report["errors"].append("the corrected package did not pause and resume in the same visible window")
(args.output / "comparison.json").write_text(json.dumps(report, indent=2) + "\n", encoding="utf-8")
print(json.dumps({"errors": report["errors"]}))
raise SystemExit(int(bool(report["errors"])))
