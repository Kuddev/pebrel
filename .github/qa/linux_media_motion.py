"""Exercise the desktop's live motion preference against actual GIF and H.264 pixels."""
import itertools
import json
import os
from pathlib import Path
import subprocess
import sys
import tempfile
import time

from PIL import ImageGrab
from linux_media_pixels import ConformanceContext, ResolvedApp, fixtures, sample, xdotool


def preference(enabled):
    if os.environ.get("MOTION_PROVIDER") == "standard":
        return standard_preference(0 if enabled else 1)
    value = "true" if enabled else "false"
    subprocess.run(["gsettings", "set", "org.gnome.desktop.interface", "enable-animations", value],
                   check=True, timeout=10)
    deadline = time.monotonic() + 8
    while time.monotonic() < deadline:
        cmd = ["gdbus", "call", "--session", "--dest", "org.freedesktop.portal.Desktop",
               "--object-path", "/org/freedesktop/portal/desktop",
               "--method", "org.freedesktop.portal.Settings.Read", "org.gnome.desktop.interface",
               "enable-animations"]
        query = subprocess.run(cmd, capture_output=True, text=True, timeout=15)
        if query.returncode == 0 and value in query.stdout:
            return query.stdout.strip()
        time.sleep(.15)
    raise RuntimeError(f"portal did not publish {value}: {query.stdout} {query.stderr}")


def standard_preference(value):
    call = ["gdbus","call","--session","--dest","org.freedesktop.portal.Desktop",
            "--object-path","/org/freedesktop/portal/desktop","--method"]
    subprocess.run([*call,"org.pebrel.TestMotion.Set",str(value)],check=True,capture_output=True,timeout=10)
    result = subprocess.run([*call,"org.freedesktop.portal.Settings.Read",
                            "org.freedesktop.appearance","reduced-motion"],
                            check=True,capture_output=True,text=True,timeout=10)
    assert f"uint32 {value}" in result.stdout, result.stdout
    return result.stdout.strip()


def capture(display, dest, duration):
    history = []
    deadline = time.monotonic() + duration
    while time.monotonic() < deadline:
        screen = ImageGrab.grab(xdisplay=display)
        color = sample(screen)
        if color is not None:
            if color not in history:
                screen.save(dest.with_name(dest.name + "-" + str(color) + ".png"))
            history.append(color)
        time.sleep(.09)
    return [k for k, group in itertools.groupby(history)]


def main():
    executable,backend,output,expectation = sys.argv[1:]
    report_dir = Path(output).resolve()
    report_dir.mkdir(parents=True, exist_ok=True)
    app = ResolvedApp(Path(executable))
    report = {"backend":backend, "expectation":expectation, "provider":os.environ.get("MOTION_PROVIDER"), "cases":{}, "errors":[]}
    display = os.environ["CAPTURE_DISPLAY"]
    with tempfile.TemporaryDirectory() as tmp:
        root = Path(tmp)
        fixtures(root)
        for kind,filename in (("gif","forever.gif"),("video","loop.mp4")):
            dest = report_dir / kind
            ctx = ConformanceContext(app, "linux", root/kind/"config", root/kind/"work", dest, 40)
            ctx.prepare()
            with (ctx.config_dir/"pebrel_settings.txt").open("a", encoding="utf-8") as f:
                f.write(f"language=en\nbackground_media_kind={kind}\nbackground_image={root/filename}\n"
                        "background_image_opacity=1\nbackground_image_fit=cover\n")
            case = report["cases"][kind] = {}
            try:
                case["startup_portal"] = preference(False)
                ctx.start()
                query = ["search","--onlyvisible","--pid",ctx.snapshot()["process_id"]] if backend=="x11" else ["search","--onlyvisible","--class","weston"]
                ids = xdotool(display,*query).stdout.split()
                xdotool(display,"windowactivate","--sync",ids[-1])
                xdotool(display,"mousemove","700","450","click","1")
                case["at_start"] = capture(display, dest / "startup", 6.6)
                case["enabled_portal"] = preference(True)
                case["running"] = capture(display, dest / "enabled", 4)
                case["disabled_portal"] = preference(False)
                time.sleep(.45)
                case["after_disable"] = capture(display, dest / "disabled", 3)
                assert len(set(case["running"]))>=4, case
                if expectation=="wired":
                    assert case["at_start"]==[0] and len(case["after_disable"])==1, case
                    if os.environ.get("MOTION_PROVIDER")=="standard":
                        case["unknown_portal"] = standard_preference(42)
                        case["unknown_colors"] = capture(display, dest/"unknown", 3.5)
                        assert len(set(case["unknown_colors"]))>=3, case
                else:
                    assert len(set(case["at_start"]))>=6 and len(set(case["after_disable"]))>=3, case
            except Exception as e:
                report["errors"].append(f"{kind}: {e!r}")
            finally:
                ctx.stop(force=True)
            (report_dir/"motion.json").write_text(json.dumps(report,indent=2)+"\n")
    app.close()
    print(json.dumps(report))
    return int(bool(report["errors"]))


if __name__ == "__main__":
    sys.exit(main())
