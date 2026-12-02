"""Observe production tray updates in the disposable runner shell context.

The QA build exposes registration/palette state and accepts synthetic attention.
Palette changes use the real settings picker through native accessibility controls.
No AI client, private runtime discovery record, or existing profile is used.
"""
from __future__ import annotations

import ctypes
from ctypes import wintypes as wt
import hashlib
import json
import os
from pathlib import Path
import shutil
import subprocess
import sys
import tempfile
import time
import uuid

sys.path.insert(0, str(Path(__file__).resolve().parents[2] / "scripts" / "conformance"))
from windows_standard_user import WindowsTokens


def shortcut_has_palette(hwnd, palette):
    from windows_taskbar_observe import shell_properties
    properties = shell_properties(hwnd)
    path = Path((properties.get("effective_icon") or "").removesuffix(",0"))
    if path.name != "current.ico" or not path.is_file():
        return False
    current = path.read_bytes()
    return any(candidate.read_bytes() == current for candidate in path.parent.glob(palette + "-*.ico"))


def unchanged_group_order(before, after):
    def identities(buttons):
        values = [item["automation_id"] for item in sorted(buttons, key=lambda item: item["rect"][:2])]
        return [value for value in values if value and values.count(value) == 1]
    left, right = identities(before), identities(after)
    common = set(left) & set(right)
    return [item for item in left if item in common] == [item for item in right if item in common]


class NotifyIconId(ctypes.Structure):
    _fields_ = [("size", wt.DWORD), ("window", wt.HWND), ("icon", wt.UINT),
                ("guid", ctypes.c_uint32 * 4)]


class BitmapInfo(ctypes.Structure):
    _fields_ = [("size", wt.DWORD), ("width", wt.LONG), ("height", wt.LONG),
                ("planes", wt.WORD), ("bits", wt.WORD), ("compression", wt.DWORD),
                ("image_size", wt.DWORD), ("xppm", wt.LONG), ("yppm", wt.LONG),
                ("used", wt.DWORD), ("important", wt.DWORD), ("colors", wt.DWORD * 3)]


def wait_for(label, test, timeout=30):
    deadline = time.monotonic() + timeout
    while time.monotonic() < deadline:
        result = test()
        if result:
            return result
        time.sleep(0.1)
    raise RuntimeError("Timed out: " + label)


