"""Read shell icon properties and identify visible buttons in the isolated QA desktop."""
from __future__ import annotations

import ctypes
from ctypes import wintypes as wt
import hashlib
from pathlib import Path
import uuid


class Guid(ctypes.Structure):
    _fields_ = [("a", wt.DWORD), ("b", wt.WORD), ("c", wt.WORD), ("d", ctypes.c_ubyte * 8)]

    @classmethod
    def parse(cls, text):
        return cls.from_buffer_copy(uuid.UUID(text).bytes_le)


class PropertyKey(ctypes.Structure):
    _fields_ = [("fmtid", Guid), ("pid", wt.DWORD)]


class PropertyValue(ctypes.Union):
    # PROPVARIANT also contains a counted-array pair, which controls its size.
    class Counted(ctypes.Structure):
        _fields_ = [("count", wt.ULONG), ("data", ctypes.c_void_p)]
    _fields_ = [("text", ctypes.c_void_p), ("counted", Counted), ("integer", ctypes.c_int64)]


class PropVariant(ctypes.Structure):
    _fields_ = [("vt", wt.WORD), ("reserved", wt.WORD * 3), ("value", PropertyValue)]


def shortcut_icon_location(path):
    ole = ctypes.WinDLL("ole32")
    create = ole.CoCreateInstance
    create.argtypes = [ctypes.POINTER(Guid), ctypes.c_void_p, wt.DWORD,
                       ctypes.POINTER(Guid), ctypes.POINTER(ctypes.c_void_p)]
    create.restype = ctypes.c_long
    link, file = ctypes.c_void_p(), ctypes.c_void_p()
    clsid, iid = Guid.parse("00021401-0000-0000-c000-000000000046"), Guid.parse("000214f9-0000-0000-c000-000000000046")
    def table(pointer):
        return ctypes.cast(pointer, ctypes.POINTER(ctypes.POINTER(ctypes.c_void_p))).contents
    try:
        code = create(ctypes.byref(clsid), None, 1, ctypes.byref(iid), ctypes.byref(link))
        if code < 0: raise RuntimeError(f"Create shortcut reader: {code:#x}")
        query = ctypes.WINFUNCTYPE(ctypes.c_long, ctypes.c_void_p, ctypes.POINTER(Guid), ctypes.POINTER(ctypes.c_void_p))(table(link)[0])
        iid_file = Guid.parse("0000010b-0000-0000-c000-000000000046")
        code = query(link, ctypes.byref(iid_file), ctypes.byref(file))
        if code < 0: raise RuntimeError(f"Query shortcut file: {code:#x}")
        load = ctypes.WINFUNCTYPE(ctypes.c_long, ctypes.c_void_p, wt.LPCWSTR, wt.DWORD)(table(file)[5])
        code = load(file, str(path), 0)
        if code < 0: raise RuntimeError(f"Load shortcut: {code:#x}")
        get_icon = ctypes.WINFUNCTYPE(ctypes.c_long, ctypes.c_void_p, wt.LPWSTR, ctypes.c_int, ctypes.POINTER(ctypes.c_int))(table(link)[16])
        text, index = ctypes.create_unicode_buffer(32768), ctypes.c_int()
        code = get_icon(link, text, len(text), ctypes.byref(index))
        if code < 0: raise RuntimeError(f"Read shortcut icon: {code:#x}")
        return text.value + "," + str(index.value)
    finally:
        for pointer in (file, link):
            if pointer: ctypes.WINFUNCTYPE(wt.ULONG, ctypes.c_void_p)(table(pointer)[2])(pointer)


