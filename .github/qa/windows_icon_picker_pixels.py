"""Drive visible GPUI palette controls on hosted desktops without a UIA provider."""
from collections import deque
import ctypes
from ctypes import wintypes as wt
import json
import time

from PIL import ImageGrab
from pywinauto import mouse
from pywinauto.keyboard import send_keys

COLORS = {"cobalt": (39, 93, 223), "titanium": (217, 223, 230), "graphite": (35, 39, 48)}


def tile(image, color, box, minimum, maximum):
    left, top, right, bottom = box
    region = image.crop(box)
    mask = bytearray(int(value == color) for value in region.getdata())
    w, h = region.size
    for idx in range(len(mask)):
        if not mask[idx]:
            continue
        mask[idx] = 0
        pending = deque([idx])
        xs, ys = [], []
        while pending:
            i = pending.pop()
            x, y = i % w, i // w
            xs.append(x)
            ys.append(y)
            for j in ([i - 1] if x else []) + ([i + 1] if x + 1 < w else []) + (
                    [i - w] if y else []) + ([i + w] if y + 1 < h else []):
                if mask[j]:
                    mask[j] = 0
                    pending.append(j)
        x0, x1, y0, y1 = min(xs), max(xs), min(ys), max(ys)
        if minimum[0] <= x1 - x0 + 1 <= maximum[0] and minimum[1] <= y1 - y0 + 1 <= maximum[1]:
            return (left + (x0 + x1) // 2, top + (y0 + y1) // 2)
    return None


def choose(native, hwnd, name, output):
    from windows_tray_observe import wait_for
    rect = wt.RECT()
    native.user.GetWindowRect(hwnd, ctypes.byref(rect))
    send_keys("{ESC}")
    native.user.ShowWindow(hwnd, 9)
    native.user.SetForegroundWindow(hwnd)
    mouse.click(coords=((rect.left + rect.right) // 2, rect.top + 10))
    wait_for("foreground GPUI window for visible picker", lambda: native.user.GetForegroundWindow() == hwnd)
    def grab():
        return ImageGrab.grab(all_screens=True).convert("RGB")
    def confirm_point():
        im = grab()
        return tile(im, (136, 192, 208), (im.width // 2, im.height // 2, im.width, im.height),
                    (90, 30), (150, 60))
    def trigger():
        image = grab()
        box = (max(0, rect.left + (rect.right - rect.left) * 2 // 3), max(0, rect.top + 60),
               min(image.width, rect.right), min(image.height, rect.bottom - 35))
        for color in COLORS.values():
            point = tile(image, color, box, (24, 24), (50, 50))
            if point:
                return point
    action = confirm_point()
    if not action:
        spot = trigger()
        if not spot:
            for key in (0x11, 0xBC):
                native.user.keybd_event(key, native.user.MapVirtualKeyW(key, 0), 0, 0)
            for key in (0xBC, 0x11):
                native.user.keybd_event(key, native.user.MapVirtualKeyW(key, 0), 2, 0)
            spot = wait_for("visible Settings app-icon tile", trigger, 12)
        mouse.click(coords=spot)
        action = wait_for("visible Use this icon button", confirm_point, 10)
    # On the 96-DPI hosted desktop the picker is 860 by 620 logical pixels.
    # Its confirmed lower-right action locates the filter row and option grid.
    dx, dy = action[0] - 856, action[1] - 630
    mouse.click(coords=(dx + (247 if name == "cobalt" else 184), dy + 169))
    box = (dx + 104, dy + 220, dx + 720, dy + 325)
    def requested_tile():
        return tile(grab(), COLORS[name], box, (24, 24), (48, 48))
    spot = wait_for("visible " + name + " option", requested_tile, 12)
    mouse.click(coords=spot)
    def selected():
        image = grab()
        point = tile(image, COLORS[name], (dx + 754, dy + 234, dx + 904, dy + 390),
                     (70, 70), (110, 110))
        return image if point else None
    screenshot = wait_for("large selected " + name + " preview", selected, 8)
    screenshot.save(output / ("visible-picker-" + name + ".png"))
    mouse.click(coords=action)
    wait_for("visible picker closed", lambda: not confirm_point(), 10)
    with (output / "visible-picker.jsonl").open("a", encoding="utf-8") as stream:
        stream.write(json.dumps({"name": name, "selected_option": spot, "confirm": action,
                                 "time": time.time()}) + "\n")