class Native:
    def __init__(self):
        self.user = ctypes.WinDLL("user32", use_last_error=True)
        self.shell = ctypes.WinDLL("shell32", use_last_error=True)
        self.gdi = ctypes.WinDLL("gdi32", use_last_error=True)
        self.callback = ctypes.WINFUNCTYPE(wt.BOOL, wt.HWND, wt.LPARAM)
        specs = [
            (self.user, "EnumWindows", wt.BOOL, [self.callback, wt.LPARAM]),
            (self.user, "GetWindowThreadProcessId", wt.DWORD, [wt.HWND, ctypes.POINTER(wt.DWORD)]),
            (self.user, "GetClassNameW", ctypes.c_int, [wt.HWND, wt.LPWSTR, ctypes.c_int]),
            (self.user, "IsWindowVisible", wt.BOOL, [wt.HWND]),
            (self.user, "FindWindowW", wt.HWND, [wt.LPCWSTR, wt.LPCWSTR]),
            (self.user, "SendMessageTimeoutW", ctypes.c_ssize_t,
             [wt.HWND, wt.UINT, wt.WPARAM, wt.LPARAM, wt.UINT, wt.UINT, ctypes.POINTER(ctypes.c_size_t)]),
            (self.user, "SetForegroundWindow", wt.BOOL, [wt.HWND]),
            (self.user, "GetForegroundWindow", wt.HWND, []),
            (self.user, "MapVirtualKeyW", wt.UINT, [wt.UINT, wt.UINT]),
            (self.user, "keybd_event", None, [wt.BYTE, wt.BYTE, wt.DWORD, ctypes.c_size_t]),
            (self.user, "ShowWindow", wt.BOOL, [wt.HWND, ctypes.c_int]),
            (self.user, "GetDpiForWindow", wt.UINT, [wt.HWND]),
            (self.user, "GetSystemMetrics", ctypes.c_int, [ctypes.c_int]),
            (self.user, "DrawIconEx", wt.BOOL,
             [wt.HDC, ctypes.c_int, ctypes.c_int, wt.HANDLE, ctypes.c_int, ctypes.c_int,
              wt.UINT, wt.HBRUSH, wt.UINT]),
            (self.gdi, "CreateCompatibleDC", wt.HDC, [wt.HDC]),
            (self.gdi, "DeleteDC", wt.BOOL, [wt.HDC]),
            (self.gdi, "CreateDIBSection", wt.HBITMAP,
             [wt.HDC, ctypes.POINTER(BitmapInfo), wt.UINT, ctypes.POINTER(wt.LPVOID), wt.HANDLE, wt.DWORD]),
            (self.gdi, "SelectObject", wt.HANDLE, [wt.HDC, wt.HANDLE]),
            (self.gdi, "DeleteObject", wt.BOOL, [wt.HANDLE]),
            (self.shell, "Shell_NotifyIconGetRect", ctypes.c_long,
             [ctypes.POINTER(NotifyIconId), ctypes.POINTER(wt.RECT)]),
        ]
        for lib, name, result, args in specs:
            fn = getattr(lib, name)
            fn.restype, fn.argtypes = result, args

    def windows(self, pid):
        found = []
        @self.callback
        def visit(hwnd, _):
            owner = wt.DWORD()
            self.user.GetWindowThreadProcessId(hwnd, ctypes.byref(owner))
            if owner.value == pid:
                name = ctypes.create_unicode_buffer(128)
                self.user.GetClassNameW(hwnd, name, len(name))
                found.append((hwnd, name.value, bool(self.user.IsWindowVisible(hwnd))))
            return True
        self.user.EnumWindows(visit, 0)
        return found

    def message(self, hwnd, msg, wparam=0):
        result = ctypes.c_size_t()
        ok = self.user.SendMessageTimeoutW(hwnd, msg, wparam, 0, 2, 3000, ctypes.byref(result))
        if not ok:
            raise ctypes.WinError(ctypes.get_last_error())
        return result.value

    def state(self, hwnd):
        value = self.message(hwnd, 0x804e)
        if not value & 0x100:
            raise RuntimeError("Observation hook did not respond")
        return {"registered": bool(value & 1), "palette": (value & 0xff) >> 1,
                "enabled": bool(value & 0x200), "app_added": bool(value & 0x400)}

    def rectangle(self, hwnd):
        identity = NotifyIconId(size=ctypes.sizeof(NotifyIconId), window=hwnd, icon=1)
        rect = wt.RECT()
        hr = self.shell.Shell_NotifyIconGetRect(ctypes.byref(identity), ctypes.byref(rect))
        return {"hresult": hr, "rect": [rect.left, rect.top, rect.right, rect.bottom]}

    def window_icon(self, hwnd, path):
        from PIL import Image
        icon = self.message(hwnd, 0x007f, 0)  # WM_GETICON, ICON_SMALL
        if not icon:
            raise RuntimeError("Product window has no small icon")
        size = max(16, self.user.GetSystemMetrics(49))  # SM_CXSMICON
        dc = self.gdi.CreateCompatibleDC(None)
        info = BitmapInfo(size=40, width=size, height=-size, planes=1, bits=32)
        pixels = wt.LPVOID()
        bitmap = self.gdi.CreateDIBSection(dc, ctypes.byref(info), 0, ctypes.byref(pixels), None, 0)
        if not bitmap or not pixels:
            raise ctypes.WinError(ctypes.get_last_error())
        old = self.gdi.SelectObject(dc, bitmap)
        try:
            ctypes.memset(pixels, 0, size * size * 4)
            if not self.user.DrawIconEx(dc, 0, 0, icon, size, size, 0, None, 3):
                raise ctypes.WinError(ctypes.get_last_error())
            raw = ctypes.string_at(pixels, size * size * 4)
            Image.frombytes("RGBA", (size, size), raw, "raw", "BGRA").save(path)
            return {"size": size, "sha256": hashlib.sha256(raw).hexdigest()}
        finally:
            self.gdi.SelectObject(dc, old)
            self.gdi.DeleteObject(bitmap)
            self.gdi.DeleteDC(dc)


class NotifyIconData(ctypes.Structure):
    _fields_ = [("cbSize", wt.DWORD), ("hWnd", wt.HWND), ("uID", wt.UINT),
                ("uFlags", wt.UINT), ("uCallbackMessage", wt.UINT), ("hIcon", wt.HICON),
                ("szTip", wt.WCHAR * 128), ("dwState", wt.DWORD), ("dwStateMask", wt.DWORD),
                ("szInfo", wt.WCHAR * 256), ("uVersion", wt.UINT), ("szInfoTitle", wt.WCHAR * 64),
                ("dwInfoFlags", wt.DWORD), ("guidItem", ctypes.c_uint32 * 4),
                ("hBalloonIcon", wt.HICON)]


