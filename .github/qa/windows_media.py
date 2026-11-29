"""Read visible pixels of the published Windows product in a fresh configuration."""
import ctypes
from ctypes import wintypes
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

sys.path.insert(0,str(Path(__file__).resolve().parents[2]/"scripts"))
from conformance.harness import ConformanceContext, ResolvedApp

COLORS=[(224,32,36),(226,121,26),(219,198,35),(36,204,47),
        (27,187,191),(54,69,213),(125,58,208),(212,47,172)]


def fixtures(output):
    output.mkdir(parents=True,exist_ok=True)
    frames=[Image.new("RGB",(160,120),color) for color in COLORS]
    for filename,options in (("forever.gif",{"loop":0}),("once.gif",{})):
        frames[0].save(output/filename, save_all=True, append_images=frames[1:],
                       disposal=2, duration=750, **options)
    subprocess.run(["ffmpeg","-loglevel","error","-y","-f","rawvideo","-pixel_format","rgb24",
                    "-video_size","160x120","-framerate","4","-i","-","-c:v","libx264",
                    "-pix_fmt","yuv420p",str(output/"loop.mp4")],check=True,
                    input=b"".join(f.tobytes()*3 for f in frames))


class Desktop:
    def __init__(self):
        self.api=ctypes.WinDLL("user32",use_last_error=True)
        self.api.SetProcessDPIAware()
        self.api.GetForegroundWindow.restype=wintypes.HWND
        self.api.GetWindowThreadProcessId.argtypes=(wintypes.HWND,ctypes.POINTER(wintypes.DWORD))
        self.api.IsWindowVisible.argtypes=(wintypes.HWND,)
        self.api.IsIconic.argtypes=(wintypes.HWND,)
        self.api.SetForegroundWindow.argtypes=(wintypes.HWND,)
        self.api.ShowWindow.argtypes=(wintypes.HWND,ctypes.c_int)
        self.api.GetClientRect.argtypes=(wintypes.HWND,ctypes.POINTER(wintypes.RECT))
        self.api.ClientToScreen.argtypes=(wintypes.HWND,ctypes.POINTER(wintypes.POINT))

    def product(self,pid):
        ids=[]
        @ctypes.WINFUNCTYPE(wintypes.BOOL,wintypes.HWND,wintypes.LPARAM)
        def visit(hwnd,_):
            owner=wintypes.DWORD()
            self.api.GetWindowThreadProcessId(hwnd,ctypes.byref(owner))
            if owner.value==pid and self.api.IsWindowVisible(hwnd):
                rect=wintypes.RECT()
                self.api.GetClientRect(hwnd,ctypes.byref(rect))
                if rect.right>200 and rect.bottom>180:
                    ids.append((rect.right*rect.bottom,hwnd))
            return True
        self.api.EnumWindows(visit,0)
        assert ids,"no visible product HWND"
        return max(ids)[1]

    def capture(self,hwnd):
        rect=wintypes.RECT()
        assert self.api.GetClientRect(hwnd,ctypes.byref(rect))
        pt=wintypes.POINT()
        assert self.api.ClientToScreen(hwnd,ctypes.byref(pt))
        shot=ImageGrab.grab((pt.x,pt.y,pt.x+rect.right,pt.y+rect.bottom),all_screens=True).convert("RGB")
        w,h=shot.size
        grid=shot.crop((w*45//100,h*40//100,w*80//100,h*77//100)).resize((24,16))
        counts=[0]*8
        for pixel in grid.getdata():
            d=[math.dist(pixel,c) for c in COLORS]
            i=min(range(8),key=d.__getitem__)
            if d[i]<67:
                counts[i]+=1
        i=max(range(8),key=counts.__getitem__)
        return shot,i if counts[i]>230 else None


def test(archive,root,dest):
    dest.mkdir(parents=True,exist_ok=True)
    app=ResolvedApp(archive)
    desktop=Desktop()
    report={"runner":os.environ.get("RUNNER_ARCH"),"sizes":[desktop.api.GetSystemMetrics(i) for i in (0,1)],"cases":{},"errors":[]}
    with tempfile.TemporaryDirectory() as tmp:
        paths=Path(tmp)
        for kind,file,label,seconds in (("image","forever.gif","static-gif",3),("gif","forever.gif","animated-gif",13),
                                         ("gif","once.gif","finite-gif",9),("video","loop.mp4","video",13)):
            out=dest/label
            ctx=ConformanceContext(app,"windows",paths/label/"config",paths/label/"work",out,45)
            ctx.prepare()
            with (ctx.config_dir/"pebrel_settings.txt").open("a",encoding="utf-8") as f:
                f.write(f"language=en\nbackground_media_kind={kind}\nbackground_image={root/file}\n"
                        "background_image_opacity=1\nbackground_image_fit=cover\n")
            case=report["cases"][label]={}
            try:
                ctx.start()
                pid=ctx.snapshot()["process_id"]
                hwnd=desktop.product(pid)
                case.update(pid=pid,hwnd=hwnd)
                desktop.api.ShowWindow(hwnd,9)
                case["activation_accepted"]=bool(desktop.api.SetForegroundWindow(hwnd))
                time.sleep(.25)
                case["foreground"]=desktop.api.GetForegroundWindow()
                case["gpui_focus"]=[w.get("focused") for w in ctx.snapshot()["windows"]]
                history=[]
                seen=set()
                deadline=time.monotonic()+seconds
                while time.monotonic()<deadline:
                    shot,color=desktop.capture(hwnd)
                    if color not in seen:
                        shot.save(out/f"frame-{color}.png")
                        seen.add(color)
                    history.append(color)
                    time.sleep(.10)
                sequence=[k for k,g in itertools.groupby(x for x in history if x is not None)]
                case.update(sequence=sequence,samples=len(history))
                if label=="static-gif":
                    assert sequence==[0],case
                elif label=="finite-gif":
                    assert sequence==list(range(8)) and history[-1]==7,case
                else:
                    assert len(set(sequence))==8 and sequence.count(0)>=2,case
                    assert all(b==(a+1)%8 for a,b in zip(sequence,sequence[1:])),case
            except Exception as e:
                report["errors"].append(f"{label}: {e!r}")
            finally:
                ctx.stop(force=True)
            (dest/"observations.json").write_text(json.dumps(report,indent=2)+"\n")
    app.close()
    print(json.dumps(report))
    return bool(report["errors"])


if __name__=="__main__":
    if sys.argv[1]=="fixtures":
        fixtures(Path(sys.argv[2])); sys.exit(0)
    sys.exit(test(Path(sys.argv[1]).resolve(),Path(sys.argv[2]).resolve(),Path(sys.argv[3])))
