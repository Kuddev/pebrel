"""Run the product on a disposable hosted desktop with a standard user's Explorer."""
import ctypes
from contextlib import contextmanager
from ctypes import wintypes as wt
import json
import os
from pathlib import Path
import secrets
import subprocess
import sys
import traceback
import uuid

import windows_tray_observe as tray
from windows_standard_user import ProcessInfo, StartupInfo, WindowsTokens


def grant_user(handle, sid, mask):
    import win32security as security
    flag = security.DACL_SECURITY_INFORMATION
    original = security.GetUserObjectSecurity(handle, flag)
    copy = security.GetUserObjectSecurity(handle, flag)
    acl = copy.GetSecurityDescriptorDacl()
    acl.AddAccessAllowedAce(acl.GetAclRevision(), mask, sid)
    copy.SetSecurityDescriptorDacl(True, acl, False)
    security.SetUserObjectSecurity(handle, flag, copy)
    return original


def run_on_desktop(user, password, desktop, arguments, output):
    api = WindowsTokens()
    call = api.security.CreateProcessWithLogonW
    call.argtypes = [wt.LPCWSTR, wt.LPCWSTR, wt.LPCWSTR, wt.DWORD, wt.LPCWSTR,
                     wt.LPWSTR, wt.DWORD, wt.LPVOID, wt.LPCWSTR,
                     ctypes.POINTER(StartupInfo), ctypes.POINTER(ProcessInfo)]
    call.restype = wt.BOOL
    startup = StartupInfo()
    startup.cb, startup.lpDesktop = ctypes.sizeof(startup), "winsta0\\" + desktop
    info = ProcessInfo()
    api.require(call(user, ".", password, 1, arguments[0],
                     ctypes.create_unicode_buffer(subprocess.list2cmdline(arguments)),
                     0x08000000, None, os.getcwd(), ctypes.byref(startup), ctypes.byref(info)))
    try:
        import win32gui
        import win32service
        active = win32service.OpenDesktop(desktop, 0, False, 0x0041)
        for index in range(84):
            if api.kernel.WaitForSingleObject(info.hProcess, 5000) == 0:
                break
            windows = [{"class": win32gui.GetClassName(hwnd), "title": win32gui.GetWindowText(hwnd)}
                       for hwnd in active.EnumDesktopWindows()]
            for hwnd in active.EnumDesktopWindows():
                if win32gui.GetWindowText(hwnd).endswith(" - Application Error"):
                    details = []
                    def record(control, _):
                        if win32gui.GetClassName(control) == "Static":
                            text = ctypes.create_unicode_buffer(512)
                            ctypes.windll.user32.SendMessageW(control, 0x000D, len(text), text)
                            details.append(text.value)
                    win32gui.EnumChildWindows(hwnd, record, None)
                    (output / "desktop-application-error.json").write_text(json.dumps(details), encoding="utf-8")
                    raise RuntimeError("Ordinary desktop application initialization failed")
            with (output / "desktop-startup.jsonl").open("a", encoding="utf-8") as stream:
                stream.write(json.dumps({"seconds": (index + 1) * 5, "pid": info.dwProcessId,
                                         "windows": windows}) + "\n")
        else:
            raise RuntimeError("Ordinary desktop observation timed out")
        exit_code = wt.DWORD()
        api.require(api.kernel.GetExitCodeProcess(info.hProcess, ctypes.byref(exit_code)))
        (output / "desktop-exit.json").write_text(json.dumps({"code": exit_code.value}), encoding="utf-8")
        return exit_code.value
    finally:
        api.kernel.CloseHandle(info.hThread)
        api.kernel.CloseHandle(info.hProcess)


@contextmanager
def hosted_input_desktop(sid):
    import winreg
    import win32security as security
    import win32service as service
    native = tray.Native()
    original_bar = tray.wait_for("original disposable Explorer", lambda: tray.shell_ready(native))
    pid = wt.DWORD()
    native.user.GetWindowThreadProcessId(original_bar, ctypes.byref(pid))
    if not tray.process_elevated(pid.value):
        raise RuntimeError("Expected the original elevated hosted shell")
    desktop = service.OpenDesktop("Default", 0, False, 0x000F01FF)
    initial_acl = grant_user(desktop, sid, 0x000F01FF)
    with winreg.OpenKey(winreg.HKEY_LOCAL_MACHINE,
                        r"SOFTWARE\Microsoft\Windows NT\CurrentVersion\Winlogon", 0,
                        winreg.KEY_QUERY_VALUE | winreg.KEY_SET_VALUE) as key:
        try:
            saved = winreg.QueryValueEx(key, "AutoRestartShell")
        except FileNotFoundError:
            saved = None
        try:
            winreg.SetValueEx(key, "AutoRestartShell", 0, winreg.REG_DWORD, 0)
            subprocess.run(["taskkill", "/PID", str(pid.value), "/F"], check=True, timeout=15)
            tray.wait_for("original shell exits", lambda: not tray.shell_ready(native), 20)
            yield "Default"
        finally:
            security.SetUserObjectSecurity(desktop, security.DACL_SECURITY_INFORMATION, initial_acl)
            if saved is None:
                winreg.DeleteValue(key, "AutoRestartShell")
            else:
                winreg.SetValueEx(key, "AutoRestartShell", 0, saved[1], saved[0])


