"""Observe independent window lifetimes during disposable Shell icon experiments."""
from __future__ import annotations

import ctypes
from ctypes import wintypes as wt
import threading
import time


def group_order(buttons, identities):
    """Require each controlled AppID exactly once, in its actual left-to-right order."""
    found = []
    for button in sorted(buttons, key=lambda item: (item["rect"][1], item["rect"][0])):
        identity = button["automation_id"].removeprefix("Appid: ")
        if identity in identities:
            found.append(identity)
    if len(found) != len(identities) or set(found) != set(identities):
        raise RuntimeError(f"Controlled taskbar groups missing or duplicated: {found}")
    return found


def common_order_preserved(before, after):
    """Allow unrelated groups to open/close, but reject reordering surviving groups."""
    def ids(buttons):
        candidates = [item["automation_id"] for item in sorted(
            buttons, key=lambda item: (item["rect"][1], item["rect"][0]))]
        return [identity for identity in candidates if identity and candidates.count(identity) == 1]
    left, right = ids(before), ids(after)
    common = set(left) & set(right)
    return [item for item in left if item in common] == [item for item in right if item in common]


def controlled_windows_preserved(initial, snapshot):
    current = {item["hwnd"]: item for item in snapshot["windows"]}
    return (initial["foreground"] == snapshot["foreground"] and all(
        window["visible"] and window["valid"] and window["hwnd"] in current
        and all(current[window["hwnd"]][key] == window[key] for key in ("pid", "valid", "rect"))
        for window in initial["windows"]))


class DesktopLifetime:
    """Sample visible HWNDs and keep process handles to distinguish actual exits.

    Only the hosted QA desktop is inspected. No process arguments, environment or
    credentials are read. Handles stay open until the experiment ends, preventing
    a reused PID from being mistaken for the same observed process.
    """
    def __init__(self, native):
        self.native = native
        self.kernel = ctypes.WinDLL("kernel32", use_last_error=True)
        self.kernel.OpenProcess.argtypes = [wt.DWORD, wt.BOOL, wt.DWORD]
        self.kernel.OpenProcess.restype = wt.HANDLE
        self.kernel.GetExitCodeProcess.argtypes = [wt.HANDLE, ctypes.POINTER(wt.DWORD)]
        self.kernel.GetExitCodeProcess.restype = wt.BOOL
        self.kernel.CloseHandle.argtypes, self.kernel.CloseHandle.restype = [wt.HANDLE], wt.BOOL
        native.user.GetWindowRect.argtypes = [wt.HWND, ctypes.POINTER(wt.RECT)]
        native.user.GetWindowRect.restype = wt.BOOL
        self.handles = {}
        self.started = time.monotonic()
        self.ready = threading.Event()
        self.stopping = threading.Event()
        self.thread = threading.Thread(target=self._observe, name="qa-desktop-lifetime", daemon=True)
        self.report = {"interval_seconds": 0.1, "changes": [], "errors": []}

    def _snapshot(self):
        windows = []
        @self.native.callback
        def visit(hwnd, _):
            if not self.native.user.IsWindowVisible(hwnd):
                return True
            pid, rect = wt.DWORD(), wt.RECT()
            self.native.user.GetWindowThreadProcessId(hwnd, ctypes.byref(pid))
            name = ctypes.create_unicode_buffer(128)
            self.native.user.GetClassNameW(hwnd, name, len(name))
            valid = bool(self.native.user.GetWindowRect(hwnd, ctypes.byref(rect)))
            windows.append({"hwnd": hwnd, "pid": pid.value, "class": name.value,
                "valid": valid, "rect": [rect.left, rect.top, rect.right, rect.bottom]})
            return True
        if not self.native.user.EnumWindows(visit, 0):
            raise ctypes.WinError(ctypes.get_last_error())
        processes = []
        for pid in sorted({item["pid"] for item in windows} | self.handles.keys()):
            if pid not in self.handles:
                handle = self.kernel.OpenProcess(0x1000, False, pid)
                self.handles[pid] = (handle, 0 if handle else ctypes.get_last_error())
            handle, error = self.handles[pid]
            code = wt.DWORD()
            ok = bool(handle and self.kernel.GetExitCodeProcess(handle, ctypes.byref(code)))
            processes.append({"pid": pid, "exit_code": code.value if ok else None,
                              "open_error": error})
        return {"foreground": self.native.user.GetForegroundWindow(),
                "windows": sorted(windows, key=lambda item: item["hwnd"]), "processes": processes}

    def _observe(self):
        previous = None
        try:
            while not self.stopping.is_set():
                snapshot = self._snapshot()
                if snapshot != previous:
                    self.report["changes"].append({"seconds": time.monotonic() - self.started,
                                                   **snapshot})
                    previous = snapshot
                    self.ready.set()
                self.stopping.wait(0.1)
        except Exception as error:
            self.report["errors"].append(f"{type(error).__name__}: {error}")

    def start(self):
        self.thread.start()
        if not self.ready.wait(timeout=5):
            raise RuntimeError("Desktop lifetime observer did not capture its baseline")

    def seconds(self):
        return time.monotonic() - self.started

    def finish(self):
        self.stopping.set()
        self.thread.join(timeout=5)
        if self.thread.is_alive():
            raise RuntimeError("Desktop lifetime observer did not stop")
        for handle, _ in self.handles.values():
            if handle:
                self.kernel.CloseHandle(handle)
        return self.report
