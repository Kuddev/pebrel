"""Run the wallpaper probe on a temporary interactive desktop and restore the original."""
import ctypes
from ctypes import wintypes as wt
import os
from pathlib import Path
import subprocess
import sys

sys.path.insert(0, str(Path(__file__).resolve().parents[2] / "scripts"))
from conformance.windows_standard_user import ProcessInfo, StartupInfo


def require(value):
    if not value:
        raise ctypes.WinError(ctypes.get_last_error())
    return value


def run(arguments):
    user = ctypes.WinDLL("user32", use_last_error=True)
    kernel = ctypes.WinDLL("kernel32", use_last_error=True)
    signatures = [
        (user, "OpenInputDesktop", wt.HANDLE, [wt.DWORD, wt.BOOL, wt.DWORD]),
        (user, "CreateDesktopW", wt.HANDLE, [wt.LPCWSTR, wt.LPCWSTR, wt.LPVOID,
                                             wt.DWORD, wt.DWORD, wt.LPVOID]),
        (user, "SwitchDesktop", wt.BOOL, [wt.HANDLE]),
        (user, "CloseDesktop", wt.BOOL, [wt.HANDLE]),
        (kernel, "CreateProcessW", wt.BOOL, [wt.LPCWSTR, wt.LPWSTR, wt.LPVOID, wt.LPVOID,
                                             wt.BOOL, wt.DWORD, wt.LPVOID, wt.LPCWSTR,
                                             ctypes.POINTER(StartupInfo), ctypes.POINTER(ProcessInfo)]),
        (kernel, "GetStdHandle", wt.HANDLE, [wt.DWORD]),
        (kernel, "WaitForSingleObject", wt.DWORD, [wt.HANDLE, wt.DWORD]),
        (kernel, "GetExitCodeProcess", wt.BOOL, [wt.HANDLE, ctypes.POINTER(wt.DWORD)]),
        (kernel, "CloseHandle", wt.BOOL, [wt.HANDLE]),
    ]
    for library, name, result, argtypes in signatures:
        function = getattr(library, name)
        function.restype, function.argtypes = result, argtypes

    original = require(user.OpenInputDesktop(0, False, 0x0100))  # DESKTOP_SWITCHDESKTOP
    name = f"PebrelWallpaper{os.getpid()}"
    desktop = None
    switched = False
    try:
        desktop = require(user.CreateDesktopW(name, None, None, 0, 0x01FF, None))
        require(user.SwitchDesktop(desktop))
        switched = True
        startup = StartupInfo()
        startup.cb, startup.dwFlags = ctypes.sizeof(startup), 0x100
        startup.lpDesktop = name
        startup.hStdInput = kernel.GetStdHandle(-10)
        startup.hStdOutput = kernel.GetStdHandle(-11)
        startup.hStdError = kernel.GetStdHandle(-12)
        command = ctypes.create_unicode_buffer(subprocess.list2cmdline([sys.executable, *arguments]))
        process = ProcessInfo()
        require(kernel.CreateProcessW(sys.executable, command, None, None, True, 0, None,
                                      os.getcwd(), ctypes.byref(startup), ctypes.byref(process)))
        try:
            print(f"Wallpaper probe on {name}, pid={process.dwProcessId}", flush=True)
            if kernel.WaitForSingleObject(process.hProcess, 0xFFFFFFFF) != 0:
                raise ctypes.WinError(ctypes.get_last_error())
            code = wt.DWORD()
            require(kernel.GetExitCodeProcess(process.hProcess, ctypes.byref(code)))
            return code.value
        finally:
            kernel.CloseHandle(process.hThread)
            kernel.CloseHandle(process.hProcess)
    finally:
        try:
            if switched:
                require(user.SwitchDesktop(original))
                print("Restored the runner input desktop", flush=True)
        finally:
            if desktop:
                user.CloseDesktop(desktop)
            user.CloseDesktop(original)


if __name__ == "__main__":
    sys.exit(run(sys.argv[1:]))