def shell_properties(hwnd):
    shell = ctypes.WinDLL("shell32")
    ole = ctypes.WinDLL("ole32")
    get_store = shell.SHGetPropertyStoreForWindow
    get_store.argtypes = [wt.HWND, ctypes.POINTER(Guid), ctypes.POINTER(ctypes.c_void_p)]
    get_store.restype = ctypes.c_long
    clear = ole.PropVariantClear
    clear.argtypes, clear.restype = [ctypes.POINTER(PropVariant)], ctypes.c_long
    interface = ctypes.c_void_p()
    iid = Guid.parse("886d8eeb-8cf2-4446-8d02-cdba1dbdcf99")
    result = get_store(hwnd, ctypes.byref(iid), ctypes.byref(interface))
    if result < 0:
        raise RuntimeError(f"SHGetPropertyStoreForWindow: {result:#x}")
    table = ctypes.cast(interface, ctypes.POINTER(ctypes.POINTER(ctypes.c_void_p))).contents
    get_value = ctypes.WINFUNCTYPE(ctypes.c_long, ctypes.c_void_p,
                                  ctypes.POINTER(PropertyKey), ctypes.POINTER(PropVariant))(table[5])
    release = ctypes.WINFUNCTYPE(wt.ULONG, ctypes.c_void_p)(table[2])
    values = {}
    try:
        for name, number in (("relaunch_icon", 3), ("app_id", 5)):
            key = PropertyKey(Guid.parse("9f4c2855-9f79-4b39-a8d0-e1d42de1d5f3"), number)
            value = PropVariant()
            try:
                result = get_value(interface, ctypes.byref(key), ctypes.byref(value))
                if result < 0:
                    raise RuntimeError(f"IPropertyStore.GetValue {name}: {result:#x}")
                values[name] = ctypes.wstring_at(value.value.text) if value.vt == 31 else None
                values[name + "_type"] = value.vt
            finally:
                clear(ctypes.byref(value))
    finally:
        release(interface)
    location = values.get("relaunch_icon")
    import os
    if not location and os.environ.get("PEBREL_QA_ICON_DIAGNOSTIC") == "product-default":
        link = Path(os.environ["APPDATA"]) / "Microsoft/Windows/Start Menu/Programs/Pebrel/Pebrel.lnk"
        values["window_relaunch_icon"] = None
        values["icon_source"] = "owned_start_menu_shortcut"
        values["shortcut"] = str(link)
        values["shortcut_sha256"] = hashlib.sha256(link.read_bytes()).hexdigest()
        location = shortcut_icon_location(link)
        values["effective_icon"] = location
    if location:
        path = Path(location.removesuffix(",0"))
        values["icon_exists"] = path.is_file()
        if path.is_file():
            values["icon_sha256"] = hashlib.sha256(path.read_bytes()).hexdigest()
    return values


def taskbar_buttons(native, screen, output, prefix, extra_labels=()):
    from pywinauto import Desktop
    bar = native.user.FindWindowW("Shell_TrayWnd", None)
    window = Desktop(backend="uia").window(handle=bar)
    buttons = []
    for item in window.descendants():
        if not item.is_visible():
            continue
        name = item.window_text()
        identity = item.element_info.automation_id
        product = any(label in (name + " " + identity).casefold()
                      for label in ("pebrel", "project") + extra_labels)
        if item.element_info.control_type not in ("Button", "MenuItem") and not product:
            continue
        rect = item.rectangle()
        box = [rect.left, rect.top, rect.right, rect.bottom]
        record = {"name": name, "rect": box, "automation_id": identity,
                  "control_type": item.element_info.control_type, "product": product}
        if product:
            path = output / f"{prefix}-taskbar-{len(buttons)}.png"
            screen.crop(tuple(box)).save(path)
            record["image"] = path.name
        buttons.append(record)
    return buttons


