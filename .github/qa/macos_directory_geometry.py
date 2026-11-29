"""Observe isolated synthetic sessions and native window bounds without Runtime credentials."""
import argparse
import json
import os
from pathlib import Path
import signal
import subprocess
import tempfile
import time


def poll(callback, predicate, label, timeout=35):
    deadline = time.monotonic() + timeout
    last = None
    while time.monotonic() < deadline:
        try:
            last = callback()
            if predicate(last):
                return last
        except (OSError, ValueError):
            pass
        time.sleep(0.15)
    raise RuntimeError(f"{label}: {last}")


def native(utility, app, *extra):
    result = subprocess.run([str(utility), str(app), *extra], capture_output=True, text=True, check=True, timeout=8)
    return json.loads(result.stdout)


def size(window):
    return [round(window["width"]), round(window["height"])]


def bounds(window):
    return [round(window["bounds"]["Width"]), round(window["bounds"]["Height"])]


def saved_size(actual):
    # AppKit's integral frame conversion can add one point to the saved content height.
    return actual[0] == 900 and abs(actual[1] - 650) <= 1


def run_case(app, utility, root, mode):
    directory = root / mode
    config = directory / "config"
    old = directory / "old-project"
    requested = directory / "requested-project"
    second = directory / "second-project"
    for path in (config, old, requested, second):
        path.mkdir(parents=True)
    (config / "pebrel_settings.txt").write_text(
        "keep_session=0\ntray=0\nrestore_session=1\nresume_ai=0\nfetch=0\n"
        "auto_check_updates=0\nai_hooks=0\nwindowing_behavior=use_new\n", encoding="utf-8")
    session = {"version": 4, "active_tab": 0, "boot_attempts": 0, "clean_exit": True,
               "window": {"width": 900, "height": 650, "maximized": False},
               "tabs": [{"cwd": str(old), "custom_name": "old-synthetic-tab", "color": None,
                         "launch": None, "layout": None, "active_pane": 0}]}
    session_path = config / "session.json"
    session_path.write_text(json.dumps(session), encoding="utf-8")
    original = session_path.read_bytes()
    args = [] if mode == "ordinary-restore" else ["--working-directory", str(requested)]
    if mode == "explicit-grid":
        lua = directory / "explicit.lua"
        lua.write_text("local pebrel = require 'pebrel'\nlocal config = pebrel.config_builder()\n"
                       "config.window = { dimensions = { columns = 100, lines = 35 } }\nreturn config\n", encoding="utf-8")
        args += ["--config-file", str(lua)]
    if mode == "private":
        args += ["--new-instance"]
    base = ["/usr/bin/open", "-n", "-W", "-a", str(app),
            "--env", f"PEBREL_CONFIG_DIR={config}", "--env", f"NEBULA_CONFIG_DIR={config}",
            "--env", "LANG=en_US.UTF-8"]
    result = {"mode": mode}
    with (directory / "application.log").open("wb") as log:
        process = subprocess.Popen([*base, "--args", *args], stdout=log, stderr=log)
        try:
            state = poll(lambda: native(utility, app), lambda data: len(data["windows"]) == 1, "native first window")
            result["nativeFirst"] = state
            if mode == "private":
                time.sleep(2)
                assert session_path.read_bytes() == original
                result["sessionUnchanged"] = True
            else:
                saved = poll(lambda: json.loads(session_path.read_text()),
                             lambda data: bool(data.get("window_layout")), "first autosave")
                result["firstWindow"] = saved["window_layout"][0]["window"]
                result["firstTabs"] = [{"cwd": tab["cwd"], "custom_name": tab.get("custom_name")} for tab in saved["tabs"]]
                expected = old if mode == "ordinary-restore" else requested
                assert len(saved["tabs"]) == 1 and saved["tabs"][0]["cwd"] == str(expected), result
                def synchronized():
                    snapshot = json.loads(session_path.read_text())
                    native_state = native(utility, app)
                    wanted = size(snapshot["window_layout"][0]["window"])
                    actual = bounds(native_state["windows"][0]) if len(native_state["windows"]) == 1 else []
                    return snapshot, native_state, wanted, actual
                synced = poll(synchronized, lambda data: len(data[3]) == 2 and
                              all(abs(a - b) <= 1 for a, b in zip(data[2], data[3])), "settled native/autosave geometry")
                time.sleep(0.75)
                synced = poll(synchronized, lambda data: len(data[3]) == 2 and
                              all(abs(a - b) <= 1 for a, b in zip(data[2], data[3])), "final native/autosave geometry")
                result["firstWindow"] = synced[0]["window_layout"][0]["window"]
                result["nativeFirst"] = synced[1]
                if mode == "explicit-directory":
                    subprocess.run([str(app / "Contents/MacOS/pebrel"), "--working-directory", str(second)],
                                   env={**os.environ, "PEBREL_CONFIG_DIR": str(config), "NEBULA_CONFIG_DIR": str(config)},
                                   stdout=log, stderr=log, check=True, timeout=20)
                    saved = poll(lambda: json.loads(session_path.read_text()),
                                 lambda data: len(data.get("window_layout", [])) == 2, "second autosave")
                    result["secondWindows"] = [entry["window"] for entry in saved["window_layout"]]
                    result["secondTabs"] = [{"cwd": tab["cwd"]} for tab in saved["tabs"]]
                    result["nativeSecond"] = poll(lambda: native(utility, app),
                                                   lambda data: len(data["windows"]) == 2, "native second window")
                    assert {tab["cwd"] for tab in saved["tabs"]} == {str(requested), str(second)}, result
                    assert not saved_size(size(result["secondWindows"][-1])), result
            subprocess.run(["screencapture", "-x", str(directory / "desktop.png")], check=True, timeout=10)
        finally:
            native(utility, app, "terminate")
            try:
                poll(lambda: native(utility, app), lambda data: not data["pids"], "native application exit", timeout=8)
            except RuntimeError:
                for pid in native(utility, app)["pids"]:
                    os.kill(pid, signal.SIGKILL)
            try:
                process.wait(timeout=5)
            except subprocess.TimeoutExpired:
                process.kill()
                process.wait(timeout=3)
        if mode == "private":
            assert session_path.read_bytes() == original
    return result


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("published", type=Path)
    parser.add_argument("candidate", type=Path)
    parser.add_argument("utility", type=Path)
    parser.add_argument("output", type=Path)
    args = parser.parse_args()
    args.output.mkdir(parents=True, exist_ok=True)
    report = {"versions": {}, "errors": []}
    try:
        for name, app in (("published", args.published), ("candidate", args.candidate)):
            report["versions"][name] = {}
            help_result = subprocess.run([str(app / "Contents/MacOS/pebrel"), "--help"],
                                         capture_output=True, text=True, check=True, timeout=10)
            private_supported = "--new-instance" in help_result.stdout
            if name == "candidate" and not private_supported:
                raise RuntimeError("candidate does not expose the required private instance option")
            for mode in ("ordinary-restore", "explicit-directory", "explicit-grid", "private"):
                if mode == "private" and not private_supported:
                    report["versions"][name][mode] = {"supported": False, "evidence": "--help does not expose --new-instance"}
                    continue
                try:
                    result = run_case(app, args.utility, args.output / name, mode)
                    report["versions"][name][mode] = result
                    actual = bounds(result["nativeFirst"]["windows"][0])
                    expect_saved = mode == "ordinary-restore" or (name == "candidate" and mode == "explicit-directory")
                    assert saved_size(actual) == expect_saved, result
                except Exception as error:
                    report["errors"].append(f"{name}/{mode}: {error}")
                    log = args.output / name / mode / "application.log"
                    if log.exists():
                        report["versions"][name].setdefault(mode, {})["launchDiagnostic"] = log.read_text(errors="replace")[-2000:]
        for mode in ("explicit-grid", "private"):
            old = report["versions"]["published"].get(mode)
            new = report["versions"]["candidate"].get(mode)
            if old and new and "nativeFirst" in old and "nativeFirst" in new:
                assert bounds(old["nativeFirst"]["windows"][0]) == bounds(new["nativeFirst"]["windows"][0]), mode
    except Exception as error:
        report["errors"].append(str(error))
    (args.output / "geometry.json").write_text(json.dumps(report, indent=2) + "\n", encoding="utf-8")
    print(json.dumps({"errors": report["errors"]}))
    return int(bool(report["errors"]))


if __name__ == "__main__":
    raise SystemExit(main())