def reference_registration(native):
    """Compare a documented minimal shell icon with the product's registration."""
    create = native.user.CreateWindowExW
    create.restype, create.argtypes = wt.HWND, [wt.DWORD, wt.LPCWSTR, wt.LPCWSTR, wt.DWORD,
        ctypes.c_int, ctypes.c_int, ctypes.c_int, ctypes.c_int, wt.HWND, wt.HMENU, wt.HINSTANCE, wt.LPVOID]
    load = native.user.LoadIconW
    load.restype, load.argtypes = wt.HICON, [wt.HINSTANCE, ctypes.c_void_p]
    destroy = native.user.DestroyWindow
    destroy.restype, destroy.argtypes = wt.BOOL, [wt.HWND]
    notify = native.shell.Shell_NotifyIconW
    notify.restype, notify.argtypes = wt.BOOL, [wt.DWORD, ctypes.POINTER(NotifyIconData)]
    hwnd = create(0, "STATIC", "Tray reference", 0, 0, 0, 0, 0, None, None, None, None)
    if not hwnd:
        raise ctypes.WinError(ctypes.get_last_error())
    data = NotifyIconData(cbSize=ctypes.sizeof(NotifyIconData), hWnd=hwnd, uID=1,
                          uFlags=7, uCallbackMessage=0x8001, hIcon=load(None, 32512))
    data.szTip = "Native registration reference"
    try:
        ctypes.set_last_error(0)
        added = bool(notify(0, ctypes.byref(data)))
        return {"added": added, "last_error": ctypes.get_last_error(),
                "data_size": data.cbSize, "icon_valid": bool(data.hIcon),
                "rectangle": native.rectangle(hwnd)}
    finally:
        notify(2, ctypes.byref(data))
        destroy(hwnd)


def process_elevated(pid):
    api = WindowsTokens()
    open_process = api.kernel.OpenProcess
    open_process.restype, open_process.argtypes = wt.HANDLE, [wt.DWORD, wt.BOOL, wt.DWORD]
    process = open_process(0x1000, False, pid)
    if not process:
        raise ctypes.WinError(ctypes.get_last_error())
    token = wt.HANDLE()
    try:
        api.require(api.security.OpenProcessToken(process, 0x0008, ctypes.byref(token)))
        return api.elevated(token)
    finally:
        if token:
            api.kernel.CloseHandle(token)
        api.kernel.CloseHandle(process)


def shell_ready(native):
    return native.user.FindWindowW("Shell_TrayWnd", None)


def show_notification_area(native):
    from pywinauto import Desktop
    bar = wait_for("ordinary Explorer", lambda: shell_ready(native), 45)
    buttons = Desktop(backend="uia").window(handle=bar).descendants(control_type="Button")
    for button in buttons:
        name = button.window_text()
        if name.casefold() in ("notification chevron", "show hidden icons", "hidden icons menu",
                               "显示隐藏的图标", "隐藏图标菜单"):
            button.click_input()
            time.sleep(0.4)
            break
    return bar


