"""Read desktop pixels from the isolated X server hosting Pebrel or nested Weston."""
import argparse
import itertools
import json
import math
import os
from pathlib import Path
import subprocess
import sys
import tempfile
import time

from PIL import Image, ImageGrab

sys.path.insert(0, str(Path(__file__).resolve().parents[2] / "scripts"))
from conformance.harness import ConformanceContext, ResolvedApp

COLORS = [(224,32,36), (226,121,26), (219,198,35), (36,204,47),
          (27,187,191), (54,69,213), (125,58,208), (212,47,172)]


def fixtures(root):
    frames = [Image.new("RGB", (160,120), c) for c in COLORS]
    for name, options in [("forever.gif", {"loop": 0}), ("once.gif", {})]:
        frames[0].save(root / name, save_all=True, append_images=frames[1:],
                       disposal=2, duration=750, **options)
    subprocess.run(["ffmpeg","-loglevel","error","-y","-f","rawvideo","-pixel_format","rgb24",
                    "-video_size","160x120","-framerate","4","-i","-","-c:v","libx264",
                    "-pix_fmt","yuv420p", str(root / "loop.mp4")],
                   input=b"".join(f.tobytes()*3 for f in frames), check=True)


def sample(screen):
    w, h = screen.size
    grid = screen.convert("RGB").crop((w*2//5,h*2//5,w*3//4,h*3//4)).resize((24,16))
    counts = [0] * len(COLORS)
    for color in grid.getdata():
        d = [math.dist(color, c) for c in COLORS]
        best = min(range(len(d)), key=d.__getitem__)
        if d[best] < 67:
            counts[best] += 1
    best = max(range(len(counts)), key=counts.__getitem__)
    return best if counts[best] >= 0.6 * 384 else None


def xdotool(display, *args, check=True):
    return subprocess.run(["xdotool", *map(str,args)], env={**os.environ, "DISPLAY":display},
                          text=True, capture_output=True, check=check, timeout=8)


def case(app, root, report, display, backend, name, filename, kind, duration, opacity=1):
    dest = report / name
    ctx = ConformanceContext(app, "linux", root/name/"config", root/name/"work", dest, 40)
    ctx.prepare()
    with (ctx.config_dir/"pebrel_settings.txt").open("a", encoding="utf-8") as file:
        file.write(f"language=en\nbackground_media_kind={kind}\nbackground_image={root/filename}\n"
                   f"background_image_opacity={opacity}\nbackground_image_fit=cover\n"
                   "background_image_cover_chrome=0\n")
    try:
        ctx.start()
        pid = ctx.snapshot()["process_id"]
        searched = (xdotool(display, "search", "--onlyvisible", "--pid", pid, check=False)
                    if backend == "x11" else
                    xdotool(display, "search", "--onlyvisible", "--class", "weston", check=False))
        ids = searched.stdout.split()
        if ids:
            xdotool(display,"windowactivate","--sync",ids[-1],check=False)
        # Give the desktop app an actual pointer/keyboard enter even without preceding input.
        xdotool(display,"mousemove","700","450","click","1")
        current = []
        seen = set()
        start = time.monotonic()
        while time.monotonic() - start < duration:
            screen = ImageGrab.grab(xdisplay=display)
            color = sample(screen)
            if color not in seen:
                screen.save(dest/f"screen-{color}.png")
                seen.add(color)
            current.append([round(time.monotonic()-start,2),color])
            time.sleep(0.10)
        transitions = [k for k,g in itertools.groupby(c for t,c in current if c is not None)]
        result = {"transitions":transitions, "samples":current, "pid":pid, "window_ids":ids}
        if name in ("animated-gif", "video") and len(set(transitions)) >= 4:
            assert ids, "test desktop has no product window"
            deadline = time.monotonic()+2
            last = current[-1][1]
            before = last
            while (before is None or before == last) and time.monotonic()<deadline:
                before = sample(ImageGrab.grab(xdisplay=display))
                time.sleep(.04)
            assert before is not None and before != last, (last,before)
            xdotool(display,"windowminimize","--sync",ids[-1])
            time.sleep(3.15)
            xdotool(display,"windowmap",ids[-1])
            xdotool(display,"windowactivate","--sync",ids[-1])
            xdotool(display,"mousemove","700","450","click","1")
            last_samples = []
            until = time.monotonic()+2.4
            while time.monotonic()<until:
                color = sample(ImageGrab.grab(xdisplay=display))
                if color is not None:
                    last_samples.append(color)
                time.sleep(.07)
            resumed = [k for k,g in itertools.groupby(last_samples)]
            result["minimize"] = {"before":before,"resumed":resumed}
            assert len(set(resumed)) >= 2 and (resumed[0]-before)%8 in (0,1,2), result["minimize"]
        return result
    finally:
        ctx.stop(force=True)


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("app", type=Path)
    parser.add_argument("backend", choices=["x11","wayland"])
    parser.add_argument("output", type=Path)
    parser.add_argument("--gif", action="store_true")
    parser.add_argument("--video", action="store_true")
    parser.add_argument("--only-video", action="store_true")
    args = parser.parse_args()
    app = ResolvedApp(args.app)
    out = args.output.resolve()
    out.mkdir(parents=True,exist_ok=True)
    report = {"backend":args.backend,"expected_gif":args.gif,"cases":{},"errors":[]}
    with tempfile.TemporaryDirectory() as d:
        root = Path(d)
        fixtures(root)
        cases = [("static-gif","forever.gif","image",3,1),
                 ("animated-gif","forever.gif","gif",13 if args.gif else 5,1),
                 ("video","loop.mp4","video",13 if args.video else 5,1)]
        if args.gif:
            cases.extend([("finite-gif","once.gif","gif",11,1),("opacity-zero","forever.gif","gif",2,0)])
        if args.only_video:
            cases = [c for c in cases if c[0] == "video"]
        for name,file,kind,duration,opacity in cases:
            try:
                result = case(app,root,out,os.environ["CAPTURE_DISPLAY"],args.backend,name,
                              file,kind,duration,opacity)
                report["cases"][name] = result
                seq = result["transitions"]
                if name == "static-gif":
                    assert seq == [0], seq
                elif (name == "animated-gif" and args.gif) or (name == "video" and args.video):
                    assert set(seq)==set(range(8)) and seq.count(0)>=2, seq
                    assert all(b==(a+1)%8 for a,b in zip(seq,seq[1:])), seq
                elif name == "finite-gif":
                    assert seq == list(range(8)) and all(v==7 for _,v in result["samples"][-8:]), seq
                else:
                    assert not seq, seq
            except Exception as exc:
                report["errors"].append(f"{name}: {type(exc).__name__}: {exc}")
            (out/"observations.json").write_text(json.dumps(report,indent=2)+"\n",encoding="utf-8")
    app.close()
    print(json.dumps({"backend":args.backend, "errors":report["errors"],
                      "frames":{k:r["transitions"] for k,r in report["cases"].items()}}, indent=2))
    return bool(report["errors"])

if __name__ == "__main__":
    sys.exit(main())
