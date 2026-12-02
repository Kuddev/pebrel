"""Compare Shell resolution and taskbar pixels on the same installed product."""
import ctypes
from ctypes import wintypes as wt
import json
import os
from pathlib import Path
import sys
import time

from PIL import ImageGrab
import windows_tray_observe as tray
from windows_taskbar_observe import Guid, notify_icon_change, shell_properties, taskbar_buttons


def shell_item_icon(parsing_name, destination):
    """Read the Shell resolver's icon independently of the taskbar's painted button."""
    from PIL import Image
    from windows_tray_observe import BitmapInfo
    shell, gdi = ctypes.WinDLL("shell32"), ctypes.WinDLL("gdi32", use_last_error=True)
    factory, bitmap, dc = ctypes.c_void_p(), wt.HBITMAP(), None
    create = shell.SHCreateItemFromParsingName
    create.argtypes = [wt.LPCWSTR, ctypes.c_void_p, ctypes.POINTER(Guid), ctypes.POINTER(ctypes.c_void_p)]
    create.restype = ctypes.c_long
    identity = Guid.parse("bcc18b79-ba16-442f-80c4-8a59c30c463b")
    result = {"parsing_name": parsing_name}
    try:
        code = create(parsing_name, None, ctypes.byref(identity), ctypes.byref(factory))
        result["create_hresult"] = code
        if code < 0:
            return result
        table = ctypes.cast(factory, ctypes.POINTER(ctypes.POINTER(ctypes.c_void_p))).contents
        get_image = ctypes.WINFUNCTYPE(ctypes.c_long, ctypes.c_void_p, wt.SIZE, wt.UINT,
                                      ctypes.POINTER(wt.HBITMAP))(table[3])
        code = get_image(factory, wt.SIZE(32, 32), 4, ctypes.byref(bitmap))  # SIIGBF_ICONONLY
        result["image_hresult"] = code
        if code < 0 or not bitmap:
            return result
        class Bitmap(ctypes.Structure):
            _fields_ = [("kind", wt.LONG), ("width", wt.LONG), ("height", wt.LONG),
                        ("stride", wt.LONG), ("planes", wt.WORD), ("bits", wt.WORD),
                        ("pixels", ctypes.c_void_p)]
        description = Bitmap()
        gdi.GetObjectW.argtypes, gdi.GetObjectW.restype = [wt.HANDLE, ctypes.c_int, ctypes.c_void_p], ctypes.c_int
        if gdi.GetObjectW(bitmap, ctypes.sizeof(description), ctypes.byref(description)) != ctypes.sizeof(description):
            raise ctypes.WinError(ctypes.get_last_error())
        width, height = description.width, abs(description.height)
        if not (0 < width <= 128 and 0 < height <= 128):
            raise RuntimeError("Unexpected Shell icon bitmap dimensions")
        gdi.CreateCompatibleDC.argtypes, gdi.CreateCompatibleDC.restype = [wt.HDC], wt.HDC
        gdi.DeleteDC.argtypes, gdi.DeleteDC.restype = [wt.HDC], wt.BOOL
        gdi.GetDIBits.argtypes = [wt.HDC, wt.HBITMAP, wt.UINT, wt.UINT, ctypes.c_void_p,
                                ctypes.POINTER(BitmapInfo), wt.UINT]
        gdi.GetDIBits.restype = ctypes.c_int
        dc = gdi.CreateCompatibleDC(None)
        if not dc:
            raise ctypes.WinError(ctypes.get_last_error())
        info = BitmapInfo(size=40, width=width, height=-height, planes=1, bits=32)
        pixels = (ctypes.c_ubyte * (width * height * 4))()
        if gdi.GetDIBits(dc, bitmap, 0, height, pixels, ctypes.byref(info), 0) != height:
            raise ctypes.WinError(ctypes.get_last_error())
        raw = bytes(pixels)
        Image.frombytes("RGBA", (width, height), raw, "raw", "BGRA").save(destination)
        import hashlib
        result.update(width=width, height=height, raw_sha256=hashlib.sha256(raw).hexdigest(),
                      file=destination.name)
        return result
    finally:
        if dc:
            gdi.DeleteDC(dc)
        if bitmap:
            gdi.DeleteObject.argtypes, gdi.DeleteObject.restype = [wt.HGDIOBJ], wt.BOOL
            gdi.DeleteObject(bitmap)
        if factory:
            table = ctypes.cast(factory, ctypes.POINTER(ctypes.POINTER(ctypes.c_void_p))).contents
            ctypes.WINFUNCTYPE(wt.ULONG, ctypes.c_void_p)(table[2])(factory)


