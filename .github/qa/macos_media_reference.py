"""Use the same external mouse, keyboard, and capture path against a standard AppKit window."""

import argparse
from contextlib import ExitStack
import json
from pathlib import Path
import subprocess
import tempfile
import time

from macos_media_picker import WindowUI, documents_fixture
from macos_media_pixels import control, fixtures, minimize_button


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("utility", type=Path)
    parser.add_argument("output", type=Path)
    args = parser.parse_args()
    out = args.output.resolve()
    out.mkdir(parents=True, exist_ok=True)
    events = out / "reference-events.json"
    report = {"minimize": [], "errors": []}
    with tempfile.TemporaryDirectory() as directory, ExitStack() as stack:
        root = Path(directory)
        fixtures(root)
        movie = documents_fixture(stack, root / "loop.mp4", "Violet Pebrel.mp4")
        app = subprocess.Popen([str(args.utility), "reference", str(events)])
        ui = WindowUI(args.utility, app.pid, out)
        try:
            deadline = time.monotonic() + 12
            while not events.exists() and time.monotonic() < deadline and app.poll() is None:
                time.sleep(0.1)
            control(args.utility, "show", app.pid)
            time.sleep(0.6)
            window, _ = ui.inspect("reference-title")
            position = minimize_button(out / "picker-reference-title.png", window["bounds"])
            for method in ["click", "ax", "key"]:
                observed = control(args.utility, "visibilityCycle", app.pid, "minimized", window["id"],
                                   *position, method)
                report["minimize"].append(observed)
                if observed["accepted"]:
                    break
            if not any(row["accepted"] for row in report["minimize"]):
                report["errors"].append("standard window did not minimize and restore through the external observer")
        except (OSError, ValueError, AssertionError, RuntimeError, subprocess.SubprocessError) as error:
            report["errors"].append(str(error))
        try:
            ui.pick("reference-choose", "Choose video")
            ui.dialog("video", movie)
            internal = json.loads(events.read_text(encoding="utf-8"))
            if not any(row["event"] == "selected" and Path(row["selected"]).resolve() == movie.resolve()
                       for row in internal):
                report["errors"].append("standard panel did not return the fixture URL")
        except (OSError, ValueError, RuntimeError, subprocess.SubprocessError) as error:
            report["errors"].append(str(error))
        finally:
            app.terminate()
            try:
                app.wait(timeout=4)
            except subprocess.TimeoutExpired:
                app.kill()
                app.wait(timeout=4)
    report["navigation"] = ui.history
    (out / "reference.json").write_text(json.dumps(report, indent=2) + "\n", encoding="utf-8")
    print(json.dumps({"errors": report["errors"]}))
    return int(bool(report["errors"]))


if __name__ == "__main__":
    raise SystemExit(main())
