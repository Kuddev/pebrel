"""Observe real desktop visibility and a synthetic running shell using only native APIs."""
import argparse
import json
import os
from pathlib import Path
import subprocess
import sys
import time
from window_hotkey_platform import X11, Win32


def poll(callback, predicate, label, timeout=20):
    end = time.monotonic() + timeout
    last = None
    while time.monotonic() < end:
        last = callback()
        if predicate(last): return last
        time.sleep(0.1)
    raise RuntimeError(f"{label}: {last}")


def change(settings, value):
    lines = [row for row in settings.read_text().splitlines() if not row.startswith("window_toggle_hotkey=")]
    lines.append("window_toggle_hotkey=" + value)
    settings.write_text("\n".join(lines) + "\n", encoding="utf-8")


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("app", type=Path); parser.add_argument("output", type=Path)
    args = parser.parse_args()
    args.app = args.app.resolve(); args.output = args.output.resolve()
    args.output.mkdir(parents=True, exist_ok=True)
    config = args.output / "config"; config.mkdir()
    work = args.output / "work"; work.mkdir()
    beat = args.output / "heartbeat.txt"
    settings = config / "pebrel_settings.txt"
    settings.write_text("keep_session=0\ntray=0\nrestore_session=0\nresume_ai=0\nfetch=0\nai_hooks=0\n"
                        "auto_check_updates=0\nquick_terminal_mode=existing\nquick_terminal_hotkey=Ctrl+Alt+Q\n"
                        "window_toggle_hotkey=Ctrl+Alt+P\n", encoding="utf-8")
    env = os.environ.copy(); env.update(PEBREL_CONFIG_DIR=str(config), NEBULA_CONFIG_DIR=str(config))
    if os.name == "nt":
        script = args.output / "heartbeat.ps1"
        script.write_text("while ($true) { [IO.File]::AppendAllText($args[0], 'tick`n'); Start-Sleep -Milliseconds 500 }", encoding="utf-8")
        command = ["powershell.exe", "-NoLogo", "-NoProfile", "-ExecutionPolicy", "Bypass", "-File", str(script), str(beat)]
    else:
        command = ["/bin/sh", "-c", 'while :; do date +%s >> "$1"; sleep 1; done', "heartbeat", str(beat)]
    report = {"checks": [], "errors": [], "observations": {}}
    if os.name != "nt":
        from x11_hotkey_reference import observe
        report["nativeReference"] = observe(lambda: X11(0).press("p"))
    else:
        reference = Win32(0)
        report["nativeReference"] = reference.reference()
        report["availableBeforeLaunch"] = {key: reference.available(key) for key in ("P", "Q", "O")}
        # These synthetic fixtures are created by an elevated runner, but the product
        # deliberately uses its ordinary user token. Grant only this disposable tree.
        sid = subprocess.check_output(["powershell.exe", "-NoProfile", "-Command", "[System.Security.Principal.WindowsIdentity]::GetCurrent().User.Value"], text=True).strip()
        access = subprocess.run(["icacls", str(args.output), "/grant", f"*{sid}:(OI)(CI)F", "/T", "/Q"], capture_output=True, text=True, timeout=15)
        assert access.returncode == 0, access.stdout + access.stderr
        report["fixtureAcl"] = "current synthetic runner user granted write access"
    with (args.output / "launch.log").open("wb") as log:
        arguments = [str(args.app), "--working-directory", str(work), "-e", *command]
        if os.name == "nt":
            request = args.output / "launch-request.json"
            started = args.output / "launch-started.json"
            request.write_text(json.dumps({"arguments": arguments}), encoding="utf-8")
            wrapper = subprocess.Popen([sys.executable, "scripts/conformance/windows_standard_user.py",
                                        str(Path(__file__).with_name("window_hotkey_launch.py")), str(request), str(started)],
                                       env=env, stdout=log, stderr=log)
            product = poll(lambda: json.loads(started.read_text()) if started.exists() else {}, bool, "ordinary product launch")
            class Product:
                pid = product["pid"]
                def poll(self): return wrapper.poll()
                def wait(self, timeout): return wrapper.wait(timeout=timeout)
                def terminate(self): subprocess.run(["taskkill", "/PID", str(self.pid), "/T", "/F"], capture_output=True)
            process = Product()
        else:
            process = subprocess.Popen(arguments, env=env, stdout=log, stderr=log)
        native = Win32(process.pid) if os.name == "nt" else X11(process.pid)
        window = None
        focus_observer = None
        try:
            first = poll(native.windows, lambda d: bool([w for w in d["windows"] if w["visible"]]), "product window")
            window = next(w["id"] for w in first["windows"] if w["visible"])
            report.update(productPID=process.pid, productWindowID=window)
            def item(data): return next((w for w in data["windows"] if w["id"] == window), None)
            def hidden(data): return process.poll() is None and bool(item(data)) and not item(data)["visible"]
            def focused(data): return bool(item(data)) and item(data)["visible"] and not item(data)["minimized"] and data["active"] == window
            native.activate(window); poll(native.windows, focused, "initial focus")
            poll(lambda: beat.stat().st_size if beat.exists() else 0, bool, "shell heartbeat")
            time.sleep(2.5)
            if os.name != "nt":
                from x11_hotkey_reference import FocusEvents
                focus_observer = FocusEvents(window)
                report["observations"]["beforePress"] = native.windows()
            report["observations"]["firstKey"] = native.press("P")
            if focus_observer:
                time.sleep(0.1)
                report["observations"]["focusEvents"] = focus_observer.read()
                report["observations"]["afterPress"] = native.windows()
            report["observations"]["hidden"] = poll(native.windows, hidden, "hide by system hotkey")
            before = beat.stat().st_size; time.sleep(1.3); assert beat.stat().st_size > before
            report["checks"].append("hidden-window-keeps-shell")
            report["observations"]["secondKey"] = native.press("P")
            report["observations"]["secondPress"] = native.windows()
            report["observations"]["shown"] = poll(native.windows, focused, "same window restored")
            report["checks"].append("same-window-hide-show")
            native.minimize(window); poll(native.windows, lambda d: bool(item(d)) and item(d)["minimized"], "native minimize")
            native.press("P"); poll(native.windows, focused, "restore minimized window")
            report["checks"].append("restore-minimized")
            native.press("P"); poll(native.windows, hidden, "hide before second action")
            native.press("Q"); poll(native.windows, focused, "quick key independently recalls")
            report["checks"].append("independent-global-actions")
            for _ in range(4): native.press("P"); time.sleep(0.12)
            poll(native.windows, focused, "rapid toggles settled"); time.sleep(0.75); assert focused(native.windows())
            report["checks"].append("rapid-repeat")
            native.press("P"); poll(native.windows, hidden, "hidden before new key")
            change(settings, "Ctrl+Alt+O"); poll(native.windows, focused, "edit reveals hidden window", timeout=6)
            report["observations"]["afterRebindRevealed"] = native.windows()
            if os.name == "nt":
                report["oldKeyReleased"] = native.available("P")
                report["newKeyOwned"] = not native.available("O")["available"]
            native.press("P"); time.sleep(0.6)
            report["observations"]["afterOldKey"] = native.windows()
            assert focused(native.windows()), "old P changed the window after hot change"
            native.press("O"); poll(native.windows, hidden, "new key hides")
            native.press("O"); poll(native.windows, focused, "new key shows")
            report["checks"].append("live-rebind")
            native.press("O"); poll(native.windows, hidden, "hidden before disable")
            change(settings, ""); poll(native.windows, focused, "disable reveals hidden window", timeout=6)
            native.press("O"); time.sleep(0.6); assert focused(native.windows())
            report["checks"].append("disabled-key-released")
        except Exception as error:
            import traceback
            report["errors"].append(str(error)); report["failureTraceback"] = traceback.format_exc()
            report["observations"]["failure"] = native.windows()
        finally:
            if focus_observer:
                report["observations"]["laterFocusEvents"] = focus_observer.read()
                focus_observer.close()
            if window: native.close(window)
            try: process.wait(timeout=8)
            except subprocess.TimeoutExpired: process.terminate(); process.wait(timeout=5)
    report["settings"] = {key: value for key, value in (row.split("=", 1) for row in settings.read_text().splitlines() if "=" in row)
                          if key in ("window_toggle_hotkey", "quick_terminal_hotkey", "quick_terminal_mode")}
    report["launchDiagnostic"] = (args.output / "launch.log").read_text(errors="replace")[-3000:]
    (args.output / "visibility.json").write_text(json.dumps(report, indent=2) + "\n", encoding="utf-8")
    print(json.dumps({"checks": report["checks"], "errors": report["errors"]}))
    return int(bool(report["errors"]))


if __name__ == "__main__": raise SystemExit(main())
