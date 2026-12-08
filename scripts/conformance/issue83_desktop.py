"""Submit only the initial parent request through the real Windows keyboard."""
import ctypes
from ctypes import wintypes as wt
import time


def submit_parent_request(process_id, text):
    api = ctypes.WinDLL('user32', use_last_error=True)
    callback_type = ctypes.WINFUNCTYPE(wt.BOOL, wt.HWND, wt.LPARAM)
    for name, arguments, result in (
        ('EnumWindows', [callback_type, wt.LPARAM], wt.BOOL),
        ('GetWindowThreadProcessId', [wt.HWND, ctypes.POINTER(wt.DWORD)], wt.DWORD),
        ('IsWindowVisible', [wt.HWND], wt.BOOL),
        ('GetClientRect', [wt.HWND, ctypes.POINTER(wt.RECT)], wt.BOOL),
        ('ClientToScreen', [wt.HWND, ctypes.POINTER(wt.POINT)], wt.BOOL),
        ('SetCursorPos', [ctypes.c_int, ctypes.c_int], wt.BOOL),
        ('mouse_event', [wt.DWORD, wt.DWORD, wt.DWORD, wt.DWORD, ctypes.c_size_t], None),
        ('SetForegroundWindow', [wt.HWND], wt.BOOL),
        ('GetForegroundWindow', [], wt.HWND),
    ):
        function = getattr(api, name)
        function.argtypes, function.restype = arguments, result
    choices = []
    @callback_type
    def consider(handle, _):
        owner, bounds = wt.DWORD(), wt.RECT()
        api.GetWindowThreadProcessId(handle, ctypes.byref(owner))
        if owner.value == process_id and api.IsWindowVisible(handle):
            api.GetClientRect(handle, ctypes.byref(bounds))
            if bounds.right >= 200 and bounds.bottom >= 150:
                choices.append((bounds.right * bounds.bottom, handle))
        return True
    api.EnumWindows(consider, 0)
    if not choices:
        raise RuntimeError('The parent terminal has no visible product window')
    handle = max(choices, key=lambda item:item[0])[1]
    for _ in range(8):
        api.SetForegroundWindow(handle)
        if api.GetForegroundWindow() == handle:
            break
        time.sleep(0.2)
    if api.GetForegroundWindow() != handle:
        raise RuntimeError('The parent product window does not own the foreground')
    bounds = wt.RECT()
    if not api.GetClientRect(handle, ctypes.byref(bounds)):
        raise ctypes.WinError(ctypes.get_last_error())
    point = wt.POINT(bounds.right * 2 // 3, bounds.bottom // 2)
    if not api.ClientToScreen(handle, ctypes.byref(point)) or not api.SetCursorPos(point.x, point.y):
        raise ctypes.WinError(ctypes.get_last_error())
    api.mouse_event(0x02, 0, 0, 0, 0)
    api.mouse_event(0x04, 0, 0, 0, 0)
    time.sleep(0.2)
    class Key(ctypes.Structure):
        _fields_ = [('vk',wt.WORD),('scan',wt.WORD),('flags',wt.DWORD),
                    ('time',wt.DWORD),('extra',ctypes.c_size_t)]
    class Mouse(ctypes.Structure):
        _fields_ = [('x',wt.LONG),('y',wt.LONG),('data',wt.DWORD),('flags',wt.DWORD),
                    ('time',wt.DWORD),('extra',ctypes.c_size_t)]
    class Payload(ctypes.Union):
        _fields_ = [('key',Key),('mouse',Mouse)]
    class Input(ctypes.Structure):
        _fields_ = [('type',wt.DWORD),('payload',Payload)]
    api.SendInput.argtypes = [wt.UINT, ctypes.POINTER(Input), ctypes.c_int]
    api.SendInput.restype = wt.UINT
    def send(vk, scan, flags):
        event = Input(type=1, payload=Payload(key=Key(vk,scan,flags,0,0)))
        if api.GetForegroundWindow() != handle:
            raise RuntimeError('The parent terminal lost the foreground')
        if api.SendInput(1, ctypes.byref(event), ctypes.sizeof(Input)) != 1:
            raise ctypes.WinError(ctypes.get_last_error())
    for index in range(0,len(text.encode('utf-16-le')),2):
        code = int.from_bytes(text.encode('utf-16-le')[index:index+2],'little')
        send(0,code,4)
        send(0,code,6)
        time.sleep(0.015)
    send(0x0d,0x1c,0)
    send(0x0d,0x1c,2)