def launch(executable, output):
    import win32net
    import win32netcon
    import win32security as security
    import win32service as service
    suffix = uuid.uuid4().hex[:8]
    username = "PebrelQA" + suffix
    password = "aA9!" + secrets.token_urlsafe(32)
    win32net.NetUserAdd(None, 1, {
        "name": username, "password": password, "priv": win32netcon.USER_PRIV_USER,
        "flags": win32netcon.UF_SCRIPT | win32netcon.UF_NORMAL_ACCOUNT,
    })
    try:
        sid = security.LookupAccountName(None, username)[0]
        sid_string = security.ConvertSidToStringSid(sid)
        output.mkdir(parents=True, exist_ok=True)
        subprocess.run(["icacls", str(output), "/grant", "*" + sid_string + ":(OI)(CI)M"], check=True)
        shaders = Path(os.environ["USERPROFILE"]) / ".cargo/git/checkouts/zed-beca3faa8907f9ec/4f2c269/crates/gpui_windows/src"
        subprocess.run(["icacls", str(shaders), "/grant", "*" + sid_string + ":(OI)(CI)RX"], check=True)
        station = service.OpenWindowStation("winsta0", False, 0x60000)
        original = grant_user(station, sid, 0x000F037F)
        try:
            with hosted_input_desktop(sid) as desktop_name:
                child_command = [sys.executable, str(Path(__file__).resolve()), "--child",
                                 str(executable), str(output), username]
                batch = output / "observe.cmd"
                batch.write_text(
                    "@echo off\r\n"
                    + "echo %USERNAME% > " + str(output / "desktop-account.txt") + "\r\n"
                    + subprocess.list2cmdline(child_command)
                    + " > " + str(output / "desktop-child.txt") + " 2>&1\r\n"
                    + "exit /b %errorlevel%\r\n", encoding="utf-8")
                command = [os.environ["COMSPEC"], "/d", "/c", str(batch)]
                (output / "desktop-parent.json").write_text(
                    json.dumps({"account": username, "desktop": desktop_name,
                                "executable": sys.executable}), encoding="utf-8")
                return run_on_desktop(username, password, desktop_name, command, output)
        finally:
            security.SetUserObjectSecurity(station, security.DACL_SECURITY_INFORMATION, original)
    finally:
        win32net.NetUserDel(None, username)


def child(executable, output, expected_user):
    try:
        import getpass
        if getpass.getuser().casefold() != expected_user.casefold() or tray.process_elevated(os.getpid()):
            raise RuntimeError("Expected the new standard account on the test desktop")
        os.environ["PEBREL_QA_SHELL_CONTEXT"] = "ordinary"
        os.environ["PEBREL_QA_ICON_DIAGNOSTIC"] = "product-default"
        os.environ["PEBREL_QA_COLD_INSTALLED_PROFILE"] = "1"
        import win32api
        if win32api.GetUserName().casefold() != expected_user.casefold():
            raise RuntimeError("Shell activation must run under the new test account")
        subprocess.run(["powershell.exe", "-NoProfile", "-ExecutionPolicy", "Bypass", "-File",
                        str(Path(__file__).with_name("windows_test_profile_shell.ps1")),
                        str(output / "ordinary-shell-packages.json")], check=True, timeout=130)
        native = tray.Native()
        factory = Path(os.environ["WINDIR"]) / "System32/userinit.exe"
        session_initializer = subprocess.Popen([str(factory)])
        report = {"user": expected_user, "profile": os.environ.get("USERPROFILE"),
                  "initial_shell": tray.shell_ready(native)}
        (output / "ordinary-desktop.json").write_text(json.dumps(report), encoding="utf-8")
        for _ in range(15):
            if tray.shell_ready(native):
                break
            import time
            time.sleep(1)
        explorer = None if tray.shell_ready(native) else subprocess.Popen(
            [str(Path(os.environ["WINDIR"]) / "explorer.exe")])
        bar = tray.wait_for("ordinary account Explorer", lambda: tray.shell_ready(native), 35)
        pid = wt.DWORD()
        native.user.GetWindowThreadProcessId(bar, ctypes.byref(pid))
        report.update(shell=bar, shell_pid=pid.value, shell_elevated=tray.process_elevated(pid.value),
                      initializer_pid=session_initializer.pid,
                      launcher_pid=explorer.pid if explorer else None)
        (output / "ordinary-desktop.json").write_text(json.dumps(report), encoding="utf-8")
        tray.finish_hosted_privacy_screen(output)
        from windows_icon_picker_pixels import choose
        tray.choose_icon_in_settings = choose
        return tray.worker(executable, output)
    except Exception:
        (output / "ordinary-error.txt").write_text(traceback.format_exc(), encoding="utf-8")
        return 1


if __name__ == "__main__":
    if sys.argv[1] == "--child":
        raise SystemExit(child(Path(sys.argv[2]), Path(sys.argv[3]), sys.argv[4]))
    if os.environ.get("RUNNER_ENVIRONMENT") != "github-hosted":
        raise SystemExit("Requires a disposable GitHub-hosted Windows runner")
    raise SystemExit(launch(Path(sys.argv[1]).resolve(), Path(sys.argv[2]).resolve()))
