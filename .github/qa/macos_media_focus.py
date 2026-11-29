"""Sample visible desktop pixels while a second application's small window owns keyboard focus."""

import argparse
import json
from pathlib import Path
import subprocess
import tempfile
import time

from macos_media_motion import motion_setting
from macos_media_pixels import ResolvedApp, Samples, control, fixtures, transitions, wallpaper_window


def exercise_focus(app, utility, media, kind, root, out):
    with wallpaper_window(app, utility, media, kind, kind, out, root) as (pid, window, destination):
        b = window["bounds"]
        x, y = round(b["X"] + b["Width"] * 0.65), round(b["Y"] + b["Height"] * 0.58)
        width, height = round(b["Width"] * 0.07), round(b["Height"] * 0.09)
        region = f"{x},{y},{width},{height}"
        samples = Samples(window["id"], destination, pid, utility, region)
        result = {"window": window, "screenRegion": region, "errors": []}
        before = samples.sequence(3.5)
        result["before"] = transitions(before)
        events = destination / "focus-control.json"
        reference = subprocess.Popen([str(utility), "focusReference", str(events)])
        try:
            deadline = time.monotonic() + 8
            while not events.exists() and time.monotonic() < deadline:
                time.sleep(0.1)
            control(utility, "show", reference.pid)
            time.sleep(1.0)
            other = control(utility, "window", reference.pid)
            background = control(utility, "window", pid)
            result.update(reference=other, background=background)
            r = other["bounds"]
            separate = (x + width <= r["X"] or x >= r["X"] + r["Width"]
                        or y + height <= r["Y"] or y >= r["Y"] + r["Height"])
            if not (other["active"] and background["onscreen"] and not background["active"]
                    and not background["hidden"] and background["id"] == window["id"] and separate):
                raise RuntimeError("a separate foreground window did not leave the sampled product region visible")
            away = samples.sequence(4.4)
            result["away"] = transitions(away)
            end = control(utility, "window", pid)
            result["backgroundEnd"] = end
            if end["active"] or not end["onscreen"] or end["hidden"]:
                result["errors"].append("the product lost background visibility during sampling")
            if len(away) < 4 or any(color is None for _, color in away) or len(result["away"]) != 1:
                result["errors"].append("the visible desktop region did not hold one wallpaper frame without focus")
        finally:
            reference.terminate()
            try:
                reference.wait(timeout=4)
            except subprocess.TimeoutExpired:
                reference.kill()
                reference.wait(timeout=4)
        control(utility, "show", pid)
        time.sleep(0.6)
        after = control(utility, "window", pid)
        result["foreground"] = after
        result["resumed"] = transitions(samples.sequence(3.2))
        if not (window["active"] and after["active"] and after["id"] == window["id"]
                and len(set(result["before"])) >= 2 and len(set(result["resumed"])) >= 2):
            result["errors"].append("moving wallpaper was not observed both before and after restoring focus")
        return result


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
        with motion_setting(args.utility, False) as system, tempfile.TemporaryDirectory() as tmp:
            report["system"] = system
            if system["appKitReducedMotion"]:
                raise RuntimeError("AppKit did not disable Reduce Motion for the focus comparison")
            root = Path(tmp)
            fixtures(root)
            sources = [("video", "loop.mp4")] + ([("gif", "forever.gif")] if args.gif else [])
            for kind, name in sources:
                try:
                    observed = exercise_focus(app, args.utility, root / name, kind, root, out)
                    report["cases"][kind] = observed
                    report["errors"].extend(f"{kind}: {error}" for error in observed["errors"])
                except (OSError, RuntimeError, ValueError, subprocess.SubprocessError) as error:
                    report["errors"].append(f"{kind}: {error}")
    except (OSError, RuntimeError, ValueError, subprocess.SubprocessError) as error:
        report["errors"].append(str(error))
    finally:
        app.close()
        (out / "focus.json").write_text(json.dumps(report, indent=2) + "\n", encoding="utf-8")
    print(json.dumps(report))
    return int(bool(report["errors"]))


if __name__ == "__main__":
    raise SystemExit(main())
