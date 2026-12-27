"""Run only in a disposable CI account; never interact with a pre-existing terminal."""
import ctypes as c
from ctypes import wintypes as wt
import hashlib
import json
import os
from pathlib import Path
import re
import subprocess
import sys
import tempfile
import time

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
from conformance.harness import ConformanceContext, ResolvedApp, require

FIXTURE = r'''import ctypes as c,os,sys,time
from ctypes import wintypes as wt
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
    for code in (1000,1002,1003,1006):write(f'\x1b[?{code}{on}')
toggle('h');write('OWNER_READY\r\n')
for _ in range(200):
    if os.path.exists('done'): break
    time.sleep(0.08)
else:sys.exit(64)
if sys.argv[2]=='clean':toggle('l')
write('OWNER_RETURNED\r\n')
sys.exit(int(sys.argv[1]))
'''


def counters(ctx):
    text=(ctx.artifact_dir/'pebrel-1.log').read_text(encoding='utf8',errors='replace')
    records = [line for line in text.splitlines() if 'conin write ' in line]
    return len(records),sum('[<35;' in line for line in records)


def move(ctx, count=12):
    job = ctx._windows_job
    api = job._api
    pid = int(ctx.snapshot()['process_id'])
    handle = api.OpenProcess(0x1000, False, pid)
    require(handle, 'missing app')
    try:
        member = wt.BOOL()
        require(api.IsProcessInJob(handle, job._handle, c.byref(member)) and member.value,
                'not the owned job')
        window = wt.HWND(int(subprocess.check_output([
            'pwsh', '-NoLogo', '-NoProfile', '-NonInteractive', '-Command',
            f'[Diagnostics.Process]::GetProcessById({pid}).MainWindowHandle.ToInt64()',
        ], timeout=15)))
        ui = c.WinDLL('user32', use_last_error=True)
        rect = wt.RECT()
        require(ui.GetClientRect(window, c.byref(rect)), 'no client geometry')
        require(rect.right > 640 and rect.bottom > 400, 'unexpected size')
        for index in range(count):
            owner = wt.DWORD()
            ui.GetWindowThreadProcessId(window, c.byref(owner))
            require(owner.value == pid and ui.IsWindowVisible(window), 'unexpected client')
            require(ui.PostMessageW(window, 0x0200, 0, (320 << 16) | (340+22*index)), 'move')
            time.sleep(0.045)
    finally:
        api.CloseHandle(handle)


def probe(app, shell, status, clean):
    with tempfile.TemporaryDirectory(prefix='mouse-end-') as tmp:
        root = Path(tmp)
        ctx = ConformanceContext(app,'windows-x86_64',root/'cfg',root/'work',root/'logs')
        ctx.prepare()
        with (ctx.config_dir/'pebrel_settings.txt').open('a', encoding='utf8') as f:
            f.write(f'shell={shell}\n')
        (ctx.work_dir/'mode.py').write_text(FIXTURE, encoding='utf8')
        try:
            ctx.start()
            ctx.refresh_targets()
            ctx.poll(ctx.read, lambda r: r['text'].strip().endswith('❯'), 'no editor', 20)
            time.sleep(0.5)
            ctx.prompt(f'python mode.py {status} {"clean" if clean else "unclean"}')
            ctx.wait_for_line(re.compile('OWNER_READY'),timeout=16)
            move(ctx,2)
            time.sleep(0.3)
            during=counters(ctx)
            (ctx.work_dir/'done').touch()
            ctx.wait_for_line(re.compile('OWNER_RETURNED'),timeout=15)
            ctx.poll(ctx.read, lambda r: r['text'].strip().endswith('❯'), 'missing return', 12)
            time.sleep(0.6)
            before = ctx.read()['text'].strip()
            move(ctx)
            time.sleep(1)
            after = ctx.read()['text'].strip()
            tail = after.split('OWNER_RETURNED')[-1].split('❯')[-1].strip()
            reports = re.findall(r'\[[<0-9]+;\d+;\d+[mM]',tail)
            return dict(shell=shell,status=status,clean=clean,changed=before!=after,
                        during=during,after=counters(ctx),suffix_length=len(tail), reports=len(reports),sample=reports[:3])
        finally:
            ctx.stop(force=True)


def main():
    require(os.name=='nt','Windows fixture only')
    src = Path('diagnostic-runtime/pebrel.exe')
    with src.open('rb') as f:
        digest = hashlib.file_digest(f, 'sha256').hexdigest()
    app = ResolvedApp(src)
    dest = Path('diagnostic-output/return.json')
    dest.parent.mkdir(exist_ok=True)
    rows = []
    try:
        for shell in ['powershell','pwsh']:
            for status, clean in [(0,True),(0,False),(1,False),(137,False)]:
                row = probe(app,shell,status,clean)
                print(json.dumps(row),flush=True)
                rows.append(row)
                dest.write_text(json.dumps(dict(sha256=digest,rows=rows),indent=2),encoding='utf8')
                if clean or status==137:
                    require(not row['changed'], 'tracking leaked in the control')
    finally:
        app.close()


if __name__=='__main__':
    main()
