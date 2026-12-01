"""Compare documented taskbar identity choices in small isolated native windows."""
from __future__ import annotations

import ctypes
from ctypes import wintypes as wt
import hashlib
import json
import os
from pathlib import Path
import subprocess
import sys
import time

from windows_taskbar_observe import Guid, PropertyKey, PropVariant, taskbar_buttons


def set_property(hwnd, number, text):
    shell = ctypes.WinDLL("shell32")
    get_store = shell.SHGetPropertyStoreForWindow
    get_store.argtypes = [wt.HWND, ctypes.POINTER(Guid), ctypes.POINTER(ctypes.c_void_p)]
    get_store.restype = ctypes.c_long
    iid = Guid.parse("886d8eeb-8cf2-4446-8d02-cdba1dbdcf99")
    store = ctypes.c_void_p()
    result = get_store(hwnd, ctypes.byref(iid), ctypes.byref(store))
    if result < 0:
        raise RuntimeError(f"SHGetPropertyStoreForWindow: {result:#x}")
    table = ctypes.cast(store, ctypes.POINTER(ctypes.POINTER(ctypes.c_void_p))).contents
    put = ctypes.WINFUNCTYPE(ctypes.c_long, ctypes.c_void_p,
        ctypes.POINTER(PropertyKey), ctypes.POINTER(PropVariant))(table[6])
    commit = ctypes.WINFUNCTYPE(ctypes.c_long, ctypes.c_void_p)(table[7])
    buffer = ctypes.create_unicode_buffer(text) if text is not None else None
    value = PropVariant()
    if buffer is not None:
        value.vt, value.value.text = 31, ctypes.cast(buffer, ctypes.c_void_p).value
    key = PropertyKey(Guid.parse("9f4c2855-9f79-4b39-a8d0-e1d42de1d5f3"), number)
    try:
        for result in (put(store, ctypes.byref(key), ctypes.byref(value)), commit(store)):
            if result < 0:
                raise RuntimeError(f"Set/commit shell property {number}: {result:#x}")
    finally:
        ctypes.WINFUNCTYPE(wt.ULONG, ctypes.c_void_p)(table[2])(store)


