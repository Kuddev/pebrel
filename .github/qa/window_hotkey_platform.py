"""Finite Win32/X11 observation for global shortcut acceptance on disposable runners."""
import ctypes
import json
import os
from pathlib import Path
import subprocess
import time


class X11:
    def __init__(self, pid): self.pid = pid
    def command(self, *args):
        return subprocess.run(list(args), capture_output=True, text=True, timeout=10)
    def windows(self):
        found = self.command("xdotool", "search", "--pid", str(self.pid))
        windows = []
        for raw in found.stdout.split():
            info = self.command("xwininfo", "-id", raw).stdout
            if "Width:" not in info: continue
            width = int(info.split("Width:", 1)[1].split()[0])
            height = int(info.split("Height:", 1)[1].split()[0])
            if width > 300 and height > 200:
                windows.append({"id": int(raw), "visible": "Map State: IsViewable" in info,
                                "minimized": "_NET_WM_STATE_HIDDEN" in self.command("xprop", "-id", raw, "_NET_WM_STATE").stdout})
        active = self.command("xdotool", "getactivewindow")
        return {"windows": windows, "active": int(active.stdout.strip()) if active.returncode == 0 else 0}
    def press(self, letter):
        result = self.command("xdotool", "key", "--clearmodifiers", "ctrl+alt+" + (letter if letter.startswith("F") else letter.lower()))
        if result.returncode: raise RuntimeError(result.stderr)
    def activate(self, window): self.command("xdotool", "windowactivate", "--sync", str(window))
    def minimize(self, window): self.command("xdotool", "windowminimize", str(window))
    def close(self, window): self.command("xdotool", "windowclose", str(window))


class Win32:
    def __init__(self, pid):
        from ctypes import wintypes as w
        self.pid, self.w = pid, w
        self.api = ctypes.WinDLL("user32", use_last_error=True)
        self.callback = ctypes.WINFUNCTYPE(w.BOOL, w.HWND, w.LPARAM)
        for name, result, arguments in [
            ("EnumWindows", w.BOOL, [self.callback, w.LPARAM]),
            ("GetWindowThreadProcessId", w.DWORD, [w.HWND, ctypes.POINTER(w.DWORD)]),
            ("IsWindowVisible", w.BOOL, [w.HWND]), ("IsIconic", w.BOOL, [w.HWND]),
            ("GetForegroundWindow", w.HWND, []), ("GetWindowRect", w.BOOL, [w.HWND, ctypes.POINTER(w.RECT)]),
            ("ShowWindow", w.BOOL, [w.HWND, ctypes.c_int]), ("SetForegroundWindow", w.BOOL, [w.HWND]),
            ("PostMessageW", w.BOOL, [w.HWND, w.UINT, w.WPARAM, w.LPARAM]),
            ("keybd_event", None, [w.BYTE, w.BYTE, w.DWORD, ctypes.c_size_t]),
        ]:
            function = getattr(self.api, name); function.restype = result; function.argtypes = arguments
    def windows(self):
        result = []
        @self.callback
        def visit(hwnd, unused):
            owner = self.w.DWORD(); self.api.GetWindowThreadProcessId(hwnd, ctypes.byref(owner))
            rect = self.w.RECT()
            if owner.value == self.pid and self.api.GetWindowRect(hwnd, ctypes.byref(rect)):
                if rect.right - rect.left > 300 and rect.bottom - rect.top > 200:
                    result.append({"id": hwnd, "visible": bool(self.api.IsWindowVisible(hwnd)),
                                   "minimized": bool(self.api.IsIconic(hwnd))})
            return True
        self.api.EnumWindows(visit, 0)
        return {"windows": result, "active": self.api.GetForegroundWindow() or 0}
    def press(self, letter):
        key = 0x78 if letter == "F9" else ord(letter.upper())
        for code in (0x11, 0x12, key): self.api.keybd_event(code, 0, 0, 0); time.sleep(0.035)
        for code in (key, 0x12, 0x11): self.api.keybd_event(code, 0, 2, 0); time.sleep(0.035)
    def activate(self, window): self.api.ShowWindow(window, 9); self.api.SetForegroundWindow(window)
    def minimize(self, window): self.api.ShowWindow(window, 6)
    def close(self, window): self.api.PostMessageW(window, 0x0010, 0, 0)
