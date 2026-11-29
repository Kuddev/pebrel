#!/usr/bin/env python3
"""Observe real Linux window geometry using only isolated synthetic session data."""
from __future__ import annotations

import argparse
import hashlib
import json
import os
from pathlib import Path
import signal
import subprocess
import time


def poll(callback, predicate, label, timeout=25):
    deadline = time.monotonic() + timeout
    last = None
    while time.monotonic() < deadline:
        try:
            last = callback()
            if predicate(last):
                return last
        except (OSError, ValueError):
            pass
        time.sleep(0.1)
    raise RuntimeError(f"{label}: {last}")


def stop(process):
    if process.poll() is None:
        os.killpg(process.pid, signal.SIGTERM)
        try:
            process.wait(timeout=5)
        except subprocess.TimeoutExpired:
            os.killpg(process.pid, signal.SIGKILL)
            process.wait(timeout=5)


def run_case(app, root, desktop_env, mode):
    directory = root / mode
    config = directory / "config"
    old = directory / "old-project"
    requested = directory / "requested-project"
    second = directory / "second-project"
    for path in (config, old, requested, second):
        path.mkdir(parents=True)
    (config / "pebrel_settings.txt").write_text(
        "keep_session=0\ntray=0\nrestore_session=1\nresume_ai=0\nfetch=0\n"
        "auto_check_updates=0\nai_hooks=0\nwindowing_behavior=use_new\n", encoding="utf-8"
    )
    session = {"version": 4, "active_tab": 0, "boot_attempts": 0, "clean_exit": True,
               "window": {"width": 900, "height": 650, "maximized": False},
               "tabs": [{"cwd": str(old), "custom_name": "old-synthetic-tab", "color": None,
                         "launch": None, "layout": None, "active_pane": 0}]}
    session_path = config / "session.json"
    session_path.write_text(json.dumps(session), encoding="utf-8")
    env = desktop_env.copy()
    for key in ("PEBREL_RUNTIME_ENDPOINT", "PEBREL_PROCESS_ID", "PEBREL_PANE_ID", "NEBULA_PANE_ID",
                "PEBREL_CLI", "NEBULA_CLI", "PEBREL_BIN_DIR", "NEBULA_BIN_DIR", "TERM_PROGRAM",
                "TERM_PROGRAM_VERSION", "PEBREL_CONFIG_FILE", "NEBULA_CONFIG_FILE",
                "PEBREL_GPUI_CONFIG", "NEBULA_GPUI_CONFIG"):
        env.pop(key, None)
    env["PEBREL_CONFIG_DIR"] = str(config)
    env["NEBULA_CONFIG_DIR"] = str(config)
    command = [str(app)]
    if mode != "ordinary-restore":
        command += ["--working-directory", str(requested)]
    if mode == "explicit-grid":
        lua = directory / "explicit.lua"
        lua.write_text("local pebrel = require 'pebrel'\nlocal config = pebrel.config_builder()\n"
                       "config.window = { dimensions = { columns = 155, lines = 43 } }\n"
                       "return config\n", encoding="utf-8")
        command += ["--config-file", str(lua)]
    with (directory / "application.log").open("wb") as log:
        process = subprocess.Popen(command, env=env, stdout=log, stderr=log, start_new_session=True)
        forwarded = None
        try:
            saved = poll(lambda: json.loads(session_path.read_text()),
                         lambda data: bool(data.get("window_layout")), "first window autosave")
            first_window = saved["window_layout"][0]["window"]
            result = {"mode": mode, "pid": process.pid, "first_window": first_window,
                      "first_tabs": [{"cwd": t["cwd"], "custom_name": t.get("custom_name")}
                                     for t in saved["tabs"]]}
            expected = old if mode == "ordinary-restore" else requested
            assert saved["tabs"][0]["cwd"] == str(expected), result
            assert len(saved["tabs"]) == 1, result
            if mode == "explicit-directory":
                forwarded = subprocess.Popen([str(app), "--working-directory", str(second)], env=env,
                                             stdout=log, stderr=log, start_new_session=True)
                assert forwarded.wait(timeout=15) == 0
                saved = poll(lambda: json.loads(session_path.read_text()),
                             lambda data: len(data.get("window_layout", [])) == 2,
                             "second directory window autosave")
                result["second_windows"] = [entry["window"] for entry in saved["window_layout"]]
                result["second_tabs"] = [{"cwd": t["cwd"], "custom_name": t.get("custom_name")}
                                         for t in saved["tabs"]]
                assert {t["cwd"]for t in saved["tabs"]} == {str(requested),str(second)}, result
            subprocess.run(["import", "-window", "root", str(directory / "desktop.png")],
                           env=desktop_env, capture_output=True, check=True, timeout=15)
            return result
        finally:
            if forwarded is not None:
                stop(forwarded)
            stop(process)


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--app", type=Path, required=True)
    parser.add_argument("--output", type=Path, required=True)
    parser.add_argument("--expect-restored", choices=("yes", "no"), required=True)
    args = parser.parse_args()
    args.app = args.app.resolve()
    args.output = args.output.resolve()
    args.output.mkdir(parents=True, exist_ok=True)
    env = os.environ.copy()
    env["LIBGL_ALWAYS_SOFTWARE"] = "1"
    env.pop("WAYLAND_DISPLAY", None)
    result = {"app_sha256": hashlib.sha256(args.app.read_bytes()).hexdigest(), "desktops": {}}
    for backend in ("x11", "wayland"):
        root = args.output / backend
        root.mkdir()
        desktop = env.copy()
        weston = None
        log = None
        try:
            if backend == "wayland":
                runtime = root / "runtime"
                runtime.mkdir(mode=0o700)
                desktop["XDG_RUNTIME_DIR"] = str(runtime)
                desktop["WAYLAND_DISPLAY"] = "pebrel-geometry"
                log = (root / "weston.log").open("wb")
                weston = subprocess.Popen(["weston", "--backend=x11-backend.so", "--socket=pebrel-geometry",
                                           "--width=1600", "--height=1000", "--idle-time=0", "--use-pixman"],
                                          env=desktop, stdout=log, stderr=log, start_new_session=True)
                poll(lambda: (runtime / "pebrel-geometry").exists(), bool, "Wayland socket")
            cases = []
            result["desktops"][backend] = cases
            for mode in ("ordinary-restore", "explicit-directory", "explicit-grid"):
                cases.append(run_case(args.app, root, desktop, mode))
            for case in cases:
                actual = [case["first_window"]["width"], case["first_window"]["height"]]
                restore = case["mode"] == "ordinary-restore" or (case["mode"] == "explicit-directory"
                                                                             and args.expect_restored == "yes")
                assert (actual == [900,650]) == restore, case
                if "second_windows" in case:
                    second = case["second_windows"][-1]
                    assert [second["width"], second["height"]] != [900,650], case
        finally:
            if weston is not None:
                stop(weston)
            if log is not None:
                log.close()
            (args.output / "geometry.json").write_text(json.dumps(result, indent=2), encoding="utf-8")
    print(json.dumps(result, indent=2))


if __name__ == "__main__":
    main()