def write_shortcut(path, executable, arguments, identity, icon):
    existed = path.exists()
    ole = ctypes.WinDLL("ole32")
    create = ole.CoCreateInstance
    create.argtypes = [ctypes.POINTER(Guid), ctypes.c_void_p, wt.DWORD,
                       ctypes.POINTER(Guid), ctypes.POINTER(ctypes.c_void_p)]
    create.restype = ctypes.c_long
    clsid, iid = Guid.parse("00021401-0000-0000-c000-000000000046"), Guid.parse("000214f9-0000-0000-c000-000000000046")
    link, store, file = ctypes.c_void_p(), ctypes.c_void_p(), ctypes.c_void_p()
    def require(code, name):
        if code < 0:
            raise RuntimeError(f"{name}: {code:#x}")
    def table(pointer):
        return ctypes.cast(pointer, ctypes.POINTER(ctypes.POINTER(ctypes.c_void_p))).contents
    def query(pointer, identity, output):
        method = ctypes.WINFUNCTYPE(ctypes.c_long, ctypes.c_void_p, ctypes.POINTER(Guid), ctypes.POINTER(ctypes.c_void_p))(table(pointer)[0])
        require(method(pointer, ctypes.byref(identity), ctypes.byref(output)), "QueryInterface")
    try:
        require(create(ctypes.byref(clsid), None, 1, ctypes.byref(iid), ctypes.byref(link)), "Create ShellLink")
        put_path = ctypes.WINFUNCTYPE(ctypes.c_long, ctypes.c_void_p, wt.LPCWSTR)(table(link)[20])
        put_args = ctypes.WINFUNCTYPE(ctypes.c_long, ctypes.c_void_p, wt.LPCWSTR)(table(link)[11])
        put_icon = ctypes.WINFUNCTYPE(ctypes.c_long, ctypes.c_void_p, wt.LPCWSTR, ctypes.c_int)(table(link)[17])
        require(put_path(link, str(executable)), "ShellLink.SetPath")
        require(put_args(link, arguments), "ShellLink.SetArguments")
        require(put_icon(link, str(icon), 0), "ShellLink.SetIconLocation")
        query(link, Guid.parse("886d8eeb-8cf2-4446-8d02-cdba1dbdcf99"), store)
        value, text = PropVariant(), ctypes.create_unicode_buffer(identity)
        value.vt, value.value.text = 31, ctypes.cast(text, ctypes.c_void_p).value
        key = PropertyKey(Guid.parse("9f4c2855-9f79-4b39-a8d0-e1d42de1d5f3"), 5)
        put = ctypes.WINFUNCTYPE(ctypes.c_long, ctypes.c_void_p, ctypes.POINTER(PropertyKey), ctypes.POINTER(PropVariant))(table(store)[6])
        commit = ctypes.WINFUNCTYPE(ctypes.c_long, ctypes.c_void_p)(table(store)[7])
        require(put(store, ctypes.byref(key), ctypes.byref(value)), "PropertyStore.SetValue")
        require(commit(store), "PropertyStore.Commit")
        query(link, Guid.parse("0000010b-0000-0000-c000-000000000046"), file)
        save = ctypes.WINFUNCTYPE(ctypes.c_long, ctypes.c_void_p, wt.LPCWSTR, wt.BOOL)(table(file)[6])
        require(save(file, str(path), True), "PersistFile.Save")
    finally:
        for pointer in (file, store, link):
            if pointer:
                ctypes.WINFUNCTYPE(wt.ULONG, ctypes.c_void_p)(table(pointer)[2])(pointer)
    shell = ctypes.WinDLL("shell32")
    notify = shell.SHChangeNotify
    notify.argtypes = [ctypes.c_long, wt.UINT, ctypes.c_void_p, ctypes.c_void_p]
    notify.restype = None
    notify(0x00000002 if not existed else 0x00002000, 0x1005,
           ctypes.cast(ctypes.create_unicode_buffer(str(path)), ctypes.c_void_p), None)
    notify(0x00001000, 0x1005,
           ctypes.cast(ctypes.create_unicode_buffer(str(path.parent)), ctypes.c_void_p), None)


