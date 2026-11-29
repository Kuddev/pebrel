"""Compare packaged H.264 playback to the system preference and a native listener."""

import argparse
import json
from pathlib import Path
import subprocess
import tempfile
import time

from macos_media_motion import motion_setting
from macos_media_pixels import ResolvedApp, Samples, control, fixtures, transitions, wallpaper_window


def phases(samples, seconds):
    rows = samples.sequence(seconds)
    return {"samples": rows, "transitions": transitions(rows)}


def loops(observation):
    seen = observation["transitions"]
    return set(seen) == set(range(8)) and seen.count(0) >= 2


def holds(observation, expected=None):
    seen = observation["transitions"]
    rows = observation["samples"]
    return (len(seen) == 1 and (expected is None or seen == [expected])
            and len(rows) >= 4 and all(color == seen[0] for _, color in rows[-4:]))


def inspect_startup(app, utility, enabled, root, out):
    with motion_setting(utility, enabled) as state:
        if state["appKitReducedMotion"] != enabled:
            raise RuntimeError(f"AppKit did not apply the startup preference: {state}")
        with wallpaper_window(app, utility, root / "loop.mp4", "video", "window", out, root) as (pid, window, dest):
            samples = Samples(window["id"], dest, pid, utility)
            return {"system": state, "window": window, **phases(samples, 16)}


def read_events(path):
    return json.loads(path.read_text(encoding="utf-8")) if path.exists() else []


def observe_change(samples, utility, settings, pid, enabled, events):
    count = len(read_events(events))
    result = subprocess.run([str(settings), str(enabled).lower()], capture_output=True, text=True, timeout=35)
    state = json.loads(result.stdout)
    if result.returncode:
        subprocess.run(["screencapture", "-x", str(events.parent / f"settings-{enabled}.png")], check=False)
        control(utility, "show", pid)
        raise RuntimeError(f"System Settings could not apply Reduce Motion: {state}")
    control(utility, "show", pid)
    deadline = time.monotonic() + 6
    while time.monotonic() < deadline:
        if any(row["reducedMotion"] == enabled for row in read_events(events)[count:]):
            break
        time.sleep(0.1)
    time.sleep(0.75)
    return {"system": state, "nativeEvents": read_events(events)[count:], **phases(samples, 6)}


def inspect_running(app, utility, listener, settings, root, out, report):
    out.mkdir(parents=True, exist_ok=True)
    events = out / "appkit-events.json"
    with motion_setting(utility, False) as initial:
        if initial["appKitReducedMotion"]:
            raise RuntimeError(f"AppKit did not enable playback for the running test: {initial}")
        with wallpaper_window(app, utility, root / "loop.mp4", "video", "window", out, root) as (pid, window, dest):
            reference = subprocess.Popen([str(listener), str(events)])
            try:
                deadline = time.monotonic() + 6
                while not read_events(events) and reference.poll() is None and time.monotonic() < deadline:
                    time.sleep(0.1)
                first = read_events(events)
                if not first or first[0]["reducedMotion"]:
                    raise RuntimeError("the reference process did not start with Reduce Motion off")
                samples = Samples(window["id"], dest, pid, utility)
                report.update(pid=pid, window=window, before=phases(samples, 4))
                try:
                    report["enabled"] = observe_change(samples, utility, settings, pid, True, events)
                except Exception as error:
                    report["enabledError"] = str(error)
                try:
                    report["restored"] = observe_change(samples, utility, settings, pid, False, events)
                except Exception as error:
                    report["restoredError"] = str(error)
                if report.get("enabledError") or report.get("restoredError"):
                    raise RuntimeError({key: value for key, value in report.items() if key.endswith("Error")})
                report["nativeEvents"] = read_events(events)
                report["finalWindow"] = control(utility, "window", pid)
            finally:
                reference.terminate()
                try:
                    reference.wait(timeout=4)
                except subprocess.TimeoutExpired:
                    reference.kill()
                    reference.wait(timeout=4)


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("published", type=Path)
    parser.add_argument("candidate", type=Path)
    parser.add_argument("utility", type=Path)
    parser.add_argument("listener", type=Path)
    parser.add_argument("settings", type=Path)
    parser.add_argument("output", type=Path)
    args = parser.parse_args()
    args.output.mkdir(parents=True, exist_ok=True)
    report = {"errors": []}
    for label, source, enabled, expected in (
        ("published-enabled", args.published, True, loops),
        ("candidate-enabled", args.candidate, True, lambda data: holds(data, 0)),
        ("candidate-disabled", args.candidate, False, loops),
    ):
        app = ResolvedApp(source)
        try:
            with tempfile.TemporaryDirectory() as tmp:
                root = Path(tmp)
                fixtures(root)
                data = inspect_startup(app, args.utility, enabled, root, args.output / label)
                report[label] = data
                if not expected(data):
                    report["errors"].append(f"{label}: observed {data['transitions']}")
        except Exception as error:
            report["errors"].append(f"{label}: {error}")
        finally:
            app.close()
    app = ResolvedApp(args.candidate)
    running = report["running"] = {}
    try:
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            fixtures(root)
            inspect_running(app, args.utility, args.listener, args.settings, root, args.output / "running", running)
        if not (
            running["window"]["id"] == running["finalWindow"]["id"]
            and len(running["before"]["transitions"]) >= 3 and holds(running["enabled"])
            and len(running["restored"]["transitions"]) >= 3
        ):
            report["errors"].append("the same candidate window did not play, pause and resume")
        if not any(row["event"] == "notification" and row["reducedMotion"] for row in running["nativeEvents"]):
            report["errors"].append("the standard AppKit observer received no enabled display-options notification")
        if not any(row["event"] == "notification" and not row["reducedMotion"] for row in running["nativeEvents"]):
            report["errors"].append("the standard AppKit observer received no restored display-options notification")
    except Exception as error:
        report["errors"].append(f"running: {error}")
    finally:
        app.close()
    (args.output / "motion-results.json").write_text(json.dumps(report, indent=2) + "\n", encoding="utf-8")
    print(json.dumps({"errors": report["errors"], "startup": {
        key: value["transitions"] for key, value in report.items()
        if isinstance(value, dict) and "transitions" in value}}))
    return int(bool(report["errors"]))


if __name__ == "__main__":
    raise SystemExit(main())
