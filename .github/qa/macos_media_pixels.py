"""Observe the installed macOS product's real wallpaper via WindowServer captures."""

import argparse
from contextlib import contextmanager
import itertools
import json
import math
import os
from pathlib import Path
import platform
import shutil
import signal
import subprocess
import sys
import tempfile
import time

import imageio_ffmpeg
from PIL import Image

sys.path.insert(0, str(Path(__file__).resolve().parents[2] / "scripts"))
from conformance.harness import ConformanceContext, ResolvedApp, RuntimeClient
from conformance.macos_launch import owned_processes


COLORS = [(224, 32, 36), (226, 121, 26), (219, 198, 35), (36, 204, 47),
          (27, 187, 191), (54, 69, 213), (125, 58, 208), (212, 47, 172)]
FRAME_SECS = 0.75


def fixtures(root):
    frames = [Image.new("RGB", (160, 120), c) for c in COLORS]
    for name, kwargs in [("forever.gif", {"loop": 0}), ("once.gif", {})]:
        frames[0].save(root / name, save_all=True, append_images=frames[1:],
                       duration=int(FRAME_SECS * 1000), disposal=2, **kwargs)
    encoder = [imageio_ffmpeg.get_ffmpeg_exe(), "-v", "error", "-y", "-f", "rawvideo",
               "-pixel_format", "rgb24", "-video_size", "160x120", "-framerate", "4",
               "-i", "-", "-c:v", "libx264", "-g", "1", "-bf", "0", "-pix_fmt", "yuv420p", str(root / "loop.mp4")]
    subprocess.run(encoder, input=b"".join(f.tobytes() * 3 for f in frames), check=True)
    frames[0].save(root / "still.png")


@contextmanager
def launch_bundle(ctx):
    # Use LaunchServices just as a user opening the installed bundle would.
    # The native file panel is a separate AppKit service.
    with (ctx.artifact_dir / "private-launch.log").open("wb") as log:
        launch = subprocess.Popen(["/usr/bin/open", "-n", "-W", "-a", str(ctx.app.source),
                                   "--env", f"PEBREL_CONFIG_DIR={ctx.config_dir}",
                                   "--env", f"NEBULA_CONFIG_DIR={ctx.config_dir}",
                                   "--env", "LANG=en_US.UTF-8"], cwd=ctx.work_dir,
                                  stdin=subprocess.DEVNULL, stdout=log, stderr=subprocess.STDOUT)
        try:
            deadline = time.monotonic() + 45
            while time.monotonic() < deadline:
                if ctx.port_file.is_file():
                    try:
                        client = RuntimeClient.from_port_file(ctx.port_file, timeout=2)
                        snap = client.request("runtime.snapshot")["result"]
                        if snap["process_id"] in owned_processes(ctx.app.executable) and snap["windows"]:
                            ctx.client = client
                            ctx.refresh_targets(snap)
                            break
                    except (OSError, ValueError, KeyError, RuntimeError):
                        pass
                if launch.poll() is not None:
                    raise RuntimeError("LaunchServices exited before the product window opened")
                time.sleep(0.1)
            else:
                raise RuntimeError("LaunchServices timed out waiting for the product window")
            yield
        finally:
            if ctx.client and ctx.window_id:
                ctx.best_effort_api("window.close", {"window_id": ctx.window_id})
            for pid, birth in owned_processes(ctx.app.executable).items():
                if owned_processes(ctx.app.executable).get(pid) == birth:
                    os.kill(pid, signal.SIGKILL)
            try:
                launch.wait(timeout=5)
            except subprocess.TimeoutExpired:
                launch.kill()
                launch.wait(timeout=3)


