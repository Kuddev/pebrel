"""Reproduce the installed shortcut and native taskbar pin on a hosted desktop."""
from __future__ import annotations

import ctypes
from ctypes import wintypes as wt
import os
from pathlib import Path
import subprocess
import time

from windows_taskbar_observe import Guid, PropertyKey, PropVariant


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


def installed_shortcut(executable, project, output):
    import win32com.client
    manifest = Path("scripts/installer.iss").read_text(encoding="utf-8-sig")
    group = next(line.split("=", 1)[1] for line in manifest.splitlines()
                 if line.startswith("DefaultGroupName="))
    assert 'Name: "{group}\\Pebrel"; Filename: "{app}\\pebrel.exe"' in manifest
    path = Path(os.environ["APPDATA"]) / "Microsoft/Windows/Start Menu/Programs" / group / "Pebrel.lnk"
    if path.exists():
        raise RuntimeError("Preserve the pre-existing installed shortcut")
    path.parent.mkdir(parents=True, exist_ok=True)
    arguments = subprocess.list2cmdline(["--gpui", "--working-directory", str(project)])
    write_shortcut(path, executable, arguments, "com.pebrel.terminal", str(executable))
    # An actual installer publishes this registration before the user opens the app.
    folder = win32com.client.Dispatch("Shell.Application").NameSpace("shell:AppsFolder")
    deadline = time.monotonic() + 30
    while time.monotonic() < deadline:
        if any(item.ExtendedProperty("System.AppUserModel.ID") == "com.pebrel.terminal"
               for item in folder.Items()):
            return path, arguments
        time.sleep(.25)
    if os.environ.get("PEBREL_QA_COLD_INSTALLED_PROFILE") == "1":
        import json
        (output / "cold-shortcut-index.json").write_text(json.dumps({
            "registered": False, "wait_seconds": 30, "path": str(path),
            "visible_app_count": folder.Items().Count,
        }), encoding="utf-8")
        return path, arguments
    raise RuntimeError("Installed shortcut was not indexed in AppsFolder")


def pin_product(native, output):
    from PIL import ImageGrab
    from pywinauto import Desktop
    from pywinauto.keyboard import send_keys
    desktop = Desktop(backend="uia")
    bar = desktop.window(handle=native.user.FindWindowW("Shell_TrayWnd", None))
    candidates = [item for item in bar.descendants()
                  if item.element_info.automation_id.removeprefix("Appid: ") == "com.pebrel.terminal"
                  and item.is_visible()]
    if len(candidates) != 1:
        raise RuntimeError("Expected one product taskbar button before pinning")
    candidates[0].click_input(button="right")
    deadline = time.monotonic() + 15
    requested = False
    while time.monotonic() < deadline:
        for window in desktop.windows():
            for item in window.descendants():
                try:
                    name = item.window_text().casefold()
                    if not item.is_visible() or not item.is_enabled():
                        continue
                    if name in ("unpin from taskbar", "unpin this program from taskbar"):
                        send_keys("{ESC}")
                        return {"pinned": True, "new_pin": requested, "verified_menu": name}
                    if name in ("pin to taskbar", "pin this program to taskbar") and not requested:
                        ImageGrab.grab(all_screens=True).save(output / "pin-taskbar-menu.png")
                        item.click_input()
                        requested = True
                        time.sleep(.5)
                        candidates[0].click_input(button="right")
                except (LookupError, RuntimeError):
                    continue
        time.sleep(.1)
    ImageGrab.grab(all_screens=True).save(output / "pin-taskbar-failure.png")
    raise RuntimeError("Native taskbar pin action was not available")


def launch_installed_shortcut(path):
    import win32api
    import win32event
    import win32process
    from win32com.shell import shell, shellcon
    result = shell.ShellExecuteEx(
        fMask=shellcon.SEE_MASK_NOCLOSEPROCESS | 0x100, lpVerb="open",
        lpFile=str(path), nShow=1)
    handle = result["hProcess"]
    class Launched:
        pid = win32process.GetProcessId(handle)
        def poll(self):
            if win32event.WaitForSingleObject(handle, 0) == win32event.WAIT_TIMEOUT:
                return None
            return win32process.GetExitCodeProcess(handle)
    return Launched()
