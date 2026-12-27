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

FIXTURE = r'''const fs = require('node:fs');
const modes = [1000, 1002, 1003, 1006];
const emit = letter => modes.forEach(m => fs.writeSync(1, `\x1b[?${m}${letter}`));
emit('h');
if (process.argv[3] === 'clean') emit('l');
fs.writeSync(1, 'OWNER_RETURNED\r\n');
process.exitCode = Number(process.argv[2]);
'''


def move(ctx):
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
        for index in range(12):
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
        (ctx.work_dir/'mode.cjs').write_text(FIXTURE, encoding='utf8')
        try:
            ctx.start()
            ctx.refresh_targets()
            ctx.poll(ctx.read, lambda r: r['text'].strip().endswith('❯'), 'no editor', 20)
            time.sleep(0.5)
            ctx.prompt(f'node mode.cjs {status} {"clean" if clean else "unclean"}')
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
                        suffix_length=len(tail), reports=len(reports),sample=reports[:3])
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