def refresh_implicit_shortcuts(executable, identity, icon):
    """Only update links with this exact AppID and executable in the disposable shell."""
    directory = Path(os.environ["APPDATA"]) / "Microsoft/Internet Explorer/Quick Launch/ImplicitAppShortcuts"
    paths = list(directory.glob("*/*.lnk")) if directory.is_dir() else []
    report = {"candidate_count": len(paths), "matched": []}
    ole = ctypes.WinDLL("ole32")
    create = ole.CoCreateInstance
    create.argtypes = [ctypes.POINTER(Guid), ctypes.c_void_p, wt.DWORD,
                       ctypes.POINTER(Guid), ctypes.POINTER(ctypes.c_void_p)]
    create.restype = ctypes.c_long
    def table(pointer):
        return ctypes.cast(pointer, ctypes.POINTER(ctypes.POINTER(ctypes.c_void_p))).contents
    def require(code, operation):
        if code < 0: raise RuntimeError(f"{operation}: {code:#x}")
    for path in paths:
        link, store, file = ctypes.c_void_p(), ctypes.c_void_p(), ctypes.c_void_p()
        clsid, iid = Guid.parse("00021401-0000-0000-c000-000000000046"), Guid.parse("000214f9-0000-0000-c000-000000000046")
        matched = False
        try:
            require(create(ctypes.byref(clsid), None, 1, ctypes.byref(iid), ctypes.byref(link)), "Create ShellLink")
            query = ctypes.WINFUNCTYPE(ctypes.c_long, ctypes.c_void_p, ctypes.POINTER(Guid), ctypes.POINTER(ctypes.c_void_p))(table(link)[0])
            iid_file = Guid.parse("0000010b-0000-0000-c000-000000000046")
            require(query(link, ctypes.byref(iid_file), ctypes.byref(file)), "Query IPersistFile")
            load = ctypes.WINFUNCTYPE(ctypes.c_long, ctypes.c_void_p, wt.LPCWSTR, wt.DWORD)(table(file)[5])
            require(load(file, str(path), 2), "Load implicit link")
            iid_store = Guid.parse("886d8eeb-8cf2-4446-8d02-cdba1dbdcf99")
            require(query(link, ctypes.byref(iid_store), ctypes.byref(store)), "Query properties")
            get_value = ctypes.WINFUNCTYPE(ctypes.c_long, ctypes.c_void_p, ctypes.POINTER(PropertyKey), ctypes.POINTER(PropVariant))(table(store)[5])
            key, value = PropertyKey(Guid.parse("9f4c2855-9f79-4b39-a8d0-e1d42de1d5f3"), 5), PropVariant()
            try:
                require(get_value(store, ctypes.byref(key), ctypes.byref(value)), "Read AppID")
                app_id = ctypes.wstring_at(value.value.text) if value.vt == 31 else None
            finally:
                ole.PropVariantClear.argtypes = [ctypes.POINTER(PropVariant)]
                ole.PropVariantClear(ctypes.byref(value))
            if app_id != identity: continue
            get_path = ctypes.WINFUNCTYPE(ctypes.c_long, ctypes.c_void_p, wt.LPWSTR, ctypes.c_int, ctypes.c_void_p, wt.DWORD)(table(link)[3])
            target = ctypes.create_unicode_buffer(32768)
            require(get_path(link, target, len(target), None, 4), "Read shortcut target")
            if not Path(target.value).samefile(executable): continue
            get_icon = ctypes.WINFUNCTYPE(ctypes.c_long, ctypes.c_void_p, wt.LPWSTR, ctypes.c_int, ctypes.POINTER(ctypes.c_int))(table(link)[16])
            old, old_index = ctypes.create_unicode_buffer(32768), ctypes.c_int()
            require(get_icon(link, old, len(old), ctypes.byref(old_index)), "Read previous icon")
            put_icon = ctypes.WINFUNCTYPE(ctypes.c_long, ctypes.c_void_p, wt.LPCWSTR, ctypes.c_int)(table(link)[17])
            save = ctypes.WINFUNCTYPE(ctypes.c_long, ctypes.c_void_p, wt.LPCWSTR, wt.BOOL)(table(file)[6])
            require(put_icon(link, icon, 0), "Update owned implicit icon")
            require(save(file, str(path), True), "Save owned implicit icon")
            report["matched"].append({"path": str(path), "old_icon": old.value,
                "new_icon": icon, "identity": identity})
            matched = True
        finally:
            for pointer in (file, store, link):
                if pointer: ctypes.WINFUNCTYPE(wt.ULONG, ctypes.c_void_p)(table(pointer)[2])(pointer)
        if matched:
            from windows_taskbar_observe import notify_icon_change
            notify_icon_change(str(path))
    return report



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