def refresh_taskbar_registration(windows):
    """Diagnostic only: compare Explorer after re-registering the same live HWNDs.

    ITaskbarList documents AddTab/DeleteTab as shell entries. This does not hide,
    close or recreate a product window, and is not applied to the product source.
    """
    ole = ctypes.WinDLL("ole32")
    ole.CoInitializeEx.argtypes = [ctypes.c_void_p, wt.DWORD]
    ole.CoInitializeEx.restype = ctypes.c_long
    initialized = ole.CoInitializeEx(None, 2)
    if initialized < 0 and initialized != -2147417850:  # RPC_E_CHANGED_MODE
        raise RuntimeError(f"CoInitializeEx: {initialized:#x}")
    create = ole.CoCreateInstance
    create.argtypes = [ctypes.POINTER(Guid), ctypes.c_void_p, wt.DWORD,
                       ctypes.POINTER(Guid), ctypes.POINTER(ctypes.c_void_p)]
    create.restype = ctypes.c_long
    instance = ctypes.c_void_p()
    clsid = Guid.parse("56fdf344-fd6d-11d0-958a-006097c9a090")
    iid = Guid.parse("56fdf342-fd6d-11d0-958a-006097c9a090")
    try:
        result = create(ctypes.byref(clsid), None, 1, ctypes.byref(iid), ctypes.byref(instance))
        if result < 0:
            raise RuntimeError(f"CoCreateInstance TaskbarList: {result:#x}")
        table = ctypes.cast(instance, ctypes.POINTER(ctypes.POINTER(ctypes.c_void_p))).contents
        init = ctypes.WINFUNCTYPE(ctypes.c_long, ctypes.c_void_p)(table[3])
        add = ctypes.WINFUNCTYPE(ctypes.c_long, ctypes.c_void_p, wt.HWND)(table[4])
        delete = ctypes.WINFUNCTYPE(ctypes.c_long, ctypes.c_void_p, wt.HWND)(table[5])
        result = init(instance)
        if result < 0:
            raise RuntimeError(f"ITaskbarList.HrInit: {result:#x}")
        receipt = []
        try:
            for hwnd in windows:
                receipt.append({"hwnd": hwnd, "delete_result": delete(instance, hwnd)})
        finally:
            for entry in receipt:
                entry["add_result"] = add(instance, entry["hwnd"])
        return receipt
    finally:
        if instance:
            release = ctypes.WINFUNCTYPE(wt.ULONG, ctypes.c_void_p)(table[2])
            release(instance)
        if initialized >= 0:
            ole.CoUninitialize()


def notify_icon_change(location, associations=False):
    """Diagnostic shell cache notifications; no product or user shortcut changes."""
    import time
    shell = ctypes.WinDLL("shell32")
    notify = shell.SHChangeNotify
    notify.argtypes = [ctypes.c_long, wt.UINT, ctypes.c_void_p, ctypes.c_void_p]
    notify.restype = None
    # SHCNF_FLUSH waits for delivery; this void API does not acknowledge repaint.
    flags = 0x1000
    path = None
    if associations:
        event = 0x08000000  # SHCNE_ASSOCCHANGED; isolated runner comparison only.
    else:
        event = 0x00002000  # SHCNE_UPDATEITEM for this exact selected ICO.
        flags |= 0x0005  # SHCNF_PATHW
        path = ctypes.create_unicode_buffer(str(Path(location.removesuffix(",0"))))
    started = time.monotonic()
    notify(event, flags, ctypes.cast(path, ctypes.c_void_p) if path else None, None)
    return {"event": event, "flags": flags, "seconds": time.monotonic() - started,
            "path": location if path else None, "result": "notification call returned"}


def live_window_state(native, windows):
    """Capture visibility/geometry/ownership without activating any window."""
    foreground = native.user.GetForegroundWindow
    foreground.argtypes, foreground.restype = [], wt.HWND
    get_rect = native.user.GetWindowRect
    get_rect.argtypes, get_rect.restype = [wt.HWND, ctypes.POINTER(wt.RECT)], wt.BOOL
    visible = native.user.IsWindowVisible
    visible.argtypes, visible.restype = [wt.HWND], wt.BOOL
    state = {"foreground": foreground(), "windows": []}
    for hwnd in windows:
        pid = wt.DWORD()
        native.user.GetWindowThreadProcessId(hwnd, ctypes.byref(pid))
        rect = wt.RECT()
        valid = bool(get_rect(hwnd, ctypes.byref(rect)))
        state["windows"].append({"hwnd": hwnd, "pid": pid.value,
            "visible": bool(visible(hwnd)), "valid": valid,
            "rect": [rect.left, rect.top, rect.right, rect.bottom]})
    return state


