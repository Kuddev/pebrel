"""Replay a 17-pane window with isolated VT fixtures and no external accounts."""
from windows_tab_press import (c, wt, json, os, Path, subprocess, tempfile, time, layout, snap,
                               ConformanceContext, ResolvedApp, require)
import re

CLIENT = r'''import ctypes as c,os,time,sys,json,re
from ctypes import wintypes as wt
from pathlib import Path
k=c.WinDLL('kernel32',use_last_error=True)
k.GetStdHandle.restype = wt.HANDLE
stdout=wt.HANDLE(k.GetStdHandle(-11));stdin=wt.HANDLE(k.GetStdHandle(-10))
current=wt.DWORD();assert k.GetConsoleMode(stdout,c.byref(current))
assert k.SetConsoleMode(stdout,current.value|4)
assert k.GetConsoleMode(stdin,c.byref(current))
assert k.SetConsoleMode(stdin,(current.value|0x0200)&~6)
def write(s):
    n=wt.DWORD();assert k.WriteConsoleW(stdout,s,len(s),c.byref(n),None) and n.value==len(s)
def toggle(on):
    for code in (1049,1000,1002,1003,1004,1006):write(f'\x1b[?{code}{on}')
class Key(c.Structure):
    _fields_=[('kind',wt.WORD),('active',wt.BOOL),('repeat',wt.WORD),('vk',wt.WORD),('scan',wt.WORD),('char',wt.WORD),('mod',wt.DWORD)]
assert c.sizeof(Key)==20
me=sys.argv[1]
toggle('h');write('ACTIVE_'+me+'\r\n')
Path('ready'+me).touch()
for _ in range(2500):
    if Path('end').exists():break
    time.sleep(.1)
else:sys.exit(21)
arr=(Key*8192)();n=wt.DWORD();assert k.PeekConsoleInputW(stdin,arr,len(arr),c.byref(n))
text=''.join(chr(i.char) for i in arr[:n.value]if i.kind==1 and i.active and i.char)
reports=re.findall(r'\x1b\[<(\d+);(\d+);(\d+)([Mm])',text)
# Store only counts of the synthetic pointer reports, not any input buffer.
summary={'pressed':sum(b=='0'and e=='M'for b,x,y,e in reports),'released':sum(e=='m'for b,x,y,e in reports),'dragged':sum(b=='32'for b,x,y,e in reports),'hovered':sum(b=='35'for b,x,y,e in reports),'total':len(reports)}
Path('summary'+me).write_text(json.dumps(summary))
# Consume completed application input while active. The separate single-pane
# test covers the race where this drain is missing at application shutdown.
if n.value:
    got=wt.DWORD();assert k.ReadConsoleInputW(stdin,arr,n.value,c.byref(got))and got.value==n.value
toggle('l');write('RETURN_'+me+'\r\n')
'''


def run(ctx):
    ctx.start();ctx.refresh_targets()
    root=ctx.work_dir
    (root/'v.py').write_text(CLIENT,encoding='utf8')
    first=ctx.pane_id
    def ready(p):
        ctx.poll(lambda:ctx.read(p),lambda x:x['text'].strip().endswith('❯'),'missing shell',25)
    ready(first)
    for _ in range(12):
        ctx.api('tab.new',{'window_id':ctx.window_id});ctx.refresh_targets();ready(ctx.pane_id)
    def focus(p):
        ctx.api('window.focus',{'window_id':ctx.window_id,'pane_id':p})
    focus(first)
    for ix,direction in [(0,'left_right'),(0,'top_bottom'),(1,'top_bottom'),(0,'left_right')]:
        p=layout(ctx)[0][ix]
        q=ctx.api('pane.split',{'window_id':ctx.window_id,'pane_id':p,'direction':direction})
        ready(int(q['action']['pane_id']))
    before=layout(ctx)
    require([len(t)for t in before]==[5]+[1]*12,'wrong split setup')
    all_panes=sum(before,[])
    selected=all_panes[:15]
    for p in selected:
        ctx.prompt(f'python v.py {p}',p)
        ctx.poll(lambda:(root/f'ready{p}').is_file(),bool,'missing VT fixture',15)
    focus(first);time.sleep(1.5)
    snap(ctx,'gestures-ready')
    job=ctx._windows_job;api=job._api;pid=int(ctx.snapshot()['process_id']);h=api.OpenProcess(0x1000,False,pid)
    require(h,'missing app')
    try:
        member=wt.BOOL();require(api.IsProcessInJob(h,job._handle,c.byref(member)) and member.value,'wrong job')
        window=wt.HWND(int(subprocess.check_output(['pwsh','-NoProfile','-NonInteractive','-Command',f'[Diagnostics.Process]::GetProcessById({pid}).MainWindowHandle.ToInt64()'],timeout=15)))
        ui=c.WinDLL('user32',use_last_error=True)
        rect=wt.RECT();require(ui.GetClientRect(window,c.byref(rect))and ui.GetDpiForWindow(window)==96,'geometry')
        require(rect.right>775 and rect.bottom>475,'unexpected client geometry')
        def point(ix):
            x,y=[(.12,.25),(.36,.25),(.73,.25),(.25,.75),(.76,.75)][ix]
            return (round(48+(rect.bottom-48)*y)<<16)|round(230+(rect.right-230)*x)
        def send(m,b,at):
            owner=wt.DWORD();ui.GetWindowThreadProcessId(window,c.byref(owner))
            require(owner.value==pid and ui.IsWindowVisible(window),'wrong client')
            require(ui.PostMessageW(window,m,b,point(at)),'pointer event')
            time.sleep(.009)
        for turn in range(4):
            for index in range(5):
                send(0x200,0,index);send(0x201,1,index)
                for k in range(1,25):send(0x200,1,(index+k)%5)
                send(0x202,0,(index+4)%5)
            for tab in (1+turn,12,0):
                focus(before[tab][0]);time.sleep(.25)
            require(layout(ctx)==before,'lost a pane during a gesture')
    finally:api.CloseHandle(h)
    time.sleep(.5)
    snap(ctx,'gestures-done');(root/'end').touch()
    records=[]
    for p in selected:
        ctx.wait_for_line(re.compile('RETURN_'+str(p)+r'\b'),p,timeout=30)
        ready(p);records.append(json.loads((root/f'summary{p}').read_text()))
    for p in all_panes:ready(p)
    after=layout(ctx)
    snap(ctx,'gestures-returned')
    summary=dict(before=before,after=after,clients=records,drags=20,motions=480,tab_changes=12)
    Path('diagnostic-output/gestures.json').write_text(json.dumps(summary,indent=2),encoding='utf8')
    print(json.dumps(summary),flush=True)
    require(after==before,'lost a pane after controlled return')
    require(all(r['pressed']==r['released']==4 and r['dragged']>0 for r in records[:5]),'lost native mouse input')
    require(not any(r['total'] for r in records[5:]),'cross-tab report')


def main():
    require(os.name=='nt','Windows fixture only')
    app=ResolvedApp('target/ci/pebrel.exe')
    Path('diagnostic-output').mkdir(exist_ok=True)
    try:
        with tempfile.TemporaryDirectory(prefix='gesture-')as tmp:
            p=Path(tmp);ctx=ConformanceContext(app,'windows-x86_64',p/'cfg',p/'work',p/'logs')
            ctx.prepare()
            with (ctx.config_dir/'pebrel_settings.txt').open('a',encoding='utf8')as f:f.write('shell=powershell\ncopy_on_select=1\ntabs_position=sidebar\n')
            try:run(ctx)
            finally:ctx.stop(force=True)
    finally:app.close()


if __name__=='__main__':main()
