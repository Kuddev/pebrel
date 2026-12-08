"""Check terminal font size and ConPTY geometry after a real Win32 input chord."""
import ctypes
from ctypes import wintypes as wt
import json
from pathlib import Path
import re
import sys
import tempfile
import time

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
from conformance.harness import ConformanceContext, ResolvedApp

READER = """import json
import msvcrt
import os
from pathlib import Path
import time
end = time.monotonic() + 120
count = 0
previous = None
while time.monotonic() < end:
    if msvcrt.kbhit():
        count += msvcrt.getwch() == chr(15)
    cols, rows = os.get_terminal_size()
    state = {'ctrl_o_count': count, 'columns': cols, 'rows': rows}
    if state != previous:
        Path('next.json').write_text(json.dumps(state))
        try:
            os.replace('next.json', 'observed.json')
            previous = state
        except PermissionError:
            pass
    time.sleep(0.03)
"""


class Desktop:
    def __init__(self, pid):
        self.api = ctypes.WinDLL("user32", use_last_error=True)
        enum_fn = ctypes.WINFUNCTYPE(wt.BOOL, wt.HWND, wt.LPARAM)
        for name, args, result in (
            ("EnumWindows", [enum_fn, wt.LPARAM], wt.BOOL),
            ("GetWindowThreadProcessId", [wt.HWND, ctypes.POINTER(wt.DWORD)], wt.DWORD),
            ("IsWindowVisible", [wt.HWND], wt.BOOL),
            ("GetClientRect", [wt.HWND, ctypes.POINTER(wt.RECT)], wt.BOOL),
            ("ClientToScreen", [wt.HWND, ctypes.POINTER(wt.POINT)], wt.BOOL),
            ("SetForegroundWindow", [wt.HWND], wt.BOOL),
            ("GetForegroundWindow", [], wt.HWND),
            ("SetCursorPos", [ctypes.c_int, ctypes.c_int], wt.BOOL),
            ("keybd_event", [wt.BYTE, wt.BYTE, wt.DWORD, ctypes.c_size_t], None),
            ("mouse_event", [wt.DWORD, wt.DWORD, wt.DWORD, wt.DWORD, ctypes.c_size_t], None),
        ):
            fn = getattr(self.api, name)
            fn.argtypes = args
            fn.restype = result
        self.api.SetProcessDPIAware()
        choices = []

        @enum_fn
        def consider(handle, _):
            owner, rect = wt.DWORD(), wt.RECT()
            self.api.GetWindowThreadProcessId(handle, ctypes.byref(owner))
            if owner.value == pid and self.api.IsWindowVisible(handle):
                self.api.GetClientRect(handle, ctypes.byref(rect))
                if rect.right >= 200 and rect.bottom >= 150:
                    choices.append((rect.right * rect.bottom, handle, rect))
            return True

        self.api.EnumWindows(consider, 0)
        if not choices:
            raise RuntimeError("No visible product window")
        _, self.handle, rect = max(choices, key=lambda item: item[0])
        for _ in range(8):
            self.api.SetForegroundWindow(self.handle)
            if self.api.GetForegroundWindow() == self.handle:
                break
            time.sleep(0.25)
        self.check()
        p = wt.POINT(rect.right * 2 // 3, rect.bottom // 2)
        assert self.api.ClientToScreen(self.handle, ctypes.byref(p))
        assert self.api.SetCursorPos(p.x, p.y)
        self.api.mouse_event(0x02, 0, 0, 0, 0)
        self.api.mouse_event(0x04, 0, 0, 0, 0)
        time.sleep(0.2)

    def check(self):
        if self.api.GetForegroundWindow() != self.handle:
            raise RuntimeError("The isolated Pebrel window did not own the foreground")

    def key(self, vk, scan, up=False):
        self.check()
        self.api.keybd_event(vk, scan, 2 if up else 0, 0)
        time.sleep(0.06)

    def wheel(self, delta):
        self.check()
        self.api.mouse_event(0x0800, 0, 0, delta & 0xffffffff, 0)
        time.sleep(0.12)


def until(sample, accept, message, timeout=10):
    deadline = time.monotonic() + timeout
    last = None
    while time.monotonic() < deadline:
        try:
            last = sample()
            if accept(last):
                return last
        except (FileNotFoundError, PermissionError, json.JSONDecodeError):
            pass
        time.sleep(0.08)
    raise AssertionError(f"{message}: {last!r}")


def verify(ctx, baseline, result):
    ctx.prepare()
    settings = ctx.config_dir / "pebrel_settings.txt"
    with settings.open("a", encoding="utf-8") as out:
        out.write("font_size=15\nctrl_wheel_font_zoom=1\n")
    (ctx.work_dir / "observe_keys.py").write_text(READER, encoding="utf-8")
    ctx.start()
    ctx.refresh_targets()
    shell = ctx.detect_shell()
    ctx.api("window.focus", {"window_id": ctx.window_id, "pane_id": ctx.pane_id})
    prefix = f"& '{sys.executable}'" if shell == "powershell" else f'"{sys.executable}"'
    ctx.prompt(prefix + " -u observe_keys.py")
    def state():
        text = settings.read_text(encoding="utf-8")
        match = re.search(r"^font_size\s*=\s*([0-9.]+)", text, re.M)
        assert match, "Missing persisted font size"
        info = json.loads((ctx.work_dir / "observed.json").read_text())
        return {"font_px": float(match.group(1)), **info}
    before = until(state, lambda item: item["font_px"] == 15 and item["columns"] > 20,
                   "Local ConPTY reader was not ready", 25)
    result["before"] = before
    desktop = Desktop(ctx.snapshot()["process_id"])
    ctrl, letter = (0xa2, 0x1d), (0x4f, 0x18)
    try:
        desktop.key(*ctrl)
        for repeat in (False, True):
            desktop.key(*letter)
            if repeat:
                desktop.key(*letter)
            desktop.key(*letter, up=True)
        after_keys = until(state, lambda item: item["ctrl_o_count"] >= 2,
                           "Repeated Ctrl+O did not reach the real local console")
        result["after_keys"] = after_keys
        assert (after_keys["font_px"], after_keys["columns"], after_keys["rows"]) == (
            before["font_px"], before["columns"], before["rows"])
        for _ in range(11):
            desktop.wheel(-120)
        time.sleep(0.9)
        after_wheel = state()
        result["after_wheel_while_ctrl_held"] = after_wheel
        if baseline:
            assert after_wheel["font_px"] == 4 and after_wheel["columns"] > before["columns"]
        else:
            assert (after_wheel["font_px"], after_wheel["columns"], after_wheel["rows"]) == (
                before["font_px"], before["columns"], before["rows"])
        desktop.key(*ctrl, up=True)
        time.sleep(0.45)
        desktop.key(*ctrl)
        desktop.wheel(120)
        result["fresh_ctrl_wheel"] = until(state, lambda item:
            item["font_px"] == after_wheel["font_px"] + 1 and item["columns"] < after_wheel["columns"],
            "Deliberate zoom after releasing Ctrl failed")
    finally:
        if desktop.api.GetForegroundWindow() == desktop.handle:
            desktop.key(*letter, up=True)
            desktop.key(*ctrl, up=True)


if __name__ == "__main__":
    app = ResolvedApp(sys.argv[1])
    output = Path(sys.argv[2])
    output.parent.mkdir(parents=True, exist_ok=True)
    baseline = sys.argv[3] == "baseline"
    result = {"mode": "baseline" if baseline else "candidate", "passed": False}
    try:
        with tempfile.TemporaryDirectory(prefix="pebrel-keys-") as directory:
            root = Path(directory)
            ctx = ConformanceContext(app, "windows-x86_64", root / "config", root / "work", root / "logs")
            try:
                verify(ctx, baseline, result)
                result["passed"] = True
            finally:
                ctx.stop(force=True)
    finally:
        app.close()
        output.write_text(json.dumps(result, indent=2) + "\n", encoding="utf-8")
        print(json.dumps(result))