def set_relaunch_icon(hwnd, icon):
    """Change one property in an isolated fixture window; keep its app identity."""
    shell = ctypes.WinDLL("shell32")
    get_store = shell.SHGetPropertyStoreForWindow
    get_store.argtypes = [wt.HWND, ctypes.POINTER(Guid), ctypes.POINTER(ctypes.c_void_p)]
    get_store.restype = ctypes.c_long
    interface = ctypes.c_void_p()
    iid = Guid.parse("886d8eeb-8cf2-4446-8d02-cdba1dbdcf99")
    result = get_store(hwnd, ctypes.byref(iid), ctypes.byref(interface))
    if result < 0:
        raise RuntimeError(f"SHGetPropertyStoreForWindow: {result:#x}")
    table = ctypes.cast(interface, ctypes.POINTER(ctypes.POINTER(ctypes.c_void_p))).contents
    set_value = ctypes.WINFUNCTYPE(ctypes.c_long, ctypes.c_void_p,
                                  ctypes.POINTER(PropertyKey), ctypes.POINTER(PropVariant))(table[6])
    commit = ctypes.WINFUNCTYPE(ctypes.c_long, ctypes.c_void_p)(table[7])
    release = ctypes.WINFUNCTYPE(wt.ULONG, ctypes.c_void_p)(table[2])
    text = ctypes.create_unicode_buffer(str(icon) + ",0")
    value = PropVariant()
    value.vt = 31
    value.value.text = ctypes.cast(text, ctypes.c_void_p).value
    key = PropertyKey(Guid.parse("9f4c2855-9f79-4b39-a8d0-e1d42de1d5f3"), 3)
    try:
        result = set_value(interface, ctypes.byref(key), ctypes.byref(value))
        if result < 0:
            raise RuntimeError(f"SetValue relaunch icon: {result:#x}")
        result = commit(interface)
        if result < 0:
            raise RuntimeError(f"Commit relaunch icon: {result:#x}")
    finally:
        release(interface)


class ShellFileInfo(ctypes.Structure):
    _fields_ = [("icon", wt.HANDLE), ("index", ctypes.c_int), ("attributes", wt.DWORD),
                ("display", wt.WCHAR * 260), ("type_name", wt.WCHAR * 80)]


def extract_icon_location(path):
    """Use the old ICO's actual IExtractIcon contract required by SHUpdateImage."""
    shell, ole = ctypes.WinDLL("shell32"), ctypes.WinDLL("ole32")
    parse = shell.SHParseDisplayName
    parse.argtypes = [wt.LPCWSTR, ctypes.c_void_p, ctypes.POINTER(ctypes.c_void_p),
                      wt.ULONG, ctypes.POINTER(wt.ULONG)]
    parse.restype = ctypes.c_long
    bind = shell.SHBindToParent
    bind.argtypes = [ctypes.c_void_p, ctypes.POINTER(Guid), ctypes.POINTER(ctypes.c_void_p),
                     ctypes.POINTER(ctypes.c_void_p)]
    bind.restype = ctypes.c_long
    ole.CoTaskMemFree.argtypes, ole.CoTaskMemFree.restype = [ctypes.c_void_p], None
    pidl, folder, child, extractor = (ctypes.c_void_p() for _ in range(4))
    def require(result, operation):
        if result < 0:
            raise RuntimeError(f"{operation}: {result:#x}")
    try:
        require(parse(str(path), None, ctypes.byref(pidl), 0, None), "SHParseDisplayName")
        folder_iid = Guid.parse("000214e6-0000-0000-c000-000000000046")
        require(bind(pidl, ctypes.byref(folder_iid), ctypes.byref(folder), ctypes.byref(child)),
                "SHBindToParent")
        table = ctypes.cast(folder, ctypes.POINTER(ctypes.POINTER(ctypes.c_void_p))).contents
        get_object = ctypes.WINFUNCTYPE(ctypes.c_long, ctypes.c_void_p, wt.HWND, wt.UINT,
            ctypes.POINTER(ctypes.c_void_p), ctypes.POINTER(Guid), ctypes.POINTER(wt.UINT),
            ctypes.POINTER(ctypes.c_void_p))(table[10])
        extractor_iid = Guid.parse("000214fa-0000-0000-c000-000000000046")
        children = (ctypes.c_void_p * 1)(child.value)
        require(get_object(folder, None, 1, children, ctypes.byref(extractor_iid), None,
                           ctypes.byref(extractor)), "IShellFolder.GetUIObjectOf")
        table = ctypes.cast(extractor, ctypes.POINTER(ctypes.POINTER(ctypes.c_void_p))).contents
        get_location = ctypes.WINFUNCTYPE(ctypes.c_long, ctypes.c_void_p, wt.UINT, wt.LPWSTR,
            wt.UINT, ctypes.POINTER(ctypes.c_int), ctypes.POINTER(wt.UINT))(table[3])
        text, index, flags = ctypes.create_unicode_buffer(32768), ctypes.c_int(), wt.UINT()
        require(get_location(extractor, 0, text, len(text), ctypes.byref(index), ctypes.byref(flags)),
                "IExtractIcon.GetIconLocation")
        return {"icon_file": text.value, "file_index": index.value, "flags": flags.value}
    finally:
        for pointer in (extractor, folder):
            if pointer:
                table = ctypes.cast(pointer, ctypes.POINTER(ctypes.POINTER(ctypes.c_void_p))).contents
                ctypes.WINFUNCTYPE(wt.ULONG, ctypes.c_void_p)(table[2])(pointer)
        if pidl:
            ole.CoTaskMemFree(pidl)


