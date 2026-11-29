"""Drive the real GPUI appearance selector and GTK portal in either Linux desktop."""
import csv
import io
import itertools
import json
import os
from pathlib import Path
import re
import subprocess
import sys
import tempfile
import time

from PIL import ImageChops, ImageFilter, ImageGrab, ImageOps
from linux_media_pixels import ConformanceContext, ResolvedApp, fixtures, sample, xdotool


def norm(s):
    return re.sub(r"[^a-z0-9]", "", s.lower())


class UI:
    def __init__(self, display, out):
        self.display = display
        self.out = out
        self.history = []

    def key(self, *keys):
        xdotool(self.display, "key", "--clearmodifiers", *keys)
        time.sleep(.4)

    def click(self, x, y, count=1):
        xdotool(self.display,"mousemove",round(x),round(y),"click","--repeat",count,"--delay",65,"1")
        time.sleep(.45)

    def inspect(self, stage, native=False):
        image = ImageGrab.grab(xdisplay=self.display).convert("RGB")
        self.w,self.h = image.size
        image.save(self.out / (stage+".png"))
        scaled=ImageOps.grayscale(image).resize((self.w*2,self.h*2))
        if not native:
            local_background = scaled.filter(ImageFilter.BoxBlur(15))
            scaled = ImageChops.subtract(scaled, local_background).point(lambda d: 0 if d > 22 else 255)
        buf=io.BytesIO()
        scaled.save(buf,format="PNG")
        proc=subprocess.run(["tesseract","stdin","stdout","-l","eng","--psm","11","tsv"],input=buf.getvalue(),capture_output=True,check=True,timeout=15)
        lines={}
        for item in csv.DictReader(io.StringIO(proc.stdout.decode()),delimiter="\t"):
            if item["level"]!="5" or not item["text"].strip():
                continue
            key=tuple(item[k] for k in ("block_num","par_num","line_num"))
            x,y,w,h=[int(item[k])/2 for k in ("left","top","width","height")]
            lines.setdefault(key,[]).append((item["text"],x,y,w,h))
        words=[]
        for row in lines.values():
            for i in range(len(row)):
                for j in range(i,min(i+4,len(row))):
                    part=row[i:j+1]
                    l=min(t[1] for t in part); r=max(t[1]+t[3] for t in part)
                    t=min(v[2] for v in part); b=max(v[2]+v[4] for v in part)
                    words.append((" ".join(v[0] for v in part), (l+r)/2,(b+t)/2))
        self.history.append({"stage":stage,"labels":[" ".join(v[0] for v in row) for row in lines.values()]})
        return words

    def pick(self,stage,label,low=0,high=1,native=False,count=1):
        for attempt in range(3):
            words=self.inspect(stage, native=native)
            options=[entry for entry in words if norm(entry[0])==norm(label) and low*self.w<=entry[1]<=high*self.w]
            if options:
                item=min(options,key=lambda a: (a[2],a[1]))
                self.click(item[1],item[2],count)
                return item
            time.sleep(.4)
        raise RuntimeError(f"could not find {label} in {stage}")


def check_config(config, expected):
    deadline=time.monotonic()+7
    values={}
    while time.monotonic()<deadline:
        for line in config.read_text().splitlines():
            if "=" in line and not line.lstrip().startswith("#"):
                k,v=line.split("=",1); values[k.strip()]=v.strip()
        if all(values.get(k,"")==v for k,v in expected.items()):
            return
        time.sleep(.1)
    raise RuntimeError(f"expected {expected}, observed kind={values.get('background_media_kind')} image={values.get('background_image')}")


def activate(ui, ctx, backend):
    if backend=="x11":
        match=("--pid",ctx.snapshot()["process_id"])
    else:
        match=("--class","weston")
    ids=xdotool(ui.display,"search","--sync","--onlyvisible",*match).stdout.split()
    window=ids[-1]
    xdotool(ui.display,"windowactivate","--sync",window)
    geometry=xdotool(ui.display,"getwindowgeometry","--shell",window).stdout
    ui.click(670,435)
    return int(next(line[2:] for line in geometry.splitlines() if line.startswith("X=")))


def open_background(ui, left, stage):
    ui.key("ctrl+comma")
    time.sleep(.75)
    appearance=ui.pick(stage+"-settings","Appearance",high=.50)
    words=ui.inspect(stage+"-after-appearance")
    if not any(norm(k)=="custombackground" for k,x,y in words):
        ui.click(left+214,appearance[2])
    ui.pick(stage+"-appearance","Custom background",high=.55)


