"""Check real wallpaper samples against the OS preference reported by AppKit."""

import argparse
from contextlib import contextmanager
import json
from pathlib import Path
import subprocess
import tempfile
import time

from macos_media_pixels import ResolvedApp, exercise, fixtures


@contextmanager
def reduced_motion(utility):
    options = ["com.apple.universalaccess", "reduceMotion"]
    previous = subprocess.run(["defaults", "read", *options], capture_output=True, text=True)
    state = {"previous": previous.stdout.strip() if previous.returncode == 0 else None}
    update = subprocess.run(["defaults", "write", *options, "-bool", "true"],
                            capture_output=True, text=True)
    try:
        state["writeExit"] = update.returncode
        deadline = time.monotonic() + 4
        while True:
            result = subprocess.run([str(utility), "motion"], check=True, capture_output=True, text=True)
            state["appKitReducedMotion"] = json.loads(result.stdout)["reducedMotion"]
            if state["appKitReducedMotion"] or time.monotonic() >= deadline:
                break
            time.sleep(0.15)
        yield state
    finally:
        if update.returncode == 0:
            restore = (["delete", *options] if state["previous"] is None else
                       ["write", *options, "-bool", state["previous"]])
            subprocess.run(["defaults", *restore], check=True)


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("app", type=Path)
    parser.add_argument("utility", type=Path)
    parser.add_argument("output", type=Path)
    parser.add_argument("--gif", action="store_true")
    args = parser.parse_args()
    out = args.output.resolve()
    out.mkdir(parents=True, exist_ok=True)
    app = ResolvedApp(args.app)
    report = {"cases": {}, "errors": []}
    try:
        with reduced_motion(args.utility) as state, tempfile.TemporaryDirectory() as tmp:
            report["system"] = state
            if not state["appKitReducedMotion"]:
                raise RuntimeError("AppKit did not enable Reduce Motion on this runner")
            root = Path(tmp)
            fixtures(root)
            sources = [("video", "loop.mp4")]
            if args.gif:
                sources.append(("gif", "forever.gif"))
            for kind, filename in sources:
                data = exercise(app, args.utility, root / filename, kind, kind, 8, out, root, False)
                report["cases"][kind] = data
                if data["transitions"] != [0] or sum(c == 0 for _, c in data["samples"]) < 4:
                    report["errors"].append(f"{kind} should retain the first color: {data['transitions']}")
    except (OSError, RuntimeError, ValueError, subprocess.SubprocessError) as error:
        report["errors"].append(f"{type(error).__name__}: {error}")
    finally:
        app.close()
        (out / "motion.json").write_text(json.dumps(report, indent=2) + "\n", encoding="utf-8")
    print(json.dumps({"system": report.get("system"), "errors": report["errors"]}))
    return int(bool(report["errors"]))


if __name__ == "__main__":
    raise SystemExit(main())
