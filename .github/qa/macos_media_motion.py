"""Check real wallpaper samples against the OS preference reported by AppKit."""

import argparse
from contextlib import contextmanager
import json
from pathlib import Path
import subprocess
import sys
import tempfile
import time

from macos_media_pixels import ResolvedApp, exercise, fixtures


def appkit_motion(utility):
    result = subprocess.run([str(utility), "motion"], check=True, capture_output=True, text=True)
    return json.loads(result.stdout)["reducedMotion"]


@contextmanager
def motion_setting(utility, enabled):
    options = ["com.apple.universalaccess", "reduceMotion"]
    previous = subprocess.run(["defaults", "read", *options], capture_output=True, text=True)
    old = previous.stdout.strip().lower() if previous.returncode == 0 else None
    if old not in (None, "0", "false", "no", "1", "true", "yes"):
        raise RuntimeError(f"Unexpected previous reduceMotion value {old!r}")
    state = {"previous": old, "requested": enabled, "appKitReducedMotion": appkit_motion(utility)}
    changed = enabled != state["appKitReducedMotion"]
    try:
        if changed:
            update = subprocess.run(["defaults", "write", *options, "-bool",
                                     "true" if enabled else "false"], capture_output=True, text=True)
            state["writeExit"] = update.returncode
            deadline = time.monotonic() + 6
            while True:
                state["appKitReducedMotion"] = appkit_motion(utility)
                if state["appKitReducedMotion"] == enabled or time.monotonic() >= deadline:
                    break
                time.sleep(0.15)
        yield state
    finally:
        if changed and state.get("writeExit") == 0:
            if old is None:
                restore = ["delete", *options]
            else:
                restore = ["write", *options, "-bool", "true" if old in ("1", "true", "yes") else "false"]
            subprocess.run(["defaults", *restore], check=True)


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("app", type=Path)
    parser.add_argument("utility", type=Path)
    parser.add_argument("output", type=Path)
    parser.add_argument("--gif", action="store_true")
    mode = parser.add_mutually_exclusive_group()
    mode.add_argument("--playback", action="store_true")
    mode.add_argument("--full-playback", action="store_true")
    args = parser.parse_args()
    out = args.output.resolve()
    out.mkdir(parents=True, exist_ok=True)
    app = ResolvedApp(args.app)
    report = {"cases": {}, "errors": []}
    try:
        with motion_setting(args.utility, not (args.playback or args.full_playback)) as state, tempfile.TemporaryDirectory() as tmp:
            report["system"] = state
            if state["appKitReducedMotion"] != state["requested"]:
                raise RuntimeError("AppKit did not apply the requested Reduce Motion preference")
            if args.full_playback:
                command = [sys.executable, str(Path(__file__).with_name("macos_media_pixels.py")),
                           str(args.app), str(args.utility), str(out)]
                if args.gif:
                    command.append("--gif")
                subprocess.run(command, check=True)
                return 0
            root = Path(tmp)
            fixtures(root)
            sources = [("video", "loop.mp4")]
            if args.gif:
                sources.append(("gif", "forever.gif"))
            for kind, filename in sources:
                duration = 16 if args.playback else 8
                data = exercise(app, args.utility, root / filename, kind, kind, duration, out, root, False)
                report["cases"][kind] = data
                if args.playback:
                    seq = data["transitions"]
                    if set(seq) != set(range(8)) or seq.count(0) < 2:
                        report["errors"].append(f"{kind} should play the eight-color loop: {seq}")
                elif data["transitions"] != [0] or sum(c == 0 for _, c in data["samples"]) < 4:
                    report["errors"].append(f"{kind} should retain the first color: {data['transitions']}")
    except (OSError, RuntimeError, ValueError, subprocess.SubprocessError) as error:
        report["errors"].append(f"{type(error).__name__}: {error}")
    finally:
        app.close()
        name = "system-playback.json" if args.playback or args.full_playback else "motion.json"
        (out / name).write_text(json.dumps(report, indent=2) + "\n", encoding="utf-8")
    print(json.dumps({"system": report.get("system"), "errors": report["errors"]}))
    return int(bool(report["errors"]))


if __name__ == "__main__":
    raise SystemExit(main())
