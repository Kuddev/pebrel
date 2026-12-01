"""Exercise a released GUI on an empty desktop with a cooperating idle CLI fixture."""
import json
import hashlib
import os
import signal
import subprocess as sp
import sys
import tempfile
import time
import uuid
from pathlib import Path


def poll(get, message, seconds=25):
    end = time.monotonic() + seconds
    while time.monotonic() < end:
        result = get()
        if result:
            return result
        time.sleep(.25)
    raise RuntimeError(message)


def agents(data):
    if isinstance(data, dict):
        if data.get('source') == 'antigravity':
            yield data
        for value in data.values():
            yield from agents(value)
    elif isinstance(data, list):
        for value in data:
            yield from agents(value)


def observe(exe, root, report):
    home, config = root/'home', root/'settings'
    presence = home/'.gemini/antigravity-cli/presence'
    for path in [presence, config, root/'runtime']:
        path.mkdir(parents=True, mode=0o700)
    sid = str(uuid.uuid4())
    env = {'HOME':str(home), 'PATH':'/usr/local/bin:/usr/bin:/bin','SHELL':'/bin/bash',
           'LANG':'C.UTF-8','TERM':'xterm-256color','DISPLAY':os.environ['DISPLAY'],
           'XAUTHORITY':os.environ['XAUTHORITY'],'XDG_RUNTIME_DIR':str(root/'runtime'),
           'PEBREL_CONFIG_DIR':str(config),'NEBULA_CONFIG_DIR':str(config),
           'QA_1130_STATE':str(root),'QA_1130_LOCK':str(presence/(sid+'.lock')),'QA_1130_ID':sid}
    (config/'pebrel_settings.txt').write_text('restore_session=1\nresume_ai=1\nkeep_session=0\ntray=0\nfetch=0\nauto_check_updates=0\nwindowing_behavior=use_new\n')
    session = config/'session.json'
    def snapshot():
        try: return json.loads(session.read_text())
        except (FileNotFoundError, json.JSONDecodeError): return {}
    def xdo(*args):
        return sp.run(['xdotool',*args],env=env,capture_output=True,text=True,timeout=5)
    def type_line(line):
        xdo('type','--clearmodifiers','--delay','12',line).check_returncode()
        xdo('key','Return').check_returncode()
    def boot():
        proc=sp.Popen([exe],cwd=root,env=env,stdout=sp.DEVNULL,stderr=sp.DEVNULL,start_new_session=True)
        def windows():
            if proc.poll() is not None: raise RuntimeError('product exited before a window appeared')
            by_pid = xdo('search', '--onlyvisible', '--pid', str(proc.pid)).stdout.splitlines()
            if by_pid:
                return by_pid
            # Some X11 clients do not set _NET_WM_PID. This display belongs to
            # this one product; require its WM_CLASS and exactly one visible window.
            by_class = xdo('search', '--onlyvisible', '--class', '^[Pp]ebrel$').stdout.splitlines()
            return by_class if len(by_class) == 1 else []
        try:
            win=poll(windows,'no product window',35)[-1]
            xdo('windowfocus','--sync',win).check_returncode()
        except BaseException:
            stop(proc);raise
        return proc
    def stop(proc):
        if proc.poll() is None:
            os.killpg(proc.pid,signal.SIGKILL);proc.wait(timeout=10)
    proc=boot()
    try:
        poll(lambda:snapshot().get('tabs'),'no initial product snapshot');time.sleep(1)
        type_line('agy');poll((root/'bare').exists,'bare foreground fixture did not start')
        type_line('select');poll((root/'selected').exists,'idle selection was not established')
        report['nativeForegroundFixtureSelected']=True
        time.sleep(7)
        xdo('key','ctrl+shift+t').check_returncode()
        def saved():
            data=snapshot()
            return data if len(data.get('tabs',[]))==2 and list(agents(data)) else None
        saved_before=poll(saved,'product did not persist two tabs and the identified agent')
        values=[a.get('session_id') for a in agents(saved_before)]
        if any(v is not None and v != sid for v in values):
            raise RuntimeError('saved an identity other than the sole synthetic selection')
        report.update(persistedTwoTabs=True,persistedAgentSource=True,persistedSelectedId=all(v==sid for v in values))
    finally:stop(proc)

    for control in [False,True]:
        data=json.loads(json.dumps(saved_before));data['clean_exit']=False
        if control:
            for agent in agents(data):agent['session_id']=sid
        session.write_text(json.dumps(data))
        (root/'resumed').unlink(missing_ok=True)
        name='knownIdControl' if control else 'originalSnapshot'
        proc=boot()
        try:
            # A working shell in the restored second tab is a positive boot control.
            time.sleep(2);type_line(f'printf ready > {root/name}')
            poll((root/name).exists,'restored shell did not accept input: '+name)
            limit=time.monotonic()+12
            while not (root/'resumed').exists() and time.monotonic()<limit: time.sleep(.2)
            report[name+'RestoredId']=(root/'resumed').exists()
        finally:stop(proc)
    assert report['knownIdControlRestoredId'], 'known-ID restore failed; negative is inconclusive'
    assert report['originalSnapshotRestoredId']==report['persistedSelectedId'], 'save/restore observations disagree'
    report['baselineLossReproduced']=not report['persistedSelectedId']


if __name__=='__main__':
    binary,output=map(Path,sys.argv[1:])
    with binary.open('rb') as product:
        digest = hashlib.file_digest(product, 'sha256').hexdigest()
    report={'productSource':os.environ['PRODUCT_SHA'], 'binarySha256':digest, 'client':'synthetic idle Antigravity protocol fixture'}
    try:
        with tempfile.TemporaryDirectory(prefix='restore-1130-') as private:
            observe(binary,Path(private),report)
            if report['baselineLossReproduced'] or not report['originalSnapshotRestoredId']:
                raise RuntimeError('candidate did not persist and restore the selected conversation')
    except RuntimeError as error:
        report['fixtureError'] = str(error)
        raise
    finally:output.write_text(json.dumps(report,indent=2)+'\n')
