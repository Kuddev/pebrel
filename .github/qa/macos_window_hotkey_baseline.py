"""Exercise the existing global shortcut with synthetic tasks and native window identity."""
import argparse
import json
import os
from pathlib import Path
import signal
import subprocess
import time

CTRL_ALT = (1 << 18) | (1 << 19)
F9 = 35
F10 = 109


def call(utility, action, app, *arguments):
    result = subprocess.run([str(utility), action, str(app), *map(str, arguments)], capture_output=True,
                            text=True, check=True, timeout=10)
    return json.loads(result.stdout)


def poll(callback, predicate, label, timeout=15):
    end = time.monotonic() + timeout
    last = None
    while time.monotonic() < end:
        last = callback()
        if predicate(last):
            return last
        time.sleep(0.15)
    raise RuntimeError(f"{label}: {last}")


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("app", type=Path)
    parser.add_argument("utility", type=Path)
    parser.add_argument("output", type=Path)
    args = parser.parse_args()
    args.output.mkdir(parents=True, exist_ok=True)
    config = args.output / "config"
    config.mkdir()
    work = args.output / "work"
    work.mkdir()
    beat = args.output / "heartbeat.txt"
    (config / "pebrel_settings.txt").write_text(
        "keep_session=0\nrestore_session=0\nresume_ai=0\ntray=0\nfetch=0\nai_hooks=0\n"
        "auto_check_updates=0\nquick_terminal_mode=existing\nquick_terminal_hotkey=Ctrl+Alt+P\n",
        encoding="utf-8")
    heartbeat = 'while :; do date +%s >> "$1"; sleep 1; done'
    command = ["/usr/bin/open", "-n", "-W", "-a", str(args.app),
               "--env", f"PEBREL_CONFIG_DIR={config}", "--env", f"NEBULA_CONFIG_DIR={config}",
               "--env", "LANG=en_US.UTF-8", "--args", "--working-directory", str(work),
               "-e", "/bin/sh", "-c", heartbeat, "heartbeat", str(beat)]
    report = {"errors": []}
    reference_file = args.output / "native-reference.json"
    reference = subprocess.Popen([str(args.utility), "reference", str(reference_file)])
    try:
        registered = poll(lambda: json.loads(reference_file.read_text()) if reference_file.exists() else [],
                          lambda rows: bool(rows), "independent native hotkey registration")
        assert registered[0]["status"] == 0, registered
        call(args.utility, "key", args.app, F9, CTRL_ALT)
        report["nativeReference"] = poll(lambda: json.loads(reference_file.read_text()),
                                        lambda rows: any(r["event"] == "pressed" for r in rows),
                                        "independent Carbon hotkey received the system press")
    except Exception as error:
        report["referenceError"] = str(error)
    finally:
        reference.terminate()
        reference.wait(timeout=5)
    with (args.output / "launch.log").open("wb") as log:
        launch = subprocess.Popen(command, stdout=log, stderr=log)
        try:
            state = lambda: call(args.utility, "state", args.app)
            first = poll(state, lambda d: len([w for w in d["windows"] if w["onscreen"]]) == 1, "first window")
            report["first"] = first
            window_id = next(w["id"] for w in first["windows"] if w["onscreen"])
            report["productWindowID"] = window_id
            poll(lambda: beat.stat().st_size if beat.exists() else 0, lambda n: n > 0, "background heartbeat")
            time.sleep(2.5)
            call(args.utility, "deactivate", args.app)
            report["background"] = poll(state, lambda d: not any(a["active"] for a in d["applications"]), "focus left")
            report["firstKey"] = call(args.utility, "key", args.app, F9, CTRL_ALT)
            focused = poll(state, lambda d: any(a["active"] for a in d["applications"]), "registered global key recalled the window")
            report["recalled"] = focused
            assert any(w["id"] == window_id and w["onscreen"] for w in focused["windows"])
            report["secondKey"] = call(args.utility, "key", args.app, F9, CTRL_ALT)
            time.sleep(0.75)
            report["secondPress"] = state()
            assert any(w["id"] == window_id and w["onscreen"] for w in report["secondPress"]["windows"]), "baseline unexpectedly toggles visibility"
            # Baseline confirms the old Existing action recalls but does not hide.
            before = beat.stat().st_size
            time.sleep(1.3)
            report["heartbeatContinued"] = beat.stat().st_size > before
            assert report["heartbeatContinued"]
            subprocess.run(["screencapture", "-x", str(args.output / "baseline.png")], check=True)
        except Exception as error:
            report["errors"].append(str(error))
        finally:
            call(args.utility, "terminate", args.app)
            try:
                launch.wait(timeout=5)
            except subprocess.TimeoutExpired:
                for app in call(args.utility, "state", args.app)["applications"]:
                    os.kill(app["pid"], signal.SIGTERM)
                launch.kill()
                launch.wait(timeout=3)
    (args.output / "baseline.json").write_text(json.dumps(report, indent=2) + "\n", encoding="utf-8")
    print(json.dumps({"errors": report["errors"]}))
    return int(bool(report["errors"]))


if __name__ == "__main__":
    raise SystemExit(main())
