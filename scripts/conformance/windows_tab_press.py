"""Check only a disposable job-owned window; no keyboard input or user sessions."""
import base64
import ctypes as c
from ctypes import wintypes as wt
import json
import os
from pathlib import Path
import subprocess
import sys
import tempfile
import time

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
from conformance.harness import ConformanceContext, ResolvedApp, require


def layout(ctx):
    windows = ctx.snapshot()['windows']
    require(len(windows)==1 and windows[0]['id']==ctx.window_id, 'wrong runtime')
    return [[p['id'] for p in tab['panes']] for tab in windows[0]['tabs']]


def snap(ctx, label):
    frame=ctx.api('window.capture',{'window_id':ctx.window_id},timeout=12)
    require(660<=frame['width']<=2048 and 380<=frame['height']<=1400,'unexpected client area')
    data=base64.b64decode(frame['png_base64'],validate=True)
    with Path('diagnostic-output',label+'.png').open('xb') as f:f.write(data)


def proof(ctx, case):
    job=ctx._windows_job
    api=job._api
    pid=int(ctx.snapshot()['process_id'])
    handle=api.OpenProcess(0x1000,False,pid)
    require(handle,'missing app')
    saved_cursor=None
    try:
        member=wt.BOOL()
        require(api.IsProcessInJob(handle,job._handle,c.byref(member)) and member.value,'wrong job')
        window=wt.HWND(int(subprocess.check_output([
            'pwsh','-NoLogo','-NoProfile','-NonInteractive','-Command',
            f'[Diagnostics.Process]::GetProcessById({pid}).MainWindowHandle.ToInt64()',
        ],timeout=15)))
        ui=c.WinDLL('user32',use_last_error=True)
        ui.GetForegroundWindow.restype=wt.HWND
        ui.WindowFromPoint.restype=wt.HWND
        ui.WindowFromPoint.argtypes=[wt.POINT]
        def pointer(message,button=0):
            owner=wt.DWORD()
            ui.GetWindowThreadProcessId(window,c.byref(owner))
            require(owner.value==pid and ui.IsWindowVisible(window), 'wrong target')
            require(ui.GetDpiForWindow(window)==96,'wrong dpi')
            require(ui.PostMessageW(window,message,button,(114<<16)|193), 'own client event')
            time.sleep(.24)
        first=ctx.pane_id
        count = 13 if case=='dense' else 3
        for _ in range(count-1):
            ctx.api('tab.new',{'window_id':ctx.window_id})
            ctx.refresh_targets()
            ctx.poll(ctx.read, lambda r:r['text'].strip().endswith('❯'),'new tab missing prompt',25)
        original=layout(ctx)
        require(len(original)==count and original[0]==[first], 'initial tabs')
        target=original[1][0]
        ctx.api('window.focus',{'window_id':ctx.window_id,'pane_id':target})
        for pane_ix,direction in [(0,'left_right'),(0,'top_bottom'),(1,'top_bottom'),(0,'left_right')]:
            panes=layout(ctx)[1]
            ctx.api('pane.split',{'window_id':ctx.window_id,'pane_id':panes[pane_ix],'direction':direction})
        ctx.api('window.focus',{'window_id':ctx.window_id,'pane_id':first})
        before=layout(ctx)
        require([len(t) for t in before]==[1,5]+[1]*(count-2), 'fixture membership')
        for tab in before:
            for pane in tab:
                ctx.poll(lambda:ctx.read(pane),lambda r: r['text'].strip().endswith('❯'),'no prompt',25)
        time.sleep(2)
        # Only the disposable runner's own foreground window. Posted motion
        # alone can disagree with native WM_MOUSELEAVE during a held button.
        require(os.environ.get('GITHUB_ACTIONS')=='true' and ui.GetForegroundWindow()==window.value,'no isolated foreground window')
        point=wt.POINT(193,114)
        previous=wt.POINT()
        require(ui.GetCursorPos(c.byref(previous)) and ui.ClientToScreen(window,c.byref(point)), 'cursor coordinates')
        require(ui.WindowFromPoint(point)==window.value,'covered test button')
        saved_cursor=previous
        require(ui.SetCursorPos(point.x,point.y),'move within owned test window')
        pointer(0x200)
        snap(ctx, case+'-hover')
        pointer(0x201,1)
        if case in ('exit','dense'):
            ctx.api('tab.close',{'window_id':ctx.window_id,'tab_index':0})
        elif case=='move':
            ctx.api('tab.move',{'window_id':ctx.window_id,'tab_index':0,'to_index':1})
        time.sleep(.6)
        armed=layout(ctx)
        snap(ctx,case+'-held')
        actual=wt.POINT()
        require(ui.GetCursorPos(c.byref(actual)) and (actual.x,actual.y)==(point.x,point.y),'outside input during gesture')
        pointer(0x202)
        time.sleep(1)
        after=layout(ctx)
        snap(ctx,case+'-released')
        return dict(case=case,before=before,armed=armed,after=after)
    finally:
        if saved_cursor is not None:
            ui.SetCursorPos(saved_cursor.x,saved_cursor.y)
        api.CloseHandle(handle)


def main():
    require(os.name=='nt','Windows fixture only')
    app=ResolvedApp('target/ci/pebrel.exe')
    output=Path('diagnostic-output','tab-handoff.json')
    output.parent.mkdir(exist_ok=True,parents=True)
    results=[]
    try:
        for case in ('control','move','exit','dense'):
            with tempfile.TemporaryDirectory(prefix='press-') as tmp:
                p=Path(tmp)
                ctx=ConformanceContext(app,'windows-x86_64',p/'cfg',p/'work',p/'logs')
                ctx.prepare()
                try:
                    ctx.start()
                    ctx.refresh_targets()
                    row=proof(ctx,case)
                    results.append(row)
                    print(json.dumps(row),flush=True)
                    output.write_text(json.dumps(results,indent=2),encoding='utf8')
                finally:
                    ctx.stop(force=True)
    finally:
        app.close()
    require(results[0]['after']==results[0]['before'][1:],'control must exercise the close button')
    for item in results[1:]:
        require(item['before']!=item['armed'] and item['armed']==item['after'],'a replacement closed')


if __name__=='__main__':main()