def icon_cache_entry(path):
    shell = ctypes.WinDLL("shell32")
    get_info = shell.SHGetFileInfoW
    get_info.argtypes = [wt.LPCWSTR, wt.DWORD, ctypes.POINTER(ShellFileInfo), wt.UINT, wt.UINT]
    get_info.restype = ctypes.c_size_t
    index = ShellFileInfo()
    if not get_info(str(path), 0, ctypes.byref(index), ctypes.sizeof(index), 0x4000):
        raise RuntimeError("SHGetFileInfo system image index failed")
    return {"system_index": index.index, **extract_icon_location(path)}


def update_cached_icon(entry):
    update = ctypes.WinDLL("shell32").SHUpdateImageW
    update.argtypes, update.restype = [wt.LPCWSTR, ctypes.c_int, wt.UINT, ctypes.c_int], None
    update(entry["icon_file"], entry["file_index"], entry["flags"], entry["system_index"])


def stable_icon_diagnostic(native, windows, choose, selected, output):
    """Evaluate an atomic fixed-path ICO with shell notifications on the same binary."""
    import os
    import time
    from PIL import ImageGrab
    source = Path(shell_properties(windows[0])["relaunch_icon"].removesuffix(",0"))
    stable = source.parent / "qa-fixed-taskbar.ico"
    stable.write_bytes(source.read_bytes())
    for hwnd in windows:
        set_relaunch_icon(hwnd, stable)
    refresh_taskbar_registration(windows)
    time.sleep(1)
    report = {"initial_windows": live_window_state(native, windows), "steps": []}
    for name, palette in (("cobalt", 3), ("titanium", 0)):
        choose(name)
        deadline = time.monotonic() + 10
        while True:
            locations = [Path(shell_properties(hwnd)["relaunch_icon"].removesuffix(",0"))
                         for hwnd in windows]
            if selected(palette) and all(path.name.startswith(name + "-") for path in locations):
                break
            if time.monotonic() > deadline:
                raise RuntimeError("Both product palettes did not converge during stable-icon diagnostic")
            time.sleep(0.1)
        source = locations[0]
        if source == stable:
            raise RuntimeError("Product observer did not publish the new immutable icon")
        for hwnd in windows:
            set_relaunch_icon(hwnd, stable)
        cache_entry = icon_cache_entry(stable)
        before = ImageGrab.grab(all_screens=True)
        before.save(output / ("stable-" + name + "-before-desktop.png"))
        entry = {"palette": name, "cache_entry": cache_entry,
                 "before": taskbar_buttons(native, before, output, "stable-" + name + "-before")}
        temporary = stable.with_suffix(".pending")
        temporary.write_bytes(source.read_bytes())
        os.replace(temporary, stable)
        entry["update_item"] = notify_icon_change(str(stable) + ",0")
        time.sleep(1)
        screen = ImageGrab.grab(all_screens=True)
        prefix = "stable-" + name + "-after-item"
        screen.save(output / (prefix + "-desktop.png"))
        entry["after_item"] = taskbar_buttons(native, screen, output, prefix)
        update_cached_icon(cache_entry)
        time.sleep(1)
        screen = ImageGrab.grab(all_screens=True)
        prefix = "stable-" + name + "-after-image"
        screen.save(output / (prefix + "-desktop.png"))
        entry["after_image"] = taskbar_buttons(native, screen, output, prefix)
        entry["windows"] = live_window_state(native, windows)
        report["steps"].append(entry)
        import json
        (output / "stable-icon-diagnostic.json").write_text(json.dumps(report, indent=2) + "\n",
                                                          encoding="utf-8")
        if entry["windows"] != report["initial_windows"]:
            raise RuntimeError("Stable icon diagnostic changed windows or focus")
    return report


