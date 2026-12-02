"""Time real picker changes on a fixed binary using separate hosted desktop treatments."""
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
from windows_taskbar_observe import notify_icon_change, shell_properties


def notify_app():
    shell, ole = ctypes.WinDLL("shell32"), ctypes.WinDLL("ole32")
    parse = shell.SHParseDisplayName
    parse.argtypes = [wt.LPCWSTR, ctypes.c_void_p, ctypes.POINTER(ctypes.c_void_p),
                      wt.DWORD, ctypes.POINTER(wt.DWORD)]
    parse.restype = ctypes.c_long
    item = ctypes.c_void_p()
    status = parse("shell:AppsFolder\\com.pebrel.terminal", None, ctypes.byref(item), 0, None)
    if status < 0 or not item:
        raise RuntimeError(f"Application parsing failed: {status:#x}")
    try:
        notify = shell.SHChangeNotify
        notify.argtypes, notify.restype = [ctypes.c_long, wt.UINT, ctypes.c_void_p, ctypes.c_void_p], None
        notify(0x2000, 0x1000, item, None)
    finally:
        ole.CoTaskMemFree.argtypes = [ctypes.c_void_p]
        ole.CoTaskMemFree(item)


def timed_change(native, hwnd, name, output):
    select(native, hwnd, name, output)
    clock = time.monotonic()
    mode = os.environ["PEBREL_QA_LATENCY_MODE"]
    report = {"name": name, "mode": mode, "samples": []}
    fired = False
    path = output / f"timeline-{name}.json"
    for deadline in (0, 1, 2, 4, 6, 8, 10, 15, 20, 30):
        time.sleep(max(0, deadline - (time.monotonic() - clock)))
        if mode in ("bytes-ready", "resolver-ready") and not fired:
            info = shell_properties(hwnd)
            link = info["shortcut"]
            if mode == "bytes-ready":
                ready = tray.shortcut_has_palette(hwnd, name)
            else:
                from windows_icon_probe import shell_item_icon
                from PIL import Image
                dest = output / f"resolved-{name}-{deadline}.png"
                result = shell_item_icon(link, dest)
                rgb = {"cobalt": (39, 93, 223), "titanium": (217, 223, 230),
                       "graphite": (35, 39, 48)}[name]
                ready = dest.exists() and sum(pixel == rgb for pixel in
                    Image.open(dest).convert("RGB").getdata()) > 20
                report.setdefault("resolver", []).append({"at": time.monotonic() - clock,
                                                          "expected_rgb": rgb, "ready": ready,
                                                          "result": result})
            if ready:
                report["ready_seconds"] = time.monotonic() - clock
                report["notifications"] = [notify_icon_change(link)]
                fired = True
        trigger = 0 if mode == "file-early" else 6
        if deadline == trigger:
            report["intervention_time"] = time.monotonic() - clock
            if mode == "apps-item":
                notify_app()
            elif mode == "original-worker":
                (output / f"replay-{name}.request").write_text(str(time.time()), encoding="utf-8")
            elif mode in ("native-separator", "mixed-separator"):
                info = shell_properties(hwnd)
                report["notifications"] = [notify_icon_change(info["effective_icon"]),
                                           notify_icon_change("", associations=True)]
                native_link = str(Path(info["shortcut"]))
                appdata = os.environ["APPDATA"]
                relative = str(Path(native_link).relative_to(appdata))
                link = (appdata + "\\" + relative.replace("\\", "/")
                        if mode == "mixed-separator" else native_link)
                api = ctypes.WinDLL("shell32").SHChangeNotify
                api.argtypes = [ctypes.c_long, wt.UINT, ctypes.c_void_p, ctypes.c_void_p]
                api.restype = None
                name_buffer = ctypes.create_unicode_buffer(link)
                api(0x2000, 0x1005, ctypes.cast(name_buffer, ctypes.c_void_p), None)
                report["notifications"].append({"event": 0x2000, "flags": 0x1005, "path": link})
            elif mode == "assoc-only":
                report["notifications"] = [notify_icon_change("", associations=True)]
            elif mode in ("file-assoc", "file-early", "items-only"):
                info = shell_properties(hwnd)
                notices = [notify_icon_change(info["effective_icon"])]
                if mode != "items-only":
                    notices.append(notify_icon_change("", associations=True))
                notices.append(notify_icon_change(info["shortcut"]))
                report["notifications"] = notices
        shell = Desktop(backend="uia").window(handle=native.user.FindWindowW("Shell_TrayWnd", None))
        buttons = [item for item in shell.descendants()
                   if item.element_info.automation_id.removeprefix("Appid: ") == "com.pebrel.terminal"
                   and item.is_visible()]
        if len(buttons) != 1:
            raise RuntimeError("Expected the exact installed application group")
        rect = buttons[0].rectangle()
        image = ImageGrab.grab(bbox=(rect.left, rect.top, rect.right, rect.bottom)).convert("RGB")
        filename = f"timeline-{name}-{deadline}.png"
        image.save(output / filename)
        report["samples"].append({"seconds": time.monotonic() - clock, "file": filename,
                                  "rect": [rect.left, rect.top, rect.right, rect.bottom],
                                  "blue_pixels": sum(b > r + 55 and b > g + 45 for r, g, b in image.getdata())})
        path.write_text(json.dumps(report, indent=2), encoding="utf-8")


if __name__ == "__main__":
    if os.environ.get("RUNNER_ENVIRONMENT") != "github-hosted":
        raise SystemExit("Requires an isolated hosted desktop")
    output = Path(sys.argv[2]).resolve()
    output.mkdir(parents=True, exist_ok=True)
    tray.finish_hosted_privacy_screen(output)
    select = tray.choose_icon_in_settings
    def observe(native, hwnd, name, directory):
        if name in ("titanium", "graphite", "cobalt") and not (directory / f"timeline-{name}.json").exists():
            timed_change(native, hwnd, name, directory)
        else:
            select(native, hwnd, name, directory)
    tray.choose_icon_in_settings = observe
    raise SystemExit(tray.worker(Path(sys.argv[1]).resolve(), output))