def frame_color(screenshot):
    with Image.open(screenshot) as image:
        w, h = image.size
        area = image.convert("RGB").crop((w * 2 // 5, h * 2 // 5, w * 3 // 4, h * 3 // 4))
        points = list(area.resize((20, 16)).getdata())
    counts = [0] * len(COLORS)
    for pixel in points:
        distances = [math.dist(pixel, expected) for expected in COLORS]
        best = min(range(len(COLORS)), key=distances.__getitem__)
        if distances[best] < 68:
            counts[best] += 1
    best = max(range(len(COLORS)), key=counts.__getitem__)
    return best if counts[best] >= len(points) * 0.6 else None


def control(binary, action, pid, *args):
    result = subprocess.run([str(binary), action, str(pid), *map(str, args)], capture_output=True, text=True,
                            check=True, timeout=16)
    return json.loads(result.stdout)


class Samples:
    def __init__(self, window, destination, pid, utility, region=None):
        self.window = window
        self.pid = pid
        self.utility = utility
        self.destination = destination
        self.snap = destination / "latest.png"
        self.start = time.monotonic()
        self.saved = set()
        self.records = destination / "phases.jsonl"
        self.samples = 0
        self.region = region

    def read(self):
        target = ["-R" + self.region] if self.region else ["-o", "-l", str(self.window)]
        result = subprocess.run(["/usr/sbin/screencapture", "-x", *target, str(self.snap)],
                                capture_output=True, timeout=8)
        if result.returncode or not self.snap.exists():
            raise RuntimeError(f"window capture {self.window} failed: {result.stderr.decode()}")
        color = frame_color(self.snap)
        if color not in self.saved:
            shutil.copy(self.snap, self.destination / f"screen-{color}.png")
            self.saved.add(color)
        row = [round(time.monotonic() - self.start, 3), color]
        self.samples += 1
        entry = {"sample": row}
        if self.samples == 1 or self.samples % 9 == 0:
            entry["window"] = control(self.utility, "window", self.pid)
        with self.records.open("a", encoding="utf-8") as log:
            log.write(json.dumps(entry) + "\n")
        return row

    def sequence(self, seconds):
        ends = time.monotonic() + seconds
        values = []
        while time.monotonic() < ends:
            values.append(self.read())
            time.sleep(0.08)
        return values


def transitions(seq):
    return [color for color, _ in itertools.groupby(row[1] for row in seq) if color is not None]


def minimize_button(capture, bounds):
    with Image.open(capture) as image:
        pixels = image.convert("RGB")
        sx = bounds["Width"] / pixels.width
        sy = bounds["Height"] / pixels.height
        yellow = ((250, 199, 0), (254, 188, 45))
        candidates = [(x, y) for y in range(2, int(45 / sy)) for x in range(2, int(95 / sx))
                      if min(math.dist(pixels.getpixel((x, y)), rgb) for rgb in yellow) < 28]
    if len(candidates) < 12:
        raise AssertionError("native yellow minimize button missing from the sampled title bar")
    return [bounds["X"] + sx * sum(x for x, y in candidates) / len(candidates),
            bounds["Y"] + sy * sum(y for x, y in candidates) / len(candidates)]


def pause_probe(samples, utility, pid, action, method):
    # Start early in a distinct color. A running 6 s loop advances 4-5 colors
    # during the hidden interval. The product's 500 ms visibility monitor
    # permits up to one color of delay before pause and another on return.
    first = samples.read()[1]
    deadline = time.monotonic() + 4
    before = samples.read()
    while (before[1] is None or before[1] == first) and time.monotonic() < deadline:
        before = samples.read()
    assert before[1] is not None and before[1] != first, before
    command = [action, samples.window]
    if action == "minimized":
        window = control(utility, "window", pid)
        command += minimize_button(samples.snap, window["bounds"])
        command += [method]
    native = control(utility, "visibilityCycle", pid, *command)
    if not native.get("accepted"):
        return {"accepted": False, "native": native}
    deadline = time.monotonic() + 2
    after = samples.read()
    while after[1] is None and time.monotonic() < deadline:
        time.sleep(0.05)
        after = samples.read()
    resumed = samples.sequence(2.4)
    shift = (after[1] - before[1]) % len(COLORS) if after[1] is not None else None
    return {"accepted": True, "native": native, "before": before, "after": after, "shift": shift,
            "wall_seconds": round(after[0] - before[0], 3), "resumed": transitions(resumed)}


@contextmanager
def wallpaper_window(app, utility, media, kind, case, output, root):
    destination = output / case
    ctx = ConformanceContext(app, "macos", root / case / "config", root / case / "work", destination)
    ctx.prepare()
    with (ctx.config_dir / "pebrel_settings.txt").open("a", encoding="utf-8") as file:
        file.write(f"language=en\nbackground_media_kind={kind}\nbackground_image={media}\n"
                   "background_image_opacity=1.0\nbackground_image_fit=cover\n"
                   "background_image_cover_chrome=0\n")
    with launch_bundle(ctx):
        pid = ctx.snapshot()["process_id"]
        control(utility, "show", pid)
        window = control(utility, "window", pid)
        yield pid, window, destination


def exercise(app, utility, media, kind, case, duration, output, root, check_pause):
    with wallpaper_window(app, utility, media, kind, case, output, root) as (pid, window, destination):
        samples = Samples(window["id"], destination, pid, utility)
        seq = samples.sequence(duration)
        data = {"kind": kind, "file": media.name, "window": window["id"], "samples": seq,
                "transitions": transitions(seq)}
        if check_pause and len(set(data["transitions"])) >= 4:
            for action, methods in [("hidden", ["hide"]), ("minimized", ["click", "attribute", "ax", "key"])]:
                attempts = []
                for method in methods:
                    try:
                        result = pause_probe(samples, utility, pid, action, method)
                    except Exception as error:
                        result = {"accepted": False, "error": f"{type(error).__name__}: {error}"}
                    attempts.append({"method": method, **result})
                    control(utility, "show", pid)
                    if result["accepted"]:
                        break
                data[action] = {**result, "attempts": attempts}
        return data


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("app", type=Path)
    parser.add_argument("utility", type=Path)
    parser.add_argument("output", type=Path)
    parser.add_argument("--gif", action="store_true")
    args = parser.parse_args()
    out = args.output.resolve()
    out.mkdir(parents=True, exist_ok=True)
    app = ResolvedApp(args.app)
    report = {"os": platform.mac_ver()[0], "arch": platform.machine(),
              "expected_gif": args.gif, "cases": {}, "errors": []}
    with tempfile.TemporaryDirectory(prefix="pebrel-wallpaper-") as temporary:
        root = Path(temporary)
        fixtures(root)
        cases = [("video", "loop.mp4", "video", 19, True),
                 ("static-gif", "forever.gif", "image", 3, False),
                 ("animated-gif", "forever.gif", "gif", 19 if args.gif else 5, args.gif)]
        if args.gif:
            cases += [("finite-gif", "once.gif", "gif", 12, False)]
        for case, name, kind, duration, pause in cases:
            try:
                data = exercise(app, args.utility, root / name, kind, case, duration, out, root, pause)
                report["cases"][case] = data
                seq = data["transitions"]
                if kind == "video" or (args.gif and case == "animated-gif"):
                    assert all(i in seq for i in range(8)) and seq.count(0) >= 2, seq
                    # WindowServer captures on a loaded runner can span an entire frame.
                    # A forward skip is valid only if the actual sample interval allowed it.
                    observed = [(t, c) for t, c in data["samples"] if c is not None]
                    for (t0, c0), (t1, c1) in zip(observed, observed[1:]):
                        assert (c1 - c0) % 8 <= math.ceil((t1 - t0 + 0.25) / FRAME_SECS), (t0, c0, t1, c1)
                    for action in ["hidden", "minimized"]:
                        result = data[action]
                        assert result["accepted"] and result["shift"] in (0, 1, 2), result
                        assert len(set(result["resumed"])) >= 2, result
                elif case == "finite-gif":
                    assert seq == list(range(8)) and all(row[1] == 7 for row in data["samples"][-8:]), seq
                elif kind == "image":
                    assert seq == [0], seq
                else:
                    assert len(set(seq)) <= 1, seq
            except Exception as error:
                report["errors"].append(f"{case}: {type(error).__name__}: {error}")
            (out / "observations.json").write_text(json.dumps(report, indent=2) + "\n", encoding="utf-8")
    app.close()
    print(json.dumps({"os": report["os"], "arch": report["arch"], "errors": report["errors"],
                      "cases": {k: {key: val for key, val in v.items() if key != "samples"}
                                for k, v in report["cases"].items()}}, indent=2))
    return int(bool(report["errors"]))


if __name__ == "__main__":
    sys.exit(main())