if __name__ == "__main__":
    if os.environ.get("RUNNER_ENVIRONMENT") != "github-hosted":
        raise SystemExit("Requires an isolated hosted desktop")
    select = tray.choose_icon_in_settings
    def probe(native, hwnd, name, output):
        (output / "probe-window.json").write_text(json.dumps(hwnd))
        select(native, hwnd, name, output)
        if name != "titanium" or (output / "resolver.json").exists():
            return
        shortcut = Path(os.environ["APPDATA"]) / "Microsoft/Windows/Start Menu/Programs/Pebrel/Pebrel.lnk"
        result = {}
        def capture(label):
            time.sleep(2)
            result[label] = taskbar_buttons(native, ImageGrab.grab(all_screens=True), output, label)
        capture("wait")
        capture("wait-again")
        for label, item in (("shortcut", str(shortcut)), ("apps-folder", "shell:AppsFolder\\com.pebrel.terminal")):
            result[label] = shell_item_icon(item, output / (label + ".png"))
            capture("after-" + label)
        properties = shell_properties(hwnd)
        result["notify"] = [
            notify_icon_change(properties["effective_icon"]),
            notify_icon_change("", associations=True),
            notify_icon_change(str(shortcut)),
        ]
        capture("after-notify")
        shell = ctypes.WinDLL("shell32")
        ole = ctypes.WinDLL("ole32")
        parse = shell.SHParseDisplayName
        parse.argtypes = [wt.LPCWSTR, ctypes.c_void_p, ctypes.POINTER(ctypes.c_void_p),
                          wt.DWORD, ctypes.POINTER(wt.DWORD)]
        parse.restype = ctypes.c_long
        ole.CoTaskMemFree.argtypes = [ctypes.c_void_p]
        notify = shell.SHChangeNotify
        notify.argtypes = [ctypes.c_long, wt.UINT, ctypes.c_void_p, ctypes.c_void_p]
        notify.restype = None
        for label, path, event in (
            ("apps-item", "shell:AppsFolder\\com.pebrel.terminal", 0x2000),
            ("apps-directory", "shell:AppsFolder", 0x1000),
            ("programs-directory", str(shortcut.parent), 0x1000),
            ("executable-item", str(Path(sys.argv[1]).resolve()), 0x2000),
        ):
            pidl = ctypes.c_void_p()
            result[label] = parse(path, None, ctypes.byref(pidl), 0, None)
            if result[label] >= 0:
                try:
                    notify(event, 0x1000, pidl, None)
                finally:
                    ole.CoTaskMemFree(pidl)
            capture("after-" + label)
        (output / "resolver.json").write_text(json.dumps(result, indent=2), encoding="utf-8")
    from windows_installation_fixture import pin_product
    import windows_installation_fixture
    def pin_and_observe(native, output):
        pin = pin_product(native, output)
        hwnd = int(json.loads((output / "probe-window.json").read_text()))
        steps = []
        from windows_taskbar_observe import live_window_state
        for palette in ("titanium", "cobalt", "titanium", "cobalt"):
            select(native, hwnd, palette, output)
            tray.wait_for("pinned shortcut " + palette, lambda: tray.shortcut_has_palette(hwnd, palette))
            time.sleep(2)
            label = f"pinned-single-{len(steps)}-{palette}"
            steps.append({"palette": palette, "window": live_window_state(native, [hwnd]),
                          "buttons": taskbar_buttons(native, ImageGrab.grab(all_screens=True), output, label)})
        (output / "pinned-single.json").write_text(json.dumps({"pin": pin, "steps": steps}), encoding="utf-8")
        return pin
    windows_installation_fixture.pin_product = pin_and_observe
    tray.choose_icon_in_settings = probe
    output = Path(sys.argv[2]).resolve()
    output.mkdir(parents=True, exist_ok=True)
    tray.finish_hosted_privacy_screen(output)
    raise SystemExit(tray.worker(Path(sys.argv[1]).resolve(), output))
