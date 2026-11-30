"""Send system-level hotkeys and observe the same live terminal without Runtime access."""
import argparse
import json
import os
from pathlib import Path
import signal
import subprocess
import time
from macos_window_hotkey_baseline import call, poll, CTRL_ALT
Q = 12
CMD_ALT = (1 << 20) | (1 << 19)

P = 35
O = 31


def edit(path, key, value):
    lines = path.read_text(encoding="utf-8").splitlines()
    lines = [line for line in lines if not line.startswith(key + "=")]
    lines.append(key + "=" + value)
    temporary = path.with_suffix(".tmp")
    temporary.write_text("\n".join(lines) + "\n", encoding="utf-8")
    os.replace(temporary, path)


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("app", type=Path)
    parser.add_argument("utility", type=Path)
    parser.add_argument("output", type=Path)
    args = parser.parse_args()
    args.output.mkdir(parents=True, exist_ok=True)
    config = args.output / "config"; config.mkdir()
    work = args.output / "work"; work.mkdir()
    beat = args.output / "heartbeat.txt"
    settings = config / "pebrel_settings.txt"
    settings.write_text("keep_session=0\nrestore_session=0\nresume_ai=0\ntray=0\nfetch=0\nai_hooks=0\n"
                        "auto_check_updates=0\nquick_terminal_mode=existing\nquick_terminal_hotkey=Ctrl+Alt+Q\n"
                        "language=en-US\nwindow_toggle_hotkey=\n", encoding="utf-8")
    heartbeat = 'while :; do date +%s >> "$1"; sleep 1; done'
    launch_args = ["/usr/bin/open", "-n", "-W", "-a", str(args.app),
                   "--env", f"PEBREL_CONFIG_DIR={config}", "--env", f"NEBULA_CONFIG_DIR={config}",
                   "--env", "LANG=en_US.UTF-8", "--args", "--working-directory", str(work),
                   "-e", "/bin/sh", "-c", heartbeat, "heartbeat", str(beat)]
    report = {"checks": [], "observations": {}, "errors": []}
    reference_path = args.output / "quick-key-reference.json"
    reference = subprocess.Popen([str(args.utility), "reference", str(reference_path), str(Q)])
    try:
        poll(lambda: json.loads(reference_path.read_text()) if reference_path.exists() else [], bool, "independent Q registration")
        call(args.utility, "key", args.app, Q, CTRL_ALT)
        report["quickNativeReference"] = poll(lambda: json.loads(reference_path.read_text()),
                                            lambda rows: any(row["event"] == "pressed" for row in rows), "independent Q delivery")
    except Exception as error:
        report["quickNativeReferenceError"] = str(error)
    finally:
        reference.terminate(); reference.wait(timeout=5)
    with (args.output / "launch.log").open("wb") as log:
        launch = subprocess.Popen(launch_args, stdout=log, stderr=log)
        state = lambda: call(args.utility, "state", args.app)
        try:
            first = poll(state, lambda d: len([w for w in d["windows"] if w["onscreen"]]) == 1, "first product window")
            window_id = next(w["id"] for w in first["windows"] if w["onscreen"])
            pid = first["applications"][0]["pid"]
            report.update(productWindowID=window_id, productPID=pid)
            poll(lambda: beat.stat().st_size if beat.exists() else 0, lambda n: n > 0, "live shell heartbeat")
            def window(data):
                return next((w for w in data["windows"] if w["id"] == window_id), None)
            def visible(data):
                w = window(data)
                return bool(w and w["onscreen"])
            def hidden(data):
                return any(a["pid"] == pid for a in data["applications"]) and not visible(data)
            def focused(data):
                return visible(data) and data["frontmostPID"] == pid
            def press(code):
                return call(args.utility, "key", args.app, code, CTRL_ALT)
            time.sleep(2.5)
            call(args.utility, "key", args.app, 43, 1 << 20)  # Command-comma opens Settings.
            def inspect(stage):
                snapshot = state()
                current = window(snapshot)
                if not current or not current["onscreen"]: raise RuntimeError("settings lost its product window")
                image = args.output / f"settings-{stage}.png"
                subprocess.run(["screencapture", "-x", "-o", "-l", str(window_id), str(image)], check=True)
                labels = call(args.utility, "ocr", args.app, image)
                report["observations"][f"labels-{stage}"] = labels
                return current["bounds"], labels
            def pick(stage, wanted):
                end = time.monotonic() + 8
                while time.monotonic() < end:
                    box, labels = inspect(stage)
                    choices = [row for row in labels if wanted in row["text"].lower()]
                    if choices:
                        row = min(choices, key=lambda row: len(row["text"]))
                        call(args.utility, "click", args.app, box["X"] + row["x"] * box["Width"],
                             box["Y"] + row["y"] * box["Height"])
                        time.sleep(0.5)
                        return
                    time.sleep(0.25)
                raise RuntimeError(f"native settings label {wanted!r} was not found")
            pick("navigation", "key bindings")
            pick("window-row", "hide pebrel")
            press(P)
            poll(lambda: settings.read_text(), lambda text: "window_toggle_hotkey=ctrl+alt+p" in text.lower(),
                 "actual settings capture saved the new shortcut", timeout=8)
            _, labels = inspect("saved")
            assert any("saved and active" in row["text"].lower() for row in labels), labels
            report["checks"].append("real-settings-capture-save-feedback")
            for label, code, expected in (("same-registered", P, "saved and active"),
                                          ("other-global", Q, "already assigned")):
                pick(label + "-capture", "hide pebrel")
                inspect(label + "-recording")
                press(code)
                time.sleep(0.75)
                if not visible(state()):
                    report["errors"].append(label + ": native key hid Settings while recording")
                    press(P); poll(state, focused, "recover Settings after registered capture")
                else:
                    _, capture_labels = inspect(label + "-result")
                    if not any(expected in row["text"].lower() for row in capture_labels):
                        report["errors"].append(label + ": no native recording result feedback")
                    else:
                        report["checks"].append(label + "-capture-feedback")
            pick("cancel-capture", "hide pebrel")
            inspect("cancel-recording")
            saved_before_cancel = settings.read_bytes()
            call(args.utility, "key", args.app, 53, 0)
            time.sleep(0.25)
            inspect("cancel-result")
            assert settings.read_bytes() == saved_before_cancel, "cancelling recording changed saved settings"
            report["checks"].append("cancel-recording-keeps-settings-page-and-binding")
            pick("command-capture", "hide pebrel")
            inspect("command-recording")
            call(args.utility, "key", args.app, P, CMD_ALT)
            poll(lambda: settings.read_text().lower(), lambda text: any(line.startswith("window_toggle_hotkey=") and "win" in line and "alt" in line for line in text.splitlines()), "Command-Option recording was saved")
            _, command_labels = inspect("command-saved")
            assert any("saved and active" in row["text"].lower() for row in command_labels), command_labels
            pick("return-command", "back to workspace")
            call(args.utility, "key", args.app, P, CMD_ALT)
            poll(state, hidden, "recorded Command-Option key hides")
            call(args.utility, "key", args.app, P, CMD_ALT)
            poll(state, focused, "recorded Command-Option key recalls")
            report["checks"].append("command-option-recording-and-native-dispatch")
            call(args.utility, "key", args.app, 43, 1 << 20)
            pick("reopen-navigation", "key bindings")
            pick("restore-control-capture", "hide pebrel")
            press(P)
            poll(lambda: settings.read_text().lower(), lambda text: "window_toggle_hotkey=ctrl+alt+p" in text, "restore control binding through Settings")
            inspect("restored-control")
            pick("return", "back to workspace")
            press(P)
            report["observations"]["hidden"] = poll(state, hidden, "window-toggle hid the existing window")
            before = beat.stat().st_size
            time.sleep(1.3)
            assert beat.stat().st_size > before
            report["checks"].append("hidden-window-retains-running-shell")
            press(P)
            report["observations"]["shown"] = poll(state, focused, "window-toggle restored and focused the same window")
            report["checks"].append("same-window-hide-show")
            call(args.utility, "deactivate", args.app)
            poll(state, lambda d: d["frontmostPID"] != pid, "other app gained focus")
            press(P)
            poll(state, focused, "visible background window was recalled")
            report["checks"].append("background-window-recall")
            press(P); poll(state, hidden, "hidden before independent quick key")
            press(Q)
            try:
                poll(state, focused, "quick-terminal key remains independently dispatched")
                report["checks"].append("both-global-actions-dispatched")
            except Exception as error:
                report["errors"].append(str(error))
                report["observations"]["quickRecallFailure"] = state()
                press(P)
                poll(state, focused, "primary toggle restores after quick-key failure")
            call(args.utility, "minimize", args.app)
            minimized = poll(state, lambda d: any(any(a["minimized"]) for a in d["applications"]), "native minimized state")
            report["observations"]["minimized"] = minimized
            press(P)
            report["observations"]["restoredMinimized"] = poll(state, lambda d: focused(d) and not any(any(a["minimized"]) for a in d["applications"]), "global key restores minimized window")
            report["checks"].append("minimized-window-restored")
            for _ in range(4): press(P); time.sleep(0.12)
            report["observations"]["rapid"] = poll(state, focused, "even rapid toggle count restores focus")
            time.sleep(0.8); assert focused(state())
            report["checks"].append("rapid-toggle-no-late-event")
            press(P); poll(state, hidden, "hidden before live rebind")
            edit(settings, "window_toggle_hotkey", "Ctrl+Alt+O")
            poll(state, focused, "changing hidden binding reveals the window", timeout=6)
            press(P); time.sleep(0.65); assert focused(state())
            press(O); poll(state, hidden, "new global binding hides")
            press(O); poll(state, focused, "new global binding restores")
            report["checks"].append("live-rebind-reveals-and-releases-old-key")
            press(O); poll(state, hidden, "hidden before disabling")
            edit(settings, "window_toggle_hotkey", "")
            poll(state, focused, "disabling reveals hidden window", timeout=6)
            press(O); time.sleep(0.65); assert focused(state())
            report["checks"].append("disable-reveals-and-unregisters")
            assert state()["applications"][0]["pid"] == pid
            subprocess.run(["screencapture", "-x", str(args.output / "candidate.png")], check=True)
        except Exception as error:
            import traceback
            report["errors"].append(str(error))
            report["failureTraceback"] = traceback.format_exc()
            report["observations"]["failure"] = state()
            subprocess.run(["screencapture", "-x", str(args.output / "failure.png")], check=False)
        finally:
            call(args.utility, "terminate", args.app)
            try: launch.wait(timeout=6)
            except subprocess.TimeoutExpired:
                for app in state()["applications"]: os.kill(app["pid"], signal.SIGTERM)
                launch.kill(); launch.wait(timeout=3)
    (args.output / "candidate.json").write_text(json.dumps(report, indent=2) + "\n", encoding="utf-8")
    print(json.dumps({"checks": report["checks"], "errors": report["errors"]}))
    return int(bool(report["errors"]))


if __name__ == "__main__":
    raise SystemExit(main())
