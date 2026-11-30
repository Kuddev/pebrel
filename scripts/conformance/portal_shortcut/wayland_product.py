#!/usr/bin/env python3
"""Exercise the actual Wayland product with a private, deterministic portal service."""
from pathlib import Path
import json
import os
import re
import subprocess
import sys
import time

APP = str(Path(sys.argv[1]).resolve())
OUT = Path(sys.argv[2]).resolve()
OUT.mkdir(parents=True, exist_ok=True)
children = []
report = {"checks": [], "errors": [], "scope": "actual Wayland application with synthetic portal approvals and tokens"}


def wait(check, description, seconds=15):
    deadline = time.monotonic() + seconds
    while time.monotonic() < deadline:
        if check():
            return
        time.sleep(.05)
    raise AssertionError(description)


def control(method, *args):
    return subprocess.run(["gdbus", "call", "--session", "--dest", "org.freedesktop.portal.Desktop", "--object-path", "/org/freedesktop/portal/desktop", "--method", "org.pebrel.PortalProbe." + method, *args], capture_output=True, text=True, timeout=10, check=True).stdout


def protocol():
    return (OUT / "application.log").read_text(errors="replace")


def heartbeat():
    path = OUT / "heartbeat"
    return len(path.read_text().splitlines()) if path.exists() else 0


def start(command, log, env=None):
    stream = (OUT / log).open("w")
    process = subprocess.Popen(command, stdout=stream, stderr=subprocess.STDOUT, env=env)
    children.append(process)
    return process


try:
    runtime = OUT / "runtime"
    runtime.mkdir(mode=0o700)
    os.environ["XDG_RUNTIME_DIR"] = str(runtime)
    start(["openbox"], "openbox.log")
    if os.environ.get("SHORTCUT_COMPOSITOR") == "mutter":
        compositor = start(["mutter", "--nested", "--wayland", "--no-x11", "--wayland-display=pebrel-wayland"], "compositor.log")
        report["compositor"] = "mutter"
    else:
        compositor = start(["weston", "--backend=x11-backend.so", "--use-pixman", "--no-config", "--shell=desktop-shell.so", "--socket=pebrel-wayland", "--width=1100", "--height=780", "--idle-time=0"], "compositor.log")
        report["compositor"] = "weston"
    wait(lambda: (runtime / "pebrel-wayland").is_socket(), "Wayland compositor did not start")
    provider = start(["/usr/bin/python3", str(Path(__file__).with_name("provider.py")), str(OUT / "portal.jsonl")], "provider.log")
    wait(lambda: (OUT / "portal.jsonl").exists(), "isolated portal did not start")
    config = OUT / "config"
    config.mkdir()
    settings = config / "pebrel_settings.txt"
    settings.write_text("window_toggle_hotkey=ctrl+alt+p\nquick_terminal_hotkey=ctrl+alt+q\nquick_terminal_mode=existing\nrestore_session=0\nresume_ai=0\nai_hooks=0\nlanguage=en-US\nfont_family=DejaVu Sans Mono\nfont_family_cjk=DejaVu Sans Mono\n")
    env = os.environ.copy()
    env.pop("DISPLAY", None)
    env.update({"WAYLAND_DISPLAY": "pebrel-wayland", "WAYLAND_DEBUG": "client", "PEBREL_CONFIG_DIR": str(config), "NEBULA_CONFIG_DIR": str(config), "PEBREL_HEARTBEAT": str(OUT / "heartbeat"), "LIBGL_ALWAYS_SOFTWARE": "1"})
    application = start([APP, "--working-directory", str(OUT), "-e", "/bin/sh", "-c", 'while :; do printf "tick\\n" >> "$PEBREL_HEARTBEAT"; sleep .2; done'], "application.log", env)
    report["pid"] = application.pid
    wait(lambda: heartbeat() >= 3, "terminal heartbeat did not start", 40)
    wait(lambda: "uint32 2" in control("CountSessions"), "both portal sessions were not bound")
    wait(lambda: "get_toplevel" in protocol(), "ordinary Wayland surface did not appear")
    time.sleep(.5)
    initial = protocol()
    surfaces = re.findall(r"get_toplevel\(new id xdg_toplevel[#@](\d+)\)", initial)
    report["toplevelsBefore"] = surfaces
    if len(surfaces) != 1:
        raise AssertionError(f"expected one ordinary toplevel, found {surfaces}")
    before_minimize = initial.count("set_minimized()")
    control("Pulse", "window-toggle", "qa-hide-token")
    wait(lambda: protocol().count("set_minimized()") == before_minimize + 1, "global window action did not reach native Wayland minimization")
    before = heartbeat()
    time.sleep(.5)
    assert heartbeat() > before, "terminal stopped while shortcut-hidden"
    report["checks"].append("portal-dispatch-minimizes-same-window-and-keeps-shell")
    activation_supported = '"xdg_activation_v1"' in initial
    report["compositorActivationProtocol"] = activation_supported
    control("Pulse", "window-toggle", "qa-show-token")
    if activation_supported:
        wait(lambda: re.search(r'activate\("qa-show-token", wl_surface[#@]\d+\)', protocol()), "recall did not forward its portal activation token")
        report["checks"].append("recall-forwards-token-without-new-window")
    else:
        report["activationStatus"] = "not exercised: compositor does not advertise xdg_activation_v1"
        time.sleep(.3)
    assert re.findall(r"get_toplevel\(new id xdg_toplevel[#@](\d+)\)", protocol()) == surfaces
    control("Pulse", "quick-terminal", "qa-quick-token")
    if activation_supported:
        wait(lambda: re.search(r'activate\("qa-quick-token", wl_surface[#@]\d+\)', protocol()), "quick action did not receive its own portal token")
        report["checks"].append("quick-existing-has-independent-session-and-token")
    else:
        time.sleep(.3)
    assert re.findall(r"get_toplevel\(new id xdg_toplevel[#@](\d+)\)", protocol()) == surfaces
    # Both changes must remain pending until each distinct action is acknowledged.
    settings.write_text(settings.read_text().replace("ctrl+alt+p", "ctrl+alt+k").replace("ctrl+alt+q", "ctrl+alt+j"))
    def both_rebound():
        events = [json.loads(line) for line in (OUT / "portal.jsonl").read_text().splitlines()]
        return any(event.get("action") == "quick-terminal" and event.get("trigger") == "CTRL+ALT+J" for event in events) and any(event.get("action") == "window-toggle" and event.get("trigger") == "CTRL+ALT+K" for event in events)
    if os.environ.get("SHORTCUT_EXPECT_OLD_REBIND") == "1":
        time.sleep(6)
        assert not both_rebound(), "old rebind defect did not reproduce"
        report["knownFailure"] = "old product applies only one of two external shortcut edits"
    else:
        wait(both_rebound, "editing both shortcut settings acknowledged only one action", 8)
        report["checks"].append("two-external-key-edits-both-reach-portal")
    report["heartbeatLines"] = heartbeat()
    report["applicationAlive"] = application.poll() is None
    assert report["applicationAlive"]
except Exception as error:
    report["errors"].append(str(error))
finally:
    try:
        subprocess.run(["import", "-window", "root", str(OUT / "desktop.png")], check=True, timeout=10)
    except Exception as capture_error:
        report["screenshotError"] = str(capture_error)
    for process in reversed(children):
        process.terminate()
        try:
            process.wait(timeout=5)
        except subprocess.TimeoutExpired:
            process.kill()
            process.wait(timeout=5)
    (OUT / "result.json").write_text(json.dumps(report, indent=2))
    print(json.dumps(report, indent=2))
sys.exit(bool(report["errors"]))
