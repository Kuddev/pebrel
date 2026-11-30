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
    if location:
        path = Path(location.removesuffix(",0"))
        values["icon_exists"] = path.is_file()
        if path.is_file():
            values["icon_sha256"] = hashlib.sha256(path.read_bytes()).hexdigest()
    return values


def taskbar_buttons(native, screen, output, prefix):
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
                      for label in ("pebrel", "project"))
        if item.element_info.control_type != "Button" and not product:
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
