"""Observe genuine ordinary product peers with the unmodified hosted taskbar."""
import json
import os
from pathlib import Path
import subprocess
import sys
import tempfile
import time

from PIL import Image, ImageGrab

import windows_tray_observe as tray
from windows_icon_picker_pixels import COLORS
from windows_installation_fixture import installed_shortcut, pin_product
from windows_standard_user import run_python
from windows_taskbar_observe import live_window_state, taskbar_buttons


def start_child(executable, project, pid_file, peer):
    if tray.process_elevated(os.getpid()):
        raise RuntimeError("Expected the ordinary application launcher")
    args = [str(executable), "--working-directory", str(project)]
    if peer:
        args.insert(1, "--hold")
    app = subprocess.Popen(args, stdin=subprocess.DEVNULL, stdout=subprocess.DEVNULL,
                           stderr=subprocess.DEVNULL)
    pid_file.write_text(str(app.pid), encoding="utf-8")


def capture_registered_trays(native, trays, palette, output, prefix):
    from pywinauto import mouse
    from pywinauto.keyboard import send_keys
    entries = [native.rectangle(h) for h in trays]
    if not all(item["hresult"] >= 0 for item in entries):
        return {"rectangles": entries, "visible": False}
    hidden = next((item for item in entries if item["hresult"] == 1), None)
    if hidden:
        # With S_FALSE Explorer returns the overflow button's rectangle. Open
        # it as a user would, then require the two distinct S_OK icon rectangles.
        left, top, right, bottom = hidden["rect"]
        mouse.click(coords=((left + right) // 2, (top + bottom) // 2))
        deadline = time.monotonic() + 3
        while time.monotonic() < deadline:
            entries = [native.rectangle(h) for h in trays]
            if all(item["hresult"] == 0 for item in entries):
                break
            time.sleep(.1)
    try:
        deadline = time.monotonic() + 3
        while True:
            entries = [native.rectangle(h) for h in trays]
            located = (all(entry["hresult"] == 0 for entry in entries)
                       and entries[0]["rect"] != entries[1]["rect"])
            screen = ImageGrab.grab(all_screens=True).convert("RGB")
            crops = [screen.crop(tuple(entry["rect"])) for entry in entries] if located else []
            counts = [sum(pixel == COLORS[palette] for pixel in crop.getdata()) for crop in crops]
            visible = bool(counts) and min(counts) >= 4
            if visible or time.monotonic() >= deadline:
                break
            time.sleep(.15)
        if not visible:
            screen.save(output / f"{prefix}-tray-desktop.png")
        for index, (entry, crop, count) in enumerate(zip(entries, crops, counts)):
            filename = f"{prefix}-tray-{index}.png"
            crop.save(output / filename)
            entry["image"] = filename
            entry["matching_pixels"] = count
            point_window = native.user.WindowFromPoint
            point_window.argtypes = [tray.wt.POINT]
            point_window.restype = tray.wt.HWND
            left, top, right, bottom = entry["rect"]
            hwnd = point_window(tray.wt.POINT((left + right) // 2, (top + bottom) // 2))
            name = tray.ctypes.create_unicode_buffer(256)
            pid = tray.wt.DWORD()
            native.user.GetClassNameW(hwnd, name, len(name))
            native.user.GetWindowThreadProcessId(hwnd, tray.ctypes.byref(pid))
            entry["point_window"] = {"hwnd": hwnd, "class": name.value, "pid": pid.value}
        return {"rectangles": entries, "visible": visible}
    finally:
        if hidden:
            send_keys("{ESC}")


def observe(executable, output):
    native = tray.Native()
    output.mkdir(parents=True, exist_ok=True)
    tray.finish_hosted_privacy_screen(output)
    config = Path(os.environ["APPDATA"]) / "Pebrel"
    if config.exists():
        raise RuntimeError("Expected an empty disposable profile")
    config.mkdir()
    settings = config / "pebrel_settings.txt"
    settings.write_text("keep_session=0\ntray=1\nrestore_session=0\nresume_ai=0\nfetch=0\n"
                        "auto_check_updates=0\nai_hooks=0\nwindowing_behavior=use_new\nquick_terminal_hotkey=\n"
                        "language=en-US\napp_icon=cobalt\n", encoding="utf-8")
    os.environ["PEBREL_QA_TRAY_EVENTS"] = str(output / "tray-calls.txt")
    shell_pid = tray.wt.DWORD()
    def active_shell():
        bar = tray.shell_ready(native)
        return bar and native.user.GetWindowThreadProcessId(bar, tray.ctypes.byref(shell_pid))
    if not active_shell():
        subprocess.Popen([str(Path(os.environ["WINDIR"]) / "explorer.exe")])
    tray.wait_for("live Explorer PID before ordinary product launch", active_shell, 45)
    report = {"shell_pid": shell_pid.value, "shell_elevated": tray.process_elevated(shell_pid.value),
              "pids": [], "samples": [], "errors": []}
    try:
        with tempfile.TemporaryDirectory(prefix="pebrel-window-observer-", ignore_cleanup_errors=True) as temp:
            project = Path(temp)
            link, args = installed_shortcut(executable, project, output)
            report["installed"] = {"path": str(link), "args": args}
            mains, trays = [], []
            for i in range(2):
                pid_file = output / f"pid-{i}.txt"
                code = run_python([str(Path(__file__).resolve()), "--start", str(executable),
                                   str(project), str(pid_file), str(i)])
                if code:
                    raise RuntimeError(f"Ordinary launcher failed: {code}")
                pid = int(pid_file.read_text())
                report["pids"].append(pid)
                if tray.process_elevated(pid) or len(set(report["pids"])) != len(report["pids"]):
                    raise RuntimeError("Expected distinct ordinary product processes")
                mains.append(tray.wait_for("GPUI window for ordinary PID " + str(pid), lambda: next(
                    (h for h, cls, visible in native.windows(pid) if cls == "Zed::Window" and visible), None), 45))
                trays.append(tray.wait_for("tray window for ordinary PID " + str(pid), lambda: next(
                    (h for h, cls, _ in native.windows(pid) if cls == "NebulaTrayWindow"), None), 45))
            report["handles"] = {"windows": mains, "trays": trays}
            try:
                report["pin"] = pin_product(native, output)
            except RuntimeError as exc:
                report["errors"].append("Taskbar pin: " + str(exc))
            for index, palette in enumerate(("cobalt", "titanium", "cobalt", "titanium", "cobalt")):
                from windows_icon_picker_pixels import choose
                before = choose(native, mains[1], palette, output,
                                before_apply=lambda: live_window_state(native, mains))
                expected = {"cobalt": 3, "titanium": 0}[palette]
                tray.wait_for("both processes observed " + palette, lambda:
                              all(native.state(h)["palette"] == expected for h in trays), 15)
                tray.wait_for("saved shortcut resource " + palette,
                              lambda: tray.shortcut_has_palette(mains[1], palette), 10)
                time.sleep(1)
                prefix = f"peer-{index}-{palette}"
                screen = ImageGrab.grab(all_screens=True)
                screen.save(output / (prefix + "-desktop.png"))
                buttons = taskbar_buttons(native, screen, output, prefix)
                groups = [b for b in buttons if b["automation_id"].removeprefix("Appid: ") ==
                          "com.pebrel.terminal" and b.get("image")]
                sample = {"palette": palette, "group": groups, "buttons": buttons,
                          "tray_states": [native.state(h) for h in trays],
                          "before_apply": before, "windows": live_window_state(native, mains),
                          "window_icons": [native.window_icon(h, output / f"{prefix}-window-{i}.png")
                                           for i, h in enumerate(mains)]}
                report["samples"].append(sample)
                if len(groups) != 1:
                    report["errors"].append("Missing exact taskbar group at " + prefix)
                else:
                    rgb = Image.open(output / groups[0]["image"]).convert("RGB")
                    sample["matching_pixels"] = sum(pixel == COLORS[palette] for pixel in rgb.getdata())
                    if sample["matching_pixels"] < 40:
                        report["errors"].append("Wrong taskbar palette at " + prefix)
                if len({v["sha256"] for v in sample["window_icons"]}) != 1:
                    report["errors"].append("Window icons differ at " + prefix)
                first = report["samples"][0]
                if sample["windows"] != before or not tray.unchanged_group_order(first["buttons"], buttons):
                    report["errors"].append("Window state or group order changed at " + prefix)
                sample["visible_trays"] = capture_registered_trays(native, trays, palette, output, prefix)
                if not report["shell_elevated"] and (not sample["visible_trays"]["visible"] or any(
                        entry.get("matching_pixels", 0) < 4 for entry in sample["visible_trays"]["rectangles"])):
                    report["errors"].append("Ordinary Shell tray pixels missing at " + prefix)
    except Exception as exc:
        if "handles" in report:
            report["failure_tray_states"] = [native.state(h) for h in trays]
            report["failure_windows"] = live_window_state(native, mains)
            report["failure_saved_icon"] = [line for line in settings.read_text(encoding="utf-8").splitlines()
                                             if line.startswith("app_icon=")]
        report["errors"].append(f"{type(exc).__name__}: {exc}")
        ImageGrab.grab(all_screens=True).save(output / "failure-desktop.png")
    finally:
        for pid in report["pids"]:
            subprocess.run(["taskkill", "/PID", str(pid), "/T", "/F"], capture_output=True)
        (output / "peers.json").write_text(json.dumps(report, indent=2), encoding="utf-8")
    print(json.dumps({"pids": report["pids"], "errors": report["errors"]}), flush=True)
    return int(bool(report["errors"]))


if __name__ == "__main__":
    if os.environ.get("RUNNER_ENVIRONMENT") != "github-hosted":
        raise SystemExit("Requires an isolated hosted runner")
    if sys.argv[1] == "--start":
        start_child(Path(sys.argv[2]), Path(sys.argv[3]), Path(sys.argv[4]), sys.argv[5] == "1")
    else:
        raise SystemExit(observe(Path(sys.argv[1]).resolve(), Path(sys.argv[2]).resolve()))