def taskbar_progress(hwnd, percent):
    ole = ctypes.WinDLL("ole32")
    create = ole.CoCreateInstance
    create.argtypes = [ctypes.POINTER(Guid), ctypes.c_void_p, wt.DWORD,
                       ctypes.POINTER(Guid), ctypes.POINTER(ctypes.c_void_p)]
    create.restype = ctypes.c_long
    clsid = Guid.parse("56fdf344-fd6d-11d0-958a-006097c9a090")
    iid = Guid.parse("ea1afb91-9e28-4b86-90e9-9e9f8a5eefaf")
    instance = ctypes.c_void_p()
    result = create(ctypes.byref(clsid), None, 1, ctypes.byref(iid), ctypes.byref(instance))
    if result < 0:
        raise RuntimeError(f"Create taskbar progress: {result:#x}")
    table = ctypes.cast(instance, ctypes.POINTER(ctypes.POINTER(ctypes.c_void_p))).contents
    try:
        initialize = ctypes.WINFUNCTYPE(ctypes.c_long, ctypes.c_void_p)(table[3])
        state = ctypes.WINFUNCTYPE(ctypes.c_long, ctypes.c_void_p, wt.HWND, ctypes.c_int)(table[10])
        value = ctypes.WINFUNCTYPE(ctypes.c_long, ctypes.c_void_p, wt.HWND,
                                  ctypes.c_uint64, ctypes.c_uint64)(table[9])
        results = [initialize(instance), state(instance, hwnd, 2 if percent is not None else 0)]
        if percent is not None:
            results.append(value(instance, hwnd, percent, 100))
        if any(code < 0 for code in results):
            raise RuntimeError(f"Taskbar progress call failed: {results}")
        return results
    finally:
        ctypes.WINFUNCTYPE(wt.ULONG, ctypes.c_void_p)(table[2])(instance)


def group_state_diagnostic(native, windows, output):
    """Check an existing progress indicator and a later foreign taskbar group."""
    import subprocess
    import time
    from PIL import ImageGrab
    sentinel = output / "qa-foreign-taskbar-window.txt"
    sentinel.write_text("Synthetic independent taskbar order control.\n", encoding="utf-8")
    process = subprocess.Popen(["notepad.exe", str(sentinel)], stdin=subprocess.DEVNULL,
                               stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
    try:
        deadline = time.monotonic() + 15
        while not any(visible for _, _, visible in native.windows(process.pid)):
            if process.poll() is not None or time.monotonic() > deadline:
                raise RuntimeError("Isolated Notepad taskbar-order control did not open")
            time.sleep(0.2)
        report = {"foreign_pid": process.pid, "progress": taskbar_progress(windows[0], 42)}
        time.sleep(2)
        screen = ImageGrab.grab(all_screens=True)
        screen.save(output / "group-state-before-desktop.png")
        report["before"] = {"windows": live_window_state(native, windows),
            "taskbar": taskbar_buttons(native, screen, output, "group-state-before")}
        report["registration"] = refresh_taskbar_registration(windows)
        time.sleep(2)
        screen = ImageGrab.grab(all_screens=True)
        screen.save(output / "group-state-after-desktop.png")
        report["after"] = {"windows": live_window_state(native, windows),
            "taskbar": taskbar_buttons(native, screen, output, "group-state-after")}
        for phase in ("before", "after"):
            controls = report[phase]["taskbar"]
            product = [item for item in controls if item["product"]]
            foreign = [item for item in controls if "notepad" in item["name"].casefold()
                       or "qa-foreign" in item["name"].casefold()]
            if not product or not foreign:
                raise RuntimeError("Taskbar order control was missing from UI Automation")
            report[phase]["positions"] = {"product": product[0]["rect"], "foreign": foreign[0]["rect"]}
        report["positions_preserved"] = report["before"]["positions"] == report["after"]["positions"]
        report["windows_preserved"] = report["before"]["windows"] == report["after"]["windows"]
        return report
    finally:
        taskbar_progress(windows[0], None)
        if process.poll() is None:
            subprocess.run(["taskkill.exe", "/PID", str(process.pid), "/T", "/F"],
                           capture_output=True, timeout=15)