def finish_hosted_privacy_screen(output):
    """Finish only the fresh GitHub runner's visible Windows setup page."""
    from pywinauto import Desktop
    from PIL import ImageGrab
    facts = []
    for attempt in range(8):
        matched = None
        for window in Desktop(backend="uia").windows():
            try:
                texts = [item.window_text() for item in window.descendants(control_type="Text")]
                if any("Choose privacy settings for your device" in text for text in texts):
                    matched = window
                    break
            except Exception:
                continue
        if matched is None:
            facts.append({"attempt": attempt, "privacy_page": False})
            break
        buttons = [item for item in matched.descendants()
                   if item.window_text() in ("Next", "Accept") and item.is_visible() and item.is_enabled()]
        names = [item.window_text() for item in buttons]
        facts.append({"attempt": attempt, "privacy_page": True, "buttons": names})
        ImageGrab.grab(all_screens=True).save(output / f"runner-privacy-{attempt}.png")
        if buttons:
            buttons[0].click_input()
        else:
            # The observed ARM64 setup button has no usable UIA action.
            # Select its large blue rectangle in the lower-right area of this
            # verified disposable setup page; reject any ambiguous geometry.
            from pywinauto import mouse
            image = ImageGrab.grab(all_screens=True).convert("RGB")
            pixels = [(x, y) for y in range(int(image.height * .55), image.height)
                      for x in range(int(image.width * .75), image.width)
                      if (lambda c: c[0] < 45 and 50 < c[1] < 180 and c[2] > 140)(image.getpixel((x, y)))]
            if len(pixels) < 100:
                break
            left, top = min(x for x,y in pixels), min(y for x,y in pixels)
            right, bottom = max(x for x,y in pixels), max(y for x,y in pixels)
            if not (60 <= right-left <= 240 and 25 <= bottom-top <= 95):
                facts[-1]["ambiguous_button"] = [left, top, right, bottom]
                break
            mouse.click(coords=((left+right)//2, (top+bottom)//2))
            facts[-1]["action"] = "visible blue setup action"
            facts[-1]["bounds"] = [left, top, right, bottom]
        time.sleep(1)
    (output / "runner-shell-setup.json").write_text(json.dumps(facts, indent=2) + "\n", encoding="utf-8")


def choose_icon_in_settings(native, hwnd, name, output):
    from pywinauto import Desktop
    from pywinauto.keyboard import send_keys
    from PIL import ImageGrab
    # The ARM runner retained the Start menu over the product. Verify the input
    # recipient before sending the settings shortcut or interpreting missing controls.
    send_keys("{ESC}")
    native.user.ShowWindow(hwnd, 9)
    window = Desktop(backend="uia").window(handle=hwnd)
    window.set_focus()
    if native.user.GetForegroundWindow() != hwnd:
        # UIA focus can leave the Start menu foreground on the ARM desktop.
        # Click the visible product title bar, then verify actual native focus.
        from pywinauto import mouse
        bounds = window.rectangle()
        mouse.click(coords=((bounds.left + bounds.right) // 2, bounds.top + 10))
    wait_for("product foreground before settings",
             lambda: native.user.GetForegroundWindow() == hwnd, 10)
    def named(prefix, control=None):
        for item in window.descendants(control_type=control) if control else window.descendants():
            try:
                if item.window_text().startswith(prefix) and item.is_visible():
                    return item
            except Exception:
                continue
        return None
    if not named("Change icon:"):
        settings_button = named("Settings", "Button")
        if settings_button is not None:
            settings_button.click_input()
        else:
            # Send the physical Ctrl+OEM_COMMA chord used by the product binding.
            # The previous key simulation did not open settings on the ARM desktop.
            keys = (0x11, 0xBC)
            try:
                for key in keys:
                    native.user.keybd_event(key, native.user.MapVirtualKeyW(key, 0), 0, 0)
                time.sleep(0.05)
            finally:
                for key in reversed(keys):
                    native.user.keybd_event(key, native.user.MapVirtualKeyW(key, 0), 2, 0)
    trigger = wait_for("Change icon accessibility button", lambda: named("Change icon:", "Button"), 15)
    rectangle = trigger.rectangle()
    attempts = {"requested": name, "name": trigger.window_text(),
                "rect": [rectangle.left, rectangle.top, rectangle.right, rectangle.bottom]}
    from pywinauto import mouse
    point = ((rectangle.left + rectangle.right) // 2, (rectangle.top + rectangle.bottom) // 2)
    attempts["mouse_point"] = point
    mouse.click(coords=point)
    def picker_ready():
        return bool(named("Use this icon", "Button") and named("Neutral", "RadioButton"))
    deadline = time.monotonic() + 2
    while not picker_ready() and time.monotonic() < deadline:
        time.sleep(0.1)
    attempts["opened_by_mouse"] = picker_ready()
    if not attempts["opened_by_mouse"]:
        # The control exposes a real Enter binding; record this alternate user
        # path explicitly instead of treating a missing dialog as an open picker.
        trigger = wait_for("current icon trigger", lambda: named("Change icon:", "Button"), 5)
        trigger.set_focus()
        send_keys("{ENTER}")
        attempts["keyboard_enter_used"] = True
    with (output / "picker-open-attempts.jsonl").open("a", encoding="utf-8") as stream:
        stream.write(json.dumps(attempts) + "\n")
    wait_for("icon dialog action and filter controls", picker_ready, 10)
    group = "Blue" if name == "cobalt" else "Neutral"
    wait_for(group + " icon filter", lambda: named(group, "RadioButton"), 15).click_input()
    label = {"titanium": "Titanium", "graphite": "Graphite", "cobalt": "Cobalt"}[name]
    wait_for(label + " icon option", lambda: named(label, "RadioButton"), 15).click_input()
    time.sleep(0.25)
    ImageGrab.grab(all_screens=True).save(output / ("settings-" + name + "-selected.png"))
    wait_for("Use this icon", lambda: named("Use this icon", "Button"), 15).click_input()
    time.sleep(0.5)


def worker(executable, output):
    from PIL import ImageGrab
    from pywinauto.keyboard import send_keys
    native = Native()
    api = WindowsTokens()
    token = api.current_token()
    try:
        observer_elevated = api.elevated(token)
    finally:
        api.kernel.CloseHandle(token)
    output.mkdir(parents=True, exist_ok=True)
    root = Path(tempfile.mkdtemp(prefix="pebrel-tray-icons-"))
    config, project = root / "config", root / "project"
    default_profile = os.environ.get("PEBREL_QA_ICON_DIAGNOSTIC") == "product-default"
    owned_shortcut = Path(os.environ["APPDATA"]) / "Microsoft/Windows/Start Menu/Programs/Pebrel/Pebrel.lnk"
    if default_profile:
        config = Path(os.environ["APPDATA"]) / "Pebrel"
        if config.exists() or owned_shortcut.exists():
            raise RuntimeError("Runner default profile/shortcut is not empty; preserve it")
    config.mkdir(); project.mkdir()
    settings = config / "pebrel_settings.txt"
    def choose(name):
        settings.write_text("keep_session=0\ntray=1\nrestore_session=0\nresume_ai=0\n"
                            "fetch=0\nauto_check_updates=0\nai_hooks=0\n"
                            "windowing_behavior=use_new\nlanguage=en-US\napp_icon=" + name + "\n",
                            encoding="utf-8")
    initial = os.environ.get("PEBREL_QA_INITIAL_PALETTE", "cobalt")
    choose(initial)
    file_palette_probe = os.environ.get("PEBREL_QA_PALETTE_INPUT") == "synthetic-shared-settings"
    env = os.environ.copy()
    for key in ("PEBREL_RUNTIME_ENDPOINT", "PEBREL_PROCESS_ID", "PEBREL_PANE_ID", "NEBULA_PANE_ID",
                "PEBREL_CONFIG_FILE", "NEBULA_CONFIG_FILE", "PEBREL_GPUI_CONFIG", "NEBULA_GPUI_CONFIG"):
        env.pop(key, None)
    if default_profile:
        env.pop("PEBREL_CONFIG_DIR", None)
        env.pop("NEBULA_CONFIG_DIR", None)
    else:
        env["PEBREL_CONFIG_DIR"] = str(config)
        env["NEBULA_CONFIG_DIR"] = str(config)
    env["PEBREL_QA_TRAY_EVENTS"] = str(output / "tray-calls.txt")
    report = {"windows_build": sys.getwindowsversion().build, "samples": [], "errors": [],
              "attention_input": "synthetic fixture; production renderer and Explorer",
              "palette_input": ("synthetic shared settings file through production preference observer"
                                if file_palette_probe else
                                "real settings Change icon, native accessibility radio, Use this icon")}
    app = None
    peer = None
    try:
        if not shell_ready(native):
            subprocess.Popen([str(Path(os.environ["WINDIR"]) / "explorer.exe")],
                             stdin=subprocess.DEVNULL, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
        shell_hwnd = wait_for("Explorer taskbar", lambda: shell_ready(native), 45)
        shell_pid = wt.DWORD()
        native.user.GetWindowThreadProcessId(shell_hwnd, ctypes.byref(shell_pid))
        report["explorer"] = {"pid": shell_pid.value, "elevated": process_elevated(shell_pid.value)}
        report["observer_elevated"] = observer_elevated
        elevated_case = os.environ.get("PEBREL_QA_SHELL_CONTEXT") == "existing-elevated"
        hosted_shell = elevated_case or os.environ.get("PEBREL_QA_SHELL_CONTEXT") == "mixed-hosted"
        if report["explorer"]["elevated"] != hosted_shell or observer_elevated != elevated_case:
            raise RuntimeError("Shell/observer privilege does not match the requested acceptance case")
        report["native_reference"] = reference_registration(native)
        if default_profile:
            from windows_installation_fixture import installed_shortcut
            installed_path, arguments = installed_shortcut(executable, project, output)
            assert installed_path == owned_shortcut
            report["installer_shortcut"] = {"path": str(installed_path), "arguments": arguments}
        if os.environ.get("PEBREL_QA_LAUNCH") == "installed-shortcut":
            from windows_installation_fixture import launch_installed_shortcut
            os.environ["PEBREL_QA_TRAY_EVENTS"] = env["PEBREL_QA_TRAY_EVENTS"]
            app = launch_installed_shortcut(owned_shortcut)
            report["launch_source"] = {"api": "ShellExecuteExW", "file": str(owned_shortcut)}
        else:
            app = subprocess.Popen([str(executable), "--working-directory", str(project)], env=env,
                                   stdin=subprocess.DEVNULL, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
        report["product_pid"] = app.pid
        report["product_elevated"] = process_elevated(app.pid)
        if report["product_elevated"] != observer_elevated:
            raise RuntimeError("Product privilege differs from its launcher")
        tray = wait_for("product-owned tray window", lambda: next(
            (h for h, cls, _ in native.windows(app.pid) if cls == "NebulaTrayWindow"), None), 45)
        main = wait_for("visible product window", lambda: next(
            (h for h, cls, visible in native.windows(app.pid) if visible and cls != "NebulaTrayWindow"), None), 45)
        report["window"], report["tray_window"] = main, tray
        report["dpi"] = native.user.GetDpiForWindow(main)
        # A newly started Explorer can publish its window before accepting icons.
        # Establish registration once; subsequent palette operations receive no retry.
        bootstrap = []
        def initially_registered():
            state = native.state(tray)
            state["rectangle"] = native.rectangle(tray)
            state["shell_window"] = shell_ready(native)
            bootstrap.append(state)
            if not state["shell_window"]:
                raise RuntimeError("Hosted Explorer exited before tray registration")
            if state["registered"]:
                return True
            native.message(tray, 0x8003)  # Reapply the existing enabled setting.
            time.sleep(0.5)
            return False
        report["bootstrap_registration"] = bootstrap
        wait_for("registered tray icon", initially_registered, 60)
        for number, (name, palette) in enumerate(((initial, 0 if initial == "titanium" else 3),
                ("cobalt", 3) if initial == "titanium" else ("titanium", 0),
                ("graphite", 20), (initial, 0 if initial == "titanium" else 3))):
            if number:
                if file_palette_probe:
                    choose(name)
                else:
                    choose_icon_in_settings(native, main, name, output)
            wait_for("selected " + name, lambda: native.state(tray)["palette"] == palette)
            if default_profile:
                from windows_taskbar_observe import shell_properties
                wait_for("owned shortcut " + name, lambda: shortcut_has_palette(main, name), 10)
            time.sleep(0.7)
            for attention in (False, True):
                prefix = f"{number}-{name}-{'attention' if attention else 'normal'}"
                show_notification_area(native)
                native.message(tray, 0x804f, int(attention))
                time.sleep(0.03)
                native.message(tray, 0x804f, int(attention))
                time.sleep(0.03)
                state, rectangle = native.state(tray), native.rectangle(tray)
                screen = ImageGrab.grab(all_screens=True)
                screen.save(output / (prefix + "-desktop.png"))
                if rectangle["hresult"] == 0:
                    box = rectangle["rect"]
                    if box[2] > box[0] and box[3] > box[1]:
                        screen.crop(tuple(box)).save(output / (prefix + "-tray.png"))
                from windows_taskbar_observe import shell_properties, taskbar_buttons
                entry = {"name": name, "attention": attention, "state": state, "rectangle": rectangle,
                         "shell_properties": shell_properties(main),
                         "taskbar_buttons": taskbar_buttons(native, screen, output, prefix),
                         "window_icon": native.window_icon(main, output / (prefix + "-window.png"))}
                report["samples"].append(entry)
                if not state["registered"]:
                    raise RuntimeError("Explorer lost registration after " + prefix)
                send_keys("{ESC}")
        hashes = [s["window_icon"]["sha256"] for s in report["samples"][::2]]
        if len(set(hashes[:3])) != 3 or hashes[0] != hashes[3]:
            raise RuntimeError("Native window icons did not follow three palettes and round-trip")
        report["native_palette_roundtrip"] = True
        if default_profile:
            from windows_installation_fixture import pin_product
            report["taskbar_pin"] = pin_product(native, output)
        if elevated_case:
            from pywinauto import Desktop
            Desktop(backend="uia").window(handle=main).set_focus()
            window = Desktop(backend="uia").window(handle=main)
            bounds = window.rectangle()
            from pywinauto import mouse
            mouse.click(coords=((bounds.left + bounds.right) // 2, bounds.top + 10))
            wait_for("foreground for New Window", lambda: native.user.GetForegroundWindow() == main)
            keys = (0x11, 0x10, 0x45)
            try:
                for key in keys:
                    native.user.keybd_event(key, native.user.MapVirtualKeyW(key, 0), 0, 0)
                time.sleep(.1)
            finally:
                for key in reversed(keys):
                    native.user.keybd_event(key, native.user.MapVirtualKeyW(key, 0), 2, 0)
        else:
            peer = subprocess.Popen([str(executable), "--new-instance", "--working-directory", str(project)],
                                    env=env, stdin=subprocess.DEVNULL, stdout=subprocess.DEVNULL,
                                    stderr=subprocess.DEVNULL)
        peer_owner = app.pid if elevated_case else peer.pid
        peer_tray = tray if elevated_case else wait_for("second process tray", lambda: next(
            (h for h, cls, _ in native.windows(peer_owner) if cls == "NebulaTrayWindow"), None), 30)
        peer_window = wait_for("second process window", lambda: next(
            (h for h, cls, visible in native.windows(peer_owner)
             if visible and cls != "NebulaTrayWindow" and h != main), None), 30)
        if file_palette_probe:
            choose("titanium")
        else:
            choose_icon_in_settings(native, peer_window, "titanium", output)
        wait_for("peer titanium palette", lambda: native.state(peer_tray)["palette"] == 0)
        time.sleep(2)
        report["resident_windows"] = {"primary_pid": app.pid, "peer_pid": peer_owner,
            "case": "administrator single owner" if elevated_case else "ordinary multiple instances",
            "primary": native.state(tray), "peer": native.state(peer_tray),
            "primary_shell_properties": shell_properties(main),
            "peer_shell_properties": shell_properties(peer_window),
            "primary_icon": native.window_icon(main, output / "primary-after-peer-change.png"),
            "peer_icon": native.window_icon(peer_window, output / "peer-after-change.png")}
        show_notification_area(native)
        ImageGrab.grab(all_screens=True).save(output / "multiple-instances-desktop.png")
        if native.state(tray)["palette"] != native.state(peer_tray)["palette"]:
            report["resident_windows"]["mismatch_reproduced"] = True
            raise RuntimeError("Two live instances sharing settings retain different selected tray palettes")
        if default_profile:
            from windows_taskbar_observe import live_window_state
            report["owned_shortcut"] = str(owned_shortcut)
            report["product_palette_observations"] = []
            for palette in ("cobalt", "titanium", "cobalt", "titanium", "cobalt"):
                choose_icon_in_settings(native, peer_window, palette, output)
                expected = 3 if palette == "cobalt" else 0
                wait_for("both resident palettes " + palette,
                    lambda: native.state(tray)["palette"] == expected and native.state(peer_tray)["palette"] == expected)
                wait_for("owned shortcut " + palette, lambda: shortcut_has_palette(main, palette), 10)
                time.sleep(1)
                screen = ImageGrab.grab(all_screens=True)
                prefix = "product-two-window-" + str(len(report["product_palette_observations"])) + "-" + palette
                screen.save(output / (prefix + "-desktop.png"))
                report["product_palette_observations"].append({"palette": palette,
                    "windows": live_window_state(native, [main, peer_window]),
                    "primary_shell": shell_properties(main), "peer_shell": shell_properties(peer_window),
                    "taskbar": taskbar_buttons(native, screen, output, prefix)})
                current = report["product_palette_observations"][-1]
                first = report["product_palette_observations"][0]
                if current["windows"] != first["windows"]:
                    raise RuntimeError("Palette round trip changed window identity, geometry, visibility or foreground")
                if not unchanged_group_order(first["taskbar"], current["taskbar"]):
                    raise RuntimeError("Palette round trip reordered existing taskbar groups")
                if not any(button["product"] and button.get("image") for button in current["taskbar"]):
                    raise RuntimeError("No product taskbar pixels captured for review")
            report["requires_visual_review"] = True
        elif os.environ.get("PEBREL_QA_ICON_DIAGNOSTIC") == "shell-modes":
            from windows_taskbar_modes import observe_modes
            sources = {entry["name"]: entry["shell_properties"]["relaunch_icon"].removesuffix(",0")
                       for entry in report["samples"] if not entry["attention"]}
            report["shell_mode_diagnostics"] = observe_modes(native, sources, output)
        else:
            from windows_taskbar_observe import (live_window_state, notify_icon_change,
                                                 refresh_taskbar_registration)
            report["before_shell_refresh"] = live_window_state(native, [main, peer_window])
            report["shell_invalidation_diagnostics"] = []
            location = report["resident_windows"]["primary_shell_properties"]["relaunch_icon"]
            for diagnostic, associations in (("selected-icon", False), ("associations", True)):
                entry = notify_icon_change(location, associations=associations)
                time.sleep(1)
                screen = ImageGrab.grab(all_screens=True)
                prefix = "after-" + diagnostic + "-notification"
                screen.save(output / (prefix + "-desktop.png"))
                entry.update({"name": diagnostic,
                    "taskbar": taskbar_buttons(native, screen, output, prefix),
                    "windows": live_window_state(native, [main, peer_window])})
                report["shell_invalidation_diagnostics"].append(entry)
            report["single_taskbar_registration_diagnostic"] = refresh_taskbar_registration([main])
            time.sleep(1)
            screen = ImageGrab.grab(all_screens=True)
            screen.save(output / "after-single-taskbar-registration-desktop.png")
            report["taskbar_after_single_registration"] = taskbar_buttons(
                native, screen, output, "after-single-taskbar-registration")
            report["taskbar_registration_diagnostic"] = refresh_taskbar_registration([main, peer_window])
            time.sleep(1)
            screen = ImageGrab.grab(all_screens=True)
            screen.save(output / "after-taskbar-registration-desktop.png")
            report["taskbar_after_registration"] = taskbar_buttons(
                native, screen, output, "after-taskbar-registration")
            report["after_shell_refresh"] = live_window_state(native, [main, peer_window])
            if report["after_shell_refresh"] != report["before_shell_refresh"]:
                raise RuntimeError("Shell icon diagnostics changed window ownership, visibility, geometry or focus")
            report["windows_after_registration"] = {
                "primary": native.windows(app.pid), "peer": native.windows(peer.pid),
                "primary_shell": shell_properties(main), "peer_shell": shell_properties(peer_window)}
            from windows_taskbar_observe import stable_icon_diagnostic
            report["stable_icon_diagnostic"] = stable_icon_diagnostic(
                native, [main, peer_window], choose,
                lambda palette: native.state(tray)["palette"] == palette
                    and native.state(peer_tray)["palette"] == palette, output)
            from windows_taskbar_observe import group_state_diagnostic
            report["group_state_diagnostic"] = group_state_diagnostic(native, [main, peer_window], output)
    except Exception as error:
        report["errors"].append(f"{type(error).__name__}: {error}")
        report["failure_shell_window"] = shell_ready(native)
        report["saved_fixture_settings"] = settings.read_text(encoding="utf-8")
        ImageGrab.grab(all_screens=True).save(output / "failure-desktop.png")
    finally:
        if peer and peer.poll() is None:
            subprocess.run(["taskkill.exe", "/PID", str(peer.pid), "/T", "/F"], capture_output=True, timeout=15)
        if app and app.poll() is None:
            subprocess.run(["taskkill.exe", "/PID", str(app.pid), "/T", "/F"], capture_output=True, timeout=15)
        for process in (app, peer):
            if process:
                log = Path(tempfile.gettempdir()) / f"Pebrel-{process.pid}.log"
                if log.is_file():
                    shutil.copyfile(log, output / f"product-{process.pid}.log")
        (output / "observations.json").write_text(json.dumps(report, indent=2) + "\n", encoding="utf-8")
        if default_profile:
            owned_shortcut.unlink(missing_ok=True)
            shutil.rmtree(config)
        shutil.rmtree(root)
    print(json.dumps({"samples": len(report["samples"]), "errors": report["errors"]}), flush=True)
    return int(bool(report["errors"]))


def run_in_ordinary_shell(executable, output):
    import winreg
    native = Native()
    bar = wait_for("existing runner Explorer", lambda: shell_ready(native), 30)
    pid = wt.DWORD()
    native.user.GetWindowThreadProcessId(bar, ctypes.byref(pid))
    api = WindowsTokens()
    token = api.current_token(0x008B)
    restricted = None
    key = None
    previous = None
    try:
        elevated_shell = process_elevated(pid.value)
        print("Hosted Explorer pid=" + str(pid.value) + ", elevated=" + str(elevated_shell), flush=True)
        if elevated_shell:
            if not api.elevated(token):
                raise RuntimeError("Cannot replace an elevated hosted shell from an ordinary parent")
            # Only this disposable hosted desktop is restarted, before any product
            # window exists. Prevent Winlogon racing us with another elevated shell.
            key = winreg.OpenKey(winreg.HKEY_LOCAL_MACHINE,
                r"SOFTWARE\Microsoft\Windows NT\CurrentVersion\Winlogon", 0,
                winreg.KEY_QUERY_VALUE | winreg.KEY_SET_VALUE)
            try:
                previous = winreg.QueryValueEx(key, "AutoRestartShell")
            except FileNotFoundError:
                pass
            winreg.SetValueEx(key, "AutoRestartShell", 0, winreg.REG_DWORD, 0)
            subprocess.run(["taskkill.exe", "/PID", str(pid.value), "/F"], check=True, timeout=15)
            wait_for("old hosted Explorer exits", lambda: not shell_ready(native), 15)
        if api.elevated(token):
            restricted = api.restrict(token)
        return api.run(restricted or token,
            [sys.executable, __file__, "--worker", executable, str(output)])
    finally:
        if key is not None:
            try:
                if previous is None:
                    winreg.DeleteValue(key, "AutoRestartShell")
                else:
                    winreg.SetValueEx(key, "AutoRestartShell", 0, previous[1], previous[0])
            finally:
                winreg.CloseKey(key)
        if restricted:
            api.kernel.CloseHandle(restricted)
        api.kernel.CloseHandle(token)


if __name__ == "__main__":
    if os.name != "nt" or os.environ.get("RUNNER_ENVIRONMENT") != "github-hosted":
        raise SystemExit("Requires an isolated GitHub-hosted Windows runner")
    if sys.argv[1] == "--worker":
        raise SystemExit(worker(Path(sys.argv[2]).resolve(), Path(sys.argv[3]).resolve()))
    output = Path(sys.argv[2]).resolve()
    output.mkdir(parents=True, exist_ok=True)
    finish_hosted_privacy_screen(output)
    if os.environ.get("PEBREL_QA_SHELL_CONTEXT") == "existing-elevated":
        raise SystemExit(worker(Path(sys.argv[1]).resolve(), output))
    raise SystemExit(run_in_ordinary_shell(sys.argv[1], output))
