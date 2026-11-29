"""Measure transparent GIF playback, cold restarts, decode feedback and normal window closure."""

import argparse
import json
import math
from pathlib import Path
import shutil
import subprocess
import tempfile
import time

from PIL import Image, ImageStat

from macos_media_motion import motion_setting
from macos_media_pixels import ConformanceContext, ResolvedApp, control, launch_bundle, owned_processes

CUES = [(224, 32, 36), (54, 69, 213)]


def transparency_fixtures(root):
    frames = []
    for index in (1, 2):
        frame = Image.new("P", (160, 120), 0)
        frame.putpalette([0, 0, 0, *CUES[0], *CUES[1]] + [0] * (256 * 3 - 9))
        frame.paste(index, (80, 0, 160, 120))
        frames.append(frame)
    frames[0].save(root / "halves.gif", save_all=True, append_images=frames[1:],
                   duration=700, loop=0, transparency=0, disposal=2, optimize=False)
    still = Image.new("RGBA", frames[0].size, (0, 0, 0, 0))
    still.paste((*CUES[0], 255), (80, 0, 160, 120))
    still.save(root / "halves.png")


def patches(image):
    width, height = image.size
    def patch(x):
        box = (int(width * (x - 0.018)), int(height * 0.56),
               int(width * (x + 0.018)), int(height * 0.61))
        return ImageStat.Stat(image.convert("RGB").crop(box)).median
    return patch(0.39), patch(0.77)


def foreground_ready(ctx):
    ctx.prompt("printf '%s%s\\n' PEBREL_ MEDIA_OK")
    deadline = time.monotonic() + 7
    while time.monotonic() < deadline:
        if any(line.strip() == "PEBREL_MEDIA_OK" for line in ctx.read()["text"].splitlines()):
            return True
        time.sleep(0.15)
    return False


def observe_window(ctx, utility, out, *, invalid):
    out.mkdir(parents=True, exist_ok=True)
    result = {"regions": [], "feedback": [], "errors": []}
    with launch_bundle(ctx):
        pid = ctx.snapshot()["process_id"]
        control(utility, "show", pid)
        window = control(utility, "window", pid)
        window_id = window["id"]
        result.update(pid=pid, window=window_id)
        until = time.monotonic() + (5.0 if invalid else 7.5)
        screenshot = out / "latest.png"
        saved = set()
        while time.monotonic() < until:
            subprocess.run(["/usr/sbin/screencapture", "-x", "-o", "-l", str(window_id), str(screenshot)],
                           check=True, capture_output=True, timeout=7)
            with Image.open(screenshot) as captured:
                left, right = patches(captured)
            distances = [math.dist(right, color) for color in CUES]
            cue = min(range(len(CUES)), key=distances.__getitem__) if min(distances) < 65 else None
            result["regions"].append({"left": left, "right": right, "cue": cue})
            if cue not in saved:
                shutil.copy(screenshot, out / f"sample-{cue}.png")
                saved.add(cue)
            if invalid and not result["feedback"]:
                labels = control(utility, "ocr", pid, screenshot)
                words = " ".join(label["text"] for label in labels).lower()
                fragments = ("could not be loaded", "choose another gif", "could not play",
                             "choose another video", "check the file format")
                result["feedback"] = [fragment for fragment in fragments if fragment in words]
                if result["feedback"]:
                    shutil.copy(screenshot, out / "sample-feedback.png")
            time.sleep(0.12)
        result["shellAcceptedInput"] = foreground_ready(ctx)
        if not result["shellAcceptedInput"]:
            result["errors"].append("the shell did not execute the test command")
        ctx.best_effort_api("window.close", {"window_id": ctx.window_id})
        deadline = time.monotonic() + 9
        while pid in owned_processes(ctx.app.executable) and time.monotonic() < deadline:
            time.sleep(0.1)
        result["normalExit"] = pid not in owned_processes(ctx.app.executable)
        if not result["normalExit"]:
            result["errors"].append("closing the last window did not exit before forced cleanup")
    return result


def setup(app, root, out, name, kind, media):
    ctx = ConformanceContext(app, "macos", root / name / "config", root / name / "work", out)
    ctx.prepare()
    settings = ctx.config_dir / "pebrel_settings.txt"
    with settings.open("a", encoding="utf-8") as f:
        f.write(f"language=en-US\nbackground_media_kind={kind}\nbackground_image={media}\n"
                "background_image_fit=cover\nbackground_image_opacity=1\nbackground_image_cover_chrome=0\n")
    return ctx


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("app", type=Path)
    parser.add_argument("utility", type=Path)
    parser.add_argument("output", type=Path)
    args = parser.parse_args()
    args.output.mkdir(parents=True, exist_ok=True)
    app = ResolvedApp(args.app)
    report = {"cases": {}, "errors": []}
    try:
        with tempfile.TemporaryDirectory() as temporary, motion_setting(args.utility, False) as system:
            report["system"] = system
            if system["appKitReducedMotion"]:
                raise ValueError("the system did not enable playback")
            root = Path(temporary)
            transparency_fixtures(root)
            for suffix in ("gif", "mp4"):
                (root / f"invalid.{suffix}").write_text("This file contains plain text.\n", encoding="utf-8")
            cases = (("reference", "image", "halves.png", False),
                     ("transparent", "gif", "halves.gif", True),
                     ("invalid-gif", "gif", "invalid.gif", False),
                     ("invalid-video", "video", "invalid.mp4", False))
            for name, kind, filename, restart in cases:
                ctx = setup(app, root, args.output / name, name, kind, root / filename)
                for label in [name, name + "-restart"] if restart else [name]:
                    try:
                        observed = observe_window(ctx, args.utility, args.output / label, invalid=name.startswith("invalid-"))
                        report["cases"][label] = observed
                        report["errors"].extend(f"{label}: {message}" for message in observed["errors"])
                        if name.startswith("invalid-") and (not observed["feedback"] or any(
                                region["cue"] is not None for region in observed["regions"])):
                            report["errors"].append(f"{label}: expected a visible load error and ordinary wallpaper")
                    except Exception as error:
                        report["errors"].append(f"{label}: {error}")
            reference = [r for r in report["cases"]["reference"]["regions"] if r["cue"] == 0]
            if len(reference) < 3:
                raise ValueError("the PNG control did not show its opaque half")
            base = reference[-1]["left"]
            for name in ("transparent", "transparent-restart"):
                valid = [r for r in report["cases"][name]["regions"] if r["cue"] is not None]
                sequence = [r["cue"] for r in valid]
                changes = sum(a != b for a, b in zip(sequence, sequence[1:]))
                if (changes < 3 or len(valid) < 4
                        or any(math.dist(r["left"], base) > 22 for r in valid)):
                    report["errors"].append(f"{name}: opaque frames or transparent pixels differed from control")
            if report["cases"]["transparent"]["pid"] == report["cases"]["transparent-restart"]["pid"]:
                report["errors"].append("the saved media preference was not checked across a new process")
    except Exception as error:
        report["errors"].append(str(error))
    finally:
        app.close()
        (args.output / "resources.json").write_text(json.dumps(report, indent=2) + "\n", encoding="utf-8")
    print(json.dumps({"cases": list(report["cases"]), "errors": report["errors"]}))
    return int(bool(report["errors"]))


if __name__ == "__main__":
    raise SystemExit(main())
