"""Run only in a disposable CI account; never interact with a pre-existing terminal."""
import base64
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

FIXTURE = r'''import ctypes as c,os,sys,time,json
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
class Key(c.Structure):
    _fields_=[('kind',wt.WORD),('active',wt.BOOL),('repeat',wt.WORD),('vk',wt.WORD),('scan',wt.WORD),('char',wt.WORD),('mod',wt.DWORD)]
assert c.sizeof(Key)==20
arr=(Key*256)();n=wt.DWORD();assert k.PeekConsoleInputW(stdin,arr,len(arr),c.byref(n))
# This disposable job receives only two synthetic pointer events or a fixture literal.
with open('records.json','w') as f:
    json.dump([[i.kind,i.active,i.repeat,i.vk,i.scan,i.char,i.mod] if i.kind==1 else [i.kind]for i in arr[:n.value]],f)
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


def embedded():
    source=Path('pebrel_terminal/src/tty/windows/mod.rs')
    body=source.read_text(encoding='utf8').split('const NEBULA_PROMPT_PS1: &str = concat!(',1)[1].split('\n);',1)[0]
    segments=re.findall(r'r#"(.*?)"#|include_str!\("([^"]+)"\)',body,re.S)
    require(len(segments)==9,'unexpected bootstrap pieces')
    script=''.join(data or (source.parent/file).read_text(encoding='utf8') for data,file in segments)
    return script.encode('utf-8-sig')


def probe(app, shell, status, clean, gesture, updated):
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
            if updated:
                (ctx.work_dir/'local.ps1').write_bytes(embedded())
                ctx.prompt(". .\\local.ps1; Write-Host ('UPDATED_' + 'SHELL')")
                ctx.wait_for_line(re.compile('UPDATED_SHELL'),timeout=16)
                ctx.poll(ctx.read, lambda r: r['text'].strip().endswith('❯'), 'new editor', 16)
                time.sleep(0.4)
            require('window.capture' in ctx.description['capabilities'], 'no PNG capture')
            ctx.prompt(f'python mode.py {status} {"clean" if clean else "unclean"}')
            ctx.wait_for_line(re.compile('OWNER_READY'),timeout=16)
            if gesture in ('move','typeahead','burst'):
                move(ctx,62 if gesture=='burst' else 2)
                if gesture=='typeahead':ctx.prompt('KeepMyKeys', submit=False)
            elif gesture=='literal':
                ctx.prompt('[555;11;12M',submit=False)
            else:
                require(gesture=='none','unexpected action')
            time.sleep(0.3)
            during=counters(ctx)
            (ctx.work_dir/'done').touch()
            ctx.wait_for_line(re.compile('OWNER_RETURNED'),timeout=15)
            ctx.poll(ctx.read, lambda r: '❯' in r['text'].split('OWNER_RETURNED')[-1], 'missing return', 12)
            time.sleep(0.6)
            before = ctx.read()['text'].strip()
            move(ctx)
            time.sleep(1)
            after = ctx.read()['text'].strip()
            tail = after.split('OWNER_RETURNED')[-1].split('❯')[-1].strip()
            reports = re.findall(r'\[[<0-9]+;\d+;\d+[mM]',tail)
            records=json.loads((ctx.work_dir/'records.json').read_text())
            expected={'literal':'[555;11;12M','typeahead':'KeepMyKeys'}.get(gesture,'')
            name=f'{shell}-{"new" if updated else "old"}-{gesture}'
            summary=[]
            for variant in (['raw','promo'] if gesture=='move' else ['raw']):
                options={'window_id':ctx.window_id,'promo':variant=='promo'}
                result=ctx.api('window.capture', options,timeout=18)
                png=base64.b64decode(result.pop('png_base64'),validate=True)
                require(result['format']=='png' and result['version']=='2.7.1','wrong runtime')
                require(png.startswith(b'\x89PNG\r\n\x1a\n') and len(png)<5_000_000,'not a valid still')
                filename=f'{name}-{variant}.png'
                with Path('diagnostic-output',filename).open('xb') as f:
                    f.write(png)
                summary.append(dict(file=filename,sha256=hashlib.sha256(png).hexdigest(),width=result['width'],height=result['height']))
            return dict(shell=shell,status=status,clean=clean,gesture=gesture,updated=updated,frames=summary,
                        changed=before!=after,expected=tail==expected,during=during,after=counters(ctx),
                        suffix_length=len(tail),reports=len(reports),sample=reports[:3],record_count=len(records))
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
            for updated,gesture in [(False,'move'),(True,'move'),(True,'literal'),(True,'typeahead')]:
                row = probe(app,shell,0,True,gesture,updated)
                print(row['shell'],gesture,row['updated'],row['reports'],row['suffix_length'],flush=True)
                rows.append(row)
                dest.write_text(json.dumps(dict(sha256=digest,rows=rows),indent=2),encoding='utf8')
        require(all((r['expected'] if r['updated'] else r['reports']==2) and not r['changed'] for r in rows),'unexpected editor contents after handoff')
    finally:
        app.close()


if __name__=='__main__':
    main()