def child(mode, directory, index):
    user, ole = ctypes.WinDLL("user32", use_last_error=True), ctypes.WinDLL("ole32")
    ole.CoInitializeEx.argtypes, ole.CoInitializeEx.restype = [ctypes.c_void_p, wt.DWORD], ctypes.c_long
    result = ole.CoInitializeEx(None, 2)
    if result < 0:
        raise RuntimeError(f"CoInitializeEx: {result:#x}")
    identity = "org.qa.taskbar.palette." + mode
    if mode == "process-id" or mode.startswith("start-menu-link"):
        set_id = ctypes.WinDLL("shell32").SetCurrentProcessExplicitAppUserModelID
        set_id.argtypes, set_id.restype = [wt.LPCWSTR], ctypes.c_long
        result = set_id(identity)
        if result < 0:
            raise RuntimeError(f"SetCurrentProcessExplicitAppUserModelID: {result:#x}")
    create = user.CreateWindowExW
    create.argtypes = [wt.DWORD, wt.LPCWSTR, wt.LPCWSTR, wt.DWORD, ctypes.c_int, ctypes.c_int,
        ctypes.c_int, ctypes.c_int, wt.HWND, wt.HMENU, wt.HINSTANCE, ctypes.c_void_p]
    create.restype = wt.HWND
    # A standard top-level class with no custom icon; do not activate or obscure the product.
    hwnd = create(0x08040000, "STATIC", "Pebrel QA " + mode + " " + str(index),
        0x10CF0000, 40 + index * 45, 40 + index * 45, 380, 180, None, None, None, None)
    if not hwnd:
        raise ctypes.WinError(ctypes.get_last_error())
    load = user.LoadImageW
    load.argtypes = [wt.HINSTANCE, wt.LPCWSTR, wt.UINT, ctypes.c_int, ctypes.c_int, wt.UINT]
    load.restype = wt.HANDLE
    send = user.SendMessageW
    send.argtypes, send.restype = [wt.HWND, wt.UINT, wt.WPARAM, wt.LPARAM], ctypes.c_ssize_t
    destroy_icon = user.DestroyIcon
    destroy_icon.argtypes, destroy_icon.restype = [wt.HANDLE], wt.BOOL
    destroy_window = user.DestroyWindow
    destroy_window.argtypes, destroy_window.restype = [wt.HWND], wt.BOOL
    peek = user.PeekMessageW
    peek.argtypes, peek.restype = [ctypes.POINTER(wt.MSG), wt.HWND, wt.UINT, wt.UINT, wt.UINT], wt.BOOL
    user.TranslateMessage.argtypes = [ctypes.POINTER(wt.MSG)]
    user.DispatchMessageW.argtypes, user.DispatchMessageW.restype = [ctypes.POINTER(wt.MSG)], ctypes.c_ssize_t
    icons, selected, cache = [], None, {}
    sources = json.loads((directory / "sources.json").read_text(encoding="utf-8"))
    try:
        deadline = time.monotonic() + 240
        while not (directory / "stop").exists() and time.monotonic() < deadline:
            wanted = (directory / "choice.txt").read_text(encoding="utf-8").strip()
            if wanted != selected:
                path = sources[wanted]
                if mode == "window-properties" or mode == "clear-properties" and selected is None:
                    set_property(hwnd, 2, '"' + sys.executable + '"')
                    set_property(hwnd, 4, "Pebrel QA window-properties")
                    set_property(hwnd, 3, path + ",0")
                    set_property(hwnd, 5, identity)
                elif mode in ("window-id", "class-icon", "name-event") or mode.startswith("start-menu-link-window"):
                    set_property(hwnd, 5, identity)
                elif mode == "clear-properties":
                    for key in (2, 3, 4):
                        set_property(hwnd, key, None)
                new_icons = []
                for slot, size in ((0, 16), (1, 32)):
                    icon = cache.get((wanted, size)) if mode.endswith("-cached") else None
                    if icon is None:
                        icon = load(None, path, 1, size, size, 0x10)
                        if not icon:
                            raise ctypes.WinError(ctypes.get_last_error())
                        if mode.endswith("-cached"):
                            cache[(wanted, size)] = icon
                    new_icons.append(icon)
                    send(hwnd, 0x0080, slot, icon)
                    if mode == "class-icon":
                        change_class = user.SetClassLongPtrW
                        change_class.argtypes = [wt.HWND, ctypes.c_int, ctypes.c_ssize_t]
                        change_class.restype = ctypes.c_size_t
                        ctypes.set_last_error(0)
                        previous = change_class(hwnd, -34 if slot == 0 else -14, icon)
                        if not previous and ctypes.get_last_error():
                            raise ctypes.WinError(ctypes.get_last_error())
                if mode == "name-event":
                    notify = user.NotifyWinEvent
                    notify.argtypes, notify.restype = [wt.DWORD, wt.HWND, wt.LONG, wt.LONG], None
                    notify(0x800C, hwnd, 0, 0)
                if not mode.endswith("-cached"):
                    for icon in icons:
                        destroy_icon(icon)
                icons, selected = new_icons, wanted
                result_path = directory / (str(index) + ".json")
                temporary = result_path.with_suffix(".pending")
                temporary.write_text(json.dumps({"pid": os.getpid(), "hwnd": hwnd,
                    "palette": selected, "mode": mode, "icons": icons}) + "\n", encoding="utf-8")
                os.replace(temporary, result_path)
            message = wt.MSG()
            while peek(ctypes.byref(message), None, 0, 0, 1):
                user.TranslateMessage(ctypes.byref(message))
                user.DispatchMessageW(ctypes.byref(message))
            time.sleep(0.05)
    finally:
        destroy_window(hwnd)
        for icon in set(cache.values()) if cache else icons:
            destroy_icon(icon)
        ole.CoUninitialize()


