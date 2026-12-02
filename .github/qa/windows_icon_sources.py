"""Capture independently colored HWND and shortcut sources on the exact taskbar group."""
import ctypes
from ctypes import wintypes as wt
import json
import os
from pathlib import Path
import sys
import time

from PIL import ImageGrab
from pywinauto import Desktop
import windows_tray_observe as tray
from windows_taskbar_observe import shell_properties, taskbar_buttons


def capture(native, hwnd, label, output):
    get_class = native.user.GetClassLongPtrW
    get_class.argtypes, get_class.restype = [wt.HWND, ctypes.c_int], ctypes.c_size_t
    name = ctypes.create_unicode_buffer(256)
    native.user.GetClassNameW(hwnd, name, len(name))
    screen = ImageGrab.grab(all_screens=True)
    info = {"at": time.time(), "hwnd": hwnd, "class": name.value,
            "class_big": get_class(hwnd, -14), "class_small": get_class(hwnd, -34),
            "window_icons": [native.message(hwnd, 0x007f, slot) for slot in (0, 1, 2)],
            "shell": shell_properties(hwnd), "taskbar": taskbar_buttons(native, screen, output, label)}
    (output / (label + ".json")).write_text(json.dumps(info, indent=2), encoding="utf-8")


if __name__ == "__main__":
    if os.environ.get("RUNNER_ENVIRONMENT") != "github-hosted":
        raise SystemExit("Requires an isolated hosted desktop")
    directory = Path(sys.argv[2]).resolve()
    directory.mkdir(parents=True, exist_ok=True)
    tray.finish_hosted_privacy_screen(directory)
    select = tray.choose_icon_in_settings
    def compare(native, hwnd, name, output):
        if not (output / "first.json").exists():
            capture(native, hwnd, "first", output)
        select(native, hwnd, name, output)
        time.sleep(2)
        capture(native, hwnd, "selected-" + name, output)
    tray.choose_icon_in_settings = compare
    raise SystemExit(tray.worker(Path(sys.argv[1]).resolve(), directory))
