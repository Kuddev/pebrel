"""Exercise window.capture against a test-owned packaged window; save no runtime metadata."""
import base64
import hashlib
import json
import os
from pathlib import Path
import re
import sys
import tempfile
import time

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
from conformance.harness import ConformanceContext, ResolvedApp, require


def run(ctx, dest):
    ctx.start()
    ctx.refresh_targets()
    require('window.capture' in ctx.description['capabilities'], 'missing capture capability')
    ctx.poll(ctx.read, lambda r:r['text'].strip().endswith('❯'), 'no prompt', 25)
    time.sleep(.5)
    # Keep the prompt path, clock and other identifying text out of the shot.
    script = '''Clear-Host
[Console]::WriteLine('WINDOW CAPTURE  /  DEMO')
[Console]::WriteLine('')
[Console]::WriteLine('  > pebrel ctl shot -o demo.png')
[Console]::WriteLine('')
[Console]::WriteLine('  Demo workspace     1 tab     1 pane')
[Console]::WriteLine('  Test frame         READY')
Start-Sleep -Seconds 180
'''
    (ctx.work_dir/'sample.ps1').write_text(script,encoding='ascii')
    ctx.api('tab.rename',{'window_id':ctx.window_id,'tab_index':0,'name':'Demo'})
    ctx.prompt('. .\\sample.ps1')
    ctx.wait_for_line(re.compile('Test frame +READY'),timeout=18)
    time.sleep(1.5)
    def capture(name, **kwargs):
        data=ctx.api('window.capture',dict(window_id=ctx.window_id,**kwargs),timeout=15)
        require(data['format']=='png' and data['version']=='2.7.1' and data['window_id']==ctx.window_id,'capture changed')
        binary=base64.b64decode(data.pop('png_base64'),validate=True)
        require(binary.startswith(b'\x89PNG\r\n\x1a\n') and len(binary)<5*1024*1024,'unexpected image')
        with (dest/(name+'.png')).open('xb') as file:file.write(binary)
        return dict(name=name,sha256=hashlib.sha256(binary).hexdigest(),width=data['width'],height=data['height'],caption=data.get('highlight')),data.get('changes')
    frames=[]
    for english,lang in [(False,'zh'),(True,'en')]:
        raw,entries=capture(lang+'-raw',changes=True,english=english)
        require(len(entries)==21 and len(set(entries))==21,'unexpected list of updates')
        frames.append(raw)
        for index,entry in enumerate(entries,1):
            frame,_=capture(f'{lang}-{index:02}',english=english,highlight=index)
            require(frame['caption']==entry,'wrong caption')
            frames.append(frame)
        for value in (0,22):
            response=ctx.api('window.capture',dict(window_id=ctx.window_id,highlight=value,english=english),timeout=15,allow_error=True)
            require(not response['ok'] and response['error']['code']=='invalid_params','invalid index accepted')
    require(len(frames)==44,'incomplete capture set')
    return frames


def main():
    require(os.name=='nt','Windows only')
    app=ResolvedApp('diagnostic-runtime/pebrel.exe')
    dest=Path('diagnostic-output/caption-proof');dest.mkdir(exist_ok=False,parents=True)
    try:
        with tempfile.TemporaryDirectory(prefix='captures-')as name:
            root=Path(name);ctx=ConformanceContext(app,'windows-x86_64',root/'cfg',root/'demo',root/'logs')
            ctx.prepare()
            with (ctx.config_dir/'pebrel_settings.txt').open('a',encoding='utf8') as fs:fs.write('shell=pwsh\n')
            try:
                frames=run(ctx,dest)
                with app.executable.open('rb') as f:digest=hashlib.file_digest(f,'sha256').hexdigest()
                (dest/'captured.json').write_text(json.dumps(dict(sha256=digest,frames=frames,invalid=4),indent=2),encoding='utf8')
                print('Verified 2 raw captures, 42 release entry frames and 4 invalid indices')
            finally:ctx.stop(force=True)
    finally:app.close()


if __name__=='__main__':main()