def observe_modes(native, sources, output):
    from PIL import ImageGrab
    from windows_taskbar_lifetime import (DesktopLifetime, common_order_preserved,
                                         controlled_windows_preserved, group_order)
    from windows_taskbar_observe import (icon_cache_entry, live_window_state,
                                        notify_icon_change, update_cached_icon)
    report = []
    modes = ("start-menu-link-fixed-item", "start-menu-link-fixed-image",
             "start-menu-link-fixed-associations")
    for mode in modes:
        directory = output / ("mode-" + mode)
        directory.mkdir()
        stable_icon = directory.resolve() / "current-palette.ico"
        stable_icon.write_bytes(Path(sources["cobalt"]).read_bytes())
        (directory / "sources.json").write_text(json.dumps(
            {palette: str(stable_icon) for palette in sources}) + "\n", encoding="utf-8")
        (directory / "choice.txt").write_text("cobalt", encoding="utf-8")
        processes, streams, child_directories = [], [], [directory]
        result = {"mode": mode, "steps": [], "fixed_icon": str(stable_icon),
                  "registration_changes": False, "window_or_process_identity_changes": False}
        link = Path(os.environ["APPDATA"]) / "Microsoft/Windows/Start Menu/Programs/Pebrel QA icon control.lnk"
        if link.exists():
            raise RuntimeError("Synthetic Start menu link already exists; do not overwrite")
        arguments = subprocess.list2cmdline([str(Path(__file__).resolve()), "--child", mode, str(directory.resolve()), "0"])
        observer = None

        def launch(child_mode, child_directory, index):
            stream = (child_directory / (str(index) + ".log")).open("w", encoding="utf-8")
            streams.append(stream)
            process = subprocess.Popen([sys.executable, str(Path(__file__).resolve()),
                "--child", child_mode, str(child_directory.resolve()), str(index)], stdout=stream, stderr=stream)
            processes.append(process)
            deadline = time.monotonic() + 20
            path = child_directory / (str(index) + ".json")
            while not path.exists():
                if process.poll() is not None or time.monotonic() >= deadline:
                    raise RuntimeError("Controlled native window did not start")
                time.sleep(0.1)
            return json.loads(path.read_text(encoding="utf-8"))

        def wait_group(child_mode):
            wanted = "org.qa.taskbar.palette." + child_mode
            deadline = time.monotonic() + 20
            while time.monotonic() < deadline:
                buttons = taskbar_buttons(native, None, directory, "waiting")
                if any(item["automation_id"].removeprefix("Appid: ") == wanted for item in buttons):
                    return
                time.sleep(0.2)
            raise RuntimeError("Controlled taskbar group did not appear: " + wanted)

        def sentinel(label, index):
            path = directory / label
            path.mkdir()
            child_directories.append(path)
            (path / "sources.json").write_text(json.dumps(sources) + "\n", encoding="utf-8")
            (path / "choice.txt").write_text("cobalt", encoding="utf-8")
            child_mode = mode + "-" + label
            state = launch(child_mode, path, index)
            wait_group(child_mode)
            return state

        try:
            identity = "org.qa.taskbar.palette." + mode
            write_shortcut(link, sys.executable, arguments, identity, str(stable_icon))
            initial_link_hash = hashlib.sha256(link.read_bytes()).hexdigest()
            import win32com.client
            folder = win32com.client.Dispatch("Shell.Application").NameSpace("shell:AppsFolder")
            matches = []
            deadline = time.monotonic() + 20
            while time.monotonic() < deadline:
                matches = [{"name": item.Name, "path": item.Path} for item in folder.Items()
                           if item.ExtendedProperty("System.AppUserModel.ID") == identity]
                if matches:
                    break
                time.sleep(1)
            result["apps_folder_matches"] = matches
            result["identity"] = identity
            before = sentinel("foreign-before", 2)
            targets = [launch(mode, directory, index) for index in (0, 1)]
            wait_group(mode)
            after = sentinel("foreign-after", 3)
            identities = [identity + "-foreign-before", identity, identity + "-foreign-after"]
            controlled = [before["hwnd"], *(item["hwnd"] for item in targets), after["hwnd"]]
            initial_windows = live_window_state(native, controlled)
            initial_buttons = taskbar_buttons(native, None, directory, "initial")
            initial_order = group_order(initial_buttons, identities)
            result.update(initial_windows=initial_windows, initial_taskbar=initial_buttons,
                          initial_order=initial_order, foreign_windows=[before, after])
            observer = DesktopLifetime(native)
            observer.start()
            icon_hashes, foreign_hashes = {}, None
            for step, palette in enumerate(("cobalt", "titanium", "cobalt", "titanium", "cobalt")):
                cache_entries = ([icon_cache_entry(path) for path in (stable_icon, link)]
                                 if mode.endswith("-image") else [])
                icon_bytes = Path(sources[palette]).read_bytes()
                temporary_icon = stable_icon.with_suffix(".pending")
                temporary_icon.write_bytes(icon_bytes)
                os.replace(temporary_icon, stable_icon)
                temporary = directory / "choice.pending"
                temporary.write_text(palette, encoding="utf-8")
                os.replace(temporary, directory / "choice.txt")
                started = observer.seconds()
                notifications = [notify_icon_change(str(stable_icon))]
                if mode.endswith("-associations"):
                    notifications.append(notify_icon_change(str(link), associations=True))
                for entry in cache_entries:
                    update_cached_icon(entry)
                    notifications.append({"operation": "SHUpdateImageW", "cache_entry": entry})
                notifications.append(notify_icon_change(str(link)))
                finished = observer.seconds()
                deadline = time.monotonic() + 20
                while True:
                    if any(process.poll() is not None for process in processes):
                        raise RuntimeError("Controlled native window exited before acceptance")
                    states = [json.loads((directory / f"{index}.json").read_text(encoding="utf-8"))
                              for index in (0, 1)]
                    if all(state["palette"] == palette for state in states):
                        break
                    if time.monotonic() > deadline:
                        raise RuntimeError("Native mode fixture palette timed out")
                    time.sleep(0.1)
                windows = live_window_state(native, controlled)
                window_icons = [native.window_icon(state["hwnd"],
                    directory / f"{step}-{palette}-window-{index}.png")
                    for index, state in enumerate(states)]
                foreign_icons = [native.window_icon(state["hwnd"],
                    directory / f"{step}-{palette}-foreign-{index}.png")
                    for index, state in enumerate((before, after))]
                entry = {"palette": palette, "windows": states, "samples": [],
                    "live_windows": windows, "native_window_icons": window_icons,
                    "foreign_window_icons": foreign_icons,
                    "icon_sha256": hashlib.sha256(icon_bytes).hexdigest(),
                    "shortcut_sha256": hashlib.sha256(link.read_bytes()).hexdigest(),
                    "notification_started_seconds": started, "notification_finished_seconds": finished,
                    "notifications": notifications}
                result["steps"].append(entry)
                if windows != initial_windows:
                    raise RuntimeError("Palette notification changed controlled HWND/PID, geometry or focus")
                if entry["shortcut_sha256"] != initial_link_hash:
                    raise RuntimeError("Persistent shortcut bytes unexpectedly changed")
                hashes = [item["sha256"] for item in window_icons]
                if len(set(hashes)) != 1 or palette in icon_hashes and icon_hashes[palette] != hashes:
                    raise RuntimeError("Native window icon bytes disagreed across peers or round trips")
                icon_hashes[palette] = hashes
                current_foreign = [item["sha256"] for item in foreign_icons]
                if foreign_hashes is not None and current_foreign != foreign_hashes:
                    raise RuntimeError("Unrelated native window icons changed")
                foreign_hashes = current_foreign
                for delay in (1.5, 3.5):
                    time.sleep(delay)
                    screen = ImageGrab.grab(all_screens=True)
                    prefix = f"{step}-{palette}-{len(entry['samples'])}"
                    screen.save(directory / (prefix + "-desktop.png"))
                    resolver = {}
                    for label, parsing_name in (("shortcut", str(link)),
                                                ("apps-folder", "shell:AppsFolder\\" + identity)):
                        try:
                            resolver[label] = shell_item_icon(parsing_name, directory / (prefix + "-" + label + ".png"))
                        except Exception as error:
                            resolver[label] = {"parsing_name": parsing_name, "error": f"{type(error).__name__}: {error}"}
                    buttons = taskbar_buttons(native, screen, directory, prefix,
                        extra_labels=("org.qa.taskbar.palette", "python"))
                    sample = {"seconds_after_previous": delay, "elapsed_seconds": observer.seconds(),
                        "shell_resolver": resolver, "taskbar": buttons,
                        "controlled_windows": live_window_state(native, controlled),
                        "process_exit_codes": [process.poll() for process in processes]}
                    entry["samples"].append(sample)
                    sample["controlled_order"] = group_order(buttons, identities)
                    sample["common_order_preserved"] = common_order_preserved(initial_buttons, buttons)
                    if (sample["controlled_order"] != initial_order or not sample["common_order_preserved"]
                            or sample["controlled_windows"] != initial_windows
                            or any(code is not None for code in sample["process_exit_codes"])):
                        raise RuntimeError("Shell notification changed controlled windows or taskbar group order")
            report.append(result)
        finally:
            if observer is not None:
                result["desktop_lifetime"] = observer.finish()
                changes = result["desktop_lifetime"]["changes"]
                result["controlled_lifetime_preserved"] = bool(changes) and all(
                    controlled_windows_preserved(initial_windows, snapshot) for snapshot in changes)
            for path in child_directories:
                (path / "stop").touch()
            for process in processes:
                try:
                    process.wait(timeout=5)
                except subprocess.TimeoutExpired:
                    subprocess.run(["taskkill.exe", "/PID", str(process.pid), "/T", "/F"], capture_output=True, timeout=15)
            for stream in streams:
                stream.close()
            link.unlink(missing_ok=True)
            (directory / "result.json").write_text(json.dumps(result, indent=2) + "\n", encoding="utf-8")
        if result["desktop_lifetime"]["errors"] or not result["controlled_lifetime_preserved"]:
            raise RuntimeError("Desktop lifetime observation failed or controlled windows changed")
    return report


if __name__ == "__main__":
    if os.name != "nt" or os.environ.get("RUNNER_ENVIRONMENT") != "github-hosted":
        raise SystemExit("Requires isolated hosted Windows runner")
    if len(sys.argv) != 5 or sys.argv[1] != "--child":
        raise SystemExit("Expected --child MODE DIRECTORY INDEX")
    child(sys.argv[2], Path(sys.argv[3]), int(sys.argv[4]))