def verify_restart(ctx, ui, backend, kind, config, expected, report):
    old=ctx.snapshot()["process_id"]
    ctx.close_and_wait(timeout=15)
    ctx.start(explicit_working_directory=False)
    snapshot=ctx.snapshot()
    ctx.refresh_targets(snapshot)
    ctx.api("window.focus",{"window_id":ctx.window_id,"pane_id":ctx.pane_id})
    new=snapshot["process_id"]
    assert new!=old,(old,new)
    left=activate(ui,ctx,backend)
    check_config(config,expected)
    colors=[]
    count=0
    deadline=time.monotonic()+(2.0 if kind=="image" else 5.5)
    while time.monotonic()<deadline:
        screenshot=ImageGrab.grab(xdisplay=ui.display).convert("RGB")
        color=sample(screenshot)
        if color not in colors:
            screenshot.save(ui.out/f"restart-{kind}-{color}.png")
        colors.append(color)
        count+=1
        time.sleep(.09)
    sequence=[k for k,g in itertools.groupby(c for c in colors if c is not None)]
    report.setdefault("restarts",{})[kind]={"old_pid":old,"new_pid":new,"samples":count,"sequence":sequence}
    if kind=="image":
        assert count>=10 and not sequence,sequence
    else:
        direction=-1 if kind=="video" else 1
        assert len(set(sequence))>=5 and all(b==(a+direction)%8 for a,b in zip(sequence,sequence[1:])),sequence
    return left


def main():
    app_path,backend,out,mode=sys.argv[1:]
    out=Path(out).resolve()
    out.mkdir(parents=True,exist_ok=True)
    app=ResolvedApp(Path(app_path))
    report={"backend":backend,"checks":[]}
    with tempfile.TemporaryDirectory() as tmp:
        root=Path(tmp)
        fixtures(root)
        if mode=="video":
            reversed_video=root/"reversed.mp4"
            subprocess.run(["ffmpeg","-loglevel","error","-y","-i",str(root/"loop.mp4"),
                            "-vf","reverse","-c:v","libx264","-pix_fmt","yuv420p",str(reversed_video)],check=True)
            reversed_video.replace(root/"loop.mp4")
        bookmark=Path(os.environ["XDG_CONFIG_HOME"])/"gtk-3.0"/"bookmarks"
        bookmark.parent.mkdir(parents=True, exist_ok=True)
        bookmark.write_text(root.as_uri()+" Media fixtures\n", encoding="utf-8")
        ctx=ConformanceContext(app,"linux",root/"config",root/"work",out,40)
        ctx.prepare()
        config=ctx.config_dir/"pebrel_settings.txt"
        with config.open("a") as f:
            f.write("language=en-US\nbackground_image_opacity=1\nbackground_media_kind=image\n")
        ui=UI(os.environ["CAPTURE_DISPLAY"],out)
        try:
            ctx.start()
            ctx.refresh_targets()
            open_background(ui,activate(ui,ctx,backend),"initial")
            previous="Image"
            sources=[("gif","Animated GIF","Choose GIF","forever.gif")]
            if mode=="video":
                sources.append(("video","Video","Choose video","loop.mp4"))
            for kind,label,action,fixture in sources:
                ui.pick(kind+"-dropdown",previous,low=.75)
                ui.pick(kind+"-source",label,low=.75)
                check_config(config,{"background_media_kind":kind,"background_image":""})
                report["checks"].append("selected-"+kind)
                ui.pick(kind+"-action",action)
                time.sleep(1.2)
                ui.inspect(kind+"-native-dialog")
                if backend == "wayland":
                    ui.pick(kind+"-native-folders","Media fixtures",high=.32,native=True)
                    ui.pick(kind+"-native-files",fixture,low=.12,native=True,count=2)
                else:
                    ui.key("ctrl+l")
                    xdotool(ui.display,"type","--clearmodifiers","--delay","8",str(root/fixture))
                    ui.key("Return")
                    time.sleep(.6)
                    ui.key("Return")
                check_config(config,{"background_media_kind":kind,"background_image":str(root/fixture)})
                report["checks"].append("native-import-"+kind)
                left=verify_restart(ctx,ui,backend,kind,config,
                                    {"background_media_kind":kind,"background_image":str(root/fixture)},report)
                open_background(ui,left,"after-"+kind)
                previous=label
            ui.pick("return-dropdown",previous,low=.75)
            ui.pick("return-to-image","Image",low=.75)
            check_config(config,{"background_media_kind":"image","background_image":""})
            report["checks"].append("returned-to-still-and-cleared-source")
            verify_restart(ctx,ui,backend,"image",config,{"background_media_kind":"image","background_image":""},report)
        except Exception as e:
            report["error"]=repr(e)
            try: ui.inspect("failure")
            except Exception as nested: report["capture_error"]=repr(nested)
        finally:
            report["navigation"]=ui.history
            ctx.stop(force=True)
            app.close()
    (out/"picker.json").write_text(json.dumps(report,indent=2)+"\n")
    print(json.dumps({k:v for k,v in report.items() if k!="navigation"}))
    return int("error" in report)

if __name__=="__main__":
    sys.exit(main())
