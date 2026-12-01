"""Window and ordinary-user QA helpers from the verified workspace round trip."""
from __future__ import annotations

import ctypes
from ctypes import wintypes as wt
import json
import os
from pathlib import Path
import subprocess
import sys
import time

REPO = Path(__file__).resolve().parents[2]

sys.path.insert(0, str(REPO / 'scripts/conformance'))

from windows_standard_user import WindowsTokens

def write_json(path, value):
    path.parent.mkdir(parents=True, exist_ok=True)
    temporary = path.with_suffix('.tmp')
    temporary.write_text(json.dumps(value, indent=2) + '\n', encoding='utf-8')
    os.replace(temporary, path)

def wait_for(label, test, timeout=25):
    deadline = time.monotonic() + timeout
    while time.monotonic() < deadline:
        value = test()
        if value:
            return value
        time.sleep(.1)
    raise TimeoutError(label)

def records(path):
    if not path.exists():
        return []
    return [json.loads(line) for line in path.read_text(encoding='utf-8').splitlines() if line]

def workspace(path):
    try:
        return json.loads(path.read_text(encoding='utf-8'))
    except (FileNotFoundError, json.JSONDecodeError):
        return None

def current_user_sid():
    api = WindowsTokens()
    token = api.current_token()
    try:
        size = wt.DWORD()
        api.security.GetTokenInformation(token, 1, None, 0, ctypes.byref(size))
        buffer = ctypes.create_string_buffer(size.value)
        api.require(api.security.GetTokenInformation(token, 1, buffer, size, ctypes.byref(size)))
        sid = ctypes.cast(buffer, ctypes.POINTER(wt.LPVOID))[0]
        text = wt.LPWSTR()
        api.require(api.security.ConvertSidToStringSidW(sid, ctypes.byref(text)))
        try:
            user = text.value
        finally:
            api.kernel.LocalFree(ctypes.cast(text, wt.HANDLE))
    finally:
        api.kernel.CloseHandle(token)
    return user

def allow_fixture_user(directory):
    # These newly created synthetic directories are shared by the two actual
    # tokens. Never adjust the product's ProgramData workspace permissions.
    sid = current_user_sid()
    subprocess.run(['icacls', str(directory), '/grant', f'*{sid}:(OI)(CI)F'], check=True, capture_output=True)
    subprocess.run(['icacls', str(directory), '/setintegritylevel', '(OI)(CI)M'], check=True, capture_output=True)

class Windows:
    def __init__(self):
        self.user = ctypes.WinDLL('user32', use_last_error=True)
        self.callback = ctypes.WINFUNCTYPE(wt.BOOL, wt.HWND, wt.LPARAM)
        for name, result, args in [
            ('EnumWindows', wt.BOOL, [self.callback, wt.LPARAM]),
            ('GetWindowThreadProcessId', wt.DWORD, [wt.HWND, ctypes.POINTER(wt.DWORD)]),
            ('IsWindowVisible', wt.BOOL, [wt.HWND]),
            ('GetWindowRect', wt.BOOL, [wt.HWND, ctypes.POINTER(wt.RECT)]),
            ('PostMessageW', wt.BOOL, [wt.HWND, wt.UINT, wt.WPARAM, wt.LPARAM]),
        ]:
            function = getattr(self.user, name)
            function.restype, function.argtypes = result, args

    def window(self, pid):
        found = []
        @self.callback
        def visit(hwnd, _):
            owner = wt.DWORD()
            self.user.GetWindowThreadProcessId(hwnd, ctypes.byref(owner))
            if owner.value == pid and self.user.IsWindowVisible(hwnd):
                rectangle = wt.RECT()
                self.user.GetWindowRect(hwnd, ctypes.byref(rectangle))
                area = (rectangle.right - rectangle.left) * (rectangle.bottom - rectangle.top)
                if area > 10000:
                    found.append((area, hwnd))
            return True
        self.user.EnumWindows(visit, 0)
        return max(found)[1] if found else None

    def close(self, process, report, output):
        from pywinauto import Desktop
        hwnd = wait_for('visible product window', lambda: self.window(process.pid))
        if not self.user.PostMessageW(hwnd, 0x0010, 0, 0):  # actual WM_CLOSE path
            raise ctypes.WinError(ctypes.get_last_error())
        deadline = time.monotonic() + 20
        observed = []
        confirmed = False
        while time.monotonic() < deadline:
            if process.poll() is not None:
                return
            time.sleep(.25)
            if process.poll() is not None:
                return
            try:
                window = Desktop(backend='uia').window(handle=hwnd)
                buttons = window.descendants(control_type='Button')
                observed = [button.window_text() for button in buttons]
                force = [button for button in buttons if button.window_text() in ('Force close', '强制关闭')]
                if force and not confirmed:
                    image = output.with_name(output.stem + '-close-confirmation.png')
                    window.capture_as_image().save(image)
                    report.setdefault('close_confirmations', []).append({'label': force[0].window_text(), 'image': image.name, 'buttons': observed})
                    force[0].invoke()
                    confirmed = True
            except Exception as error:
                report['last_close_observer_error'] = f'{type(error).__name__}: {error}'
        report['close_buttons_at_timeout'] = observed
        try:
            image = output.with_name(output.stem + '-close-timeout.png')
            Desktop(backend='uia').window(handle=hwnd).capture_as_image().save(image)
            report['close_timeout_image'] = image.name
        except Exception as error:
            report['close_timeout_capture_error'] = f'{type(error).__name__}: {error}'
        raise TimeoutError('product did not finish native close/confirmation within20s')
