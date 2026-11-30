"""Bounded native Windows lifetime acceptance using only synthetic profiles and Win32."""
import argparse
import json
import os
from pathlib import Path
import subprocess
import sys
import time
import traceback
from window_hotkey_platform import Win32
from window_hotkey_candidate import poll


def chord(native, codes):
    for code in codes:
        native.api.keybd_event(code, 0, 0, 0)
        time.sleep(.04)
    for code in reversed(codes):
        native.api.keybd_event(code, 0, 2, 0)
        time.sleep(.04)


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument('app', type=Path)
    parser.add_argument('output', type=Path)
    args = parser.parse_args()
    args.app = args.app.resolve(); args.output = args.output.resolve()
    args.output.mkdir(parents=True, exist_ok=True)
    config = args.output / 'config'; config.mkdir()
    settings = config / 'pebrel_settings.txt'
    settings.write_text('keep_session=0\ntray=0\nrestore_session=0\nresume_ai=0\nai_hooks=0\nfetch=0\nauto_check_updates=0\nquick_terminal_hotkey=\nwindow_toggle_hotkey=ctrl+alt+p\n')
    sid = subprocess.check_output(['powershell.exe','-NoProfile','-Command','[System.Security.Principal.WindowsIdentity]::GetCurrent().User.Value'], text=True).strip()
    subprocess.run(['icacls',str(args.output),'/grant',f'*{sid}:(OI)(CI)F','/T','/Q'],check=True,capture_output=True)
    launches=[]; report={'checks':[],'errors':[],'observations':{}}

    def start(label):
        beat=args.output/(label+'-heartbeat.txt')
        script=args.output/(label+'.ps1')
        script.write_text("while ($true) { [IO.File]::AppendAllText($args[0], 'tick`n'); Start-Sleep -Milliseconds 200 }",encoding='utf-8')
        request=args.output/(label+'-request.json'); started=args.output/(label+'-started.json')
        command=[str(args.app),'--working-directory',str(args.output),'-e','powershell.exe','-NoLogo','-NoProfile','-ExecutionPolicy','Bypass','-File',str(script),str(beat)]
        request.write_text(json.dumps({'arguments':command}))
        env=os.environ.copy();env.update(PEBREL_CONFIG_DIR=str(config),NEBULA_CONFIG_DIR=str(config))
        log=(args.output/(label+'-launch.log')).open('wb')
        wrapper=subprocess.Popen([sys.executable,'scripts/conformance/windows_standard_user.py',str(Path(__file__).with_name('window_hotkey_launch.py')),str(request),str(started)],env=env,stdout=log,stderr=log)
        launches.append(wrapper)
        info=poll(lambda:json.loads(started.read_text()) if started.exists() else {},bool,label+' started')
        native=Win32(info['pid'])
        first=poll(native.windows,lambda state:any(w['visible'] for w in state['windows']),label+' visible')
        window=next(w['id'] for w in first['windows'] if w['visible'])
        poll(lambda:beat.stat().st_size if beat.exists() else 0,bool,label+' live shell')
        return wrapper,native,window,beat

    def visible(native,window):
        return any(w['id']==window and w['visible'] for w in native.windows()['windows'])

    def focused(native,window):
        state=native.windows()
        return state['active']==window and any(w['id']==window and w['visible'] and not w['minimized'] for w in state['windows'])

    try:
        first,native,a,beat=start('first')
        native.activate(a);poll(lambda:focused(native,a),bool,'first focused')
        chord(native,[0x11,0x10,ord('E')])
        state=poll(native.windows,lambda state:len([w for w in state['windows'] if w['visible']])>=2,'second regular window in same process')
        b=next(w['id'] for w in state['windows'] if w['visible'] and w['id']!=a)
        report['observations']['sameProcessWindows']={'pid':native.pid,'first':a,'second':b}
        native.activate(b);poll(lambda:focused(native,b),bool,'second focused')
        report['observations']['beforeSecondHide']=native.windows()
        native.press('P');poll(lambda:not visible(native,b),bool,'MRU second hidden')
        report['observations']['afterSecondHide']=native.windows()
        assert visible(native,a),'hiding MRU hid the other regular window'
        report['observations']['secondRecallKey']=native.press('P')
        report['observations']['afterSecondRecallKey']=native.windows()
        poll(lambda:focused(native,b),bool,'MRU second recalled')
        native.activate(a);poll(lambda:focused(native,a),bool,'first selected as MRU')
        native.press('P');poll(lambda:not visible(native,a),bool,'selected first hidden')
        assert visible(native,b),'hiding first hid the second'
        native.press('P');poll(lambda:focused(native,a),bool,'first recalled')
        report['checks'].append('two-regular-windows-follow-mru-with-stable-ids')
        native.close(a)
        poll(lambda:any(w['id']==a for w in native.windows()['windows']),lambda exists:not exists,'initial window destroyed')
        native.activate(b);poll(lambda:focused(native,b),bool,'remaining window focused')
        native.press('P');poll(lambda:not visible(native,b),bool,'service hides remaining window after initial close')
        native.press('P');poll(lambda:focused(native,b),bool,'service recalls remaining window')
        report['checks'].append('closing-initial-window-keeps-global-service')
        native.close(b);first.wait(timeout=10)
        poll(lambda:Win32(0).available('P')['available'],bool,'normal exit releases global key')
        report['checks'].append('normal-last-window-exit-releases-registration')

        first,native,a,beat=start('restarted')
        native.activate(a);poll(lambda:focused(native,a),bool,'restarted focused')
        native.press('P');poll(lambda:not visible(native,a),bool,'saved shortcut works after restart')
        before=beat.stat().st_size;time.sleep(.7);assert beat.stat().st_size>before
        native.press('P');poll(lambda:focused(native,a),bool,'restart shortcut recalls')
        report['checks'].append('restart-loads-persisted-key-and-keeps-hidden-shell')
        second,other,c,other_beat=start('conflicting')
        assert other.pid!=native.pid,'independent command launch reused the first process'
        other.activate(c);poll(lambda:focused(other,c),bool,'conflicting instance focused')
        other.press('P');poll(lambda:focused(native,a),bool,'first registration owner receives conflicting shortcut')
        assert visible(other,c),'conflicting instance hid itself'
        before=other_beat.stat().st_size;time.sleep(.6);assert other_beat.stat().st_size>before
        report['observations']['conflict']={'ownerPID':native.pid,'ownerWindow':a,'otherPID':other.pid,'otherWindow':c,'keyStillOwned':not Win32(0).available('P')['available']}
        report['checks'].append('second-normal-instance-cannot-steal-existing-registration')
        other.close(c);second.wait(timeout=10)
        native.activate(a);poll(lambda:focused(native,a),bool,'owner remains after second exits')
        native.press('P');poll(lambda:not visible(native,a),bool,'owner remains registered after second exits')
        native.press('P');poll(lambda:focused(native,a),bool,'owner recalls after second exits')
        native.close(a);first.wait(timeout=10)
        poll(lambda:Win32(0).available('P')['available'],bool,'both instances exited and registration released')
        report['checks'].append('conflicting-instance-exit-preserves-owner-and-final-exit-releases-key')
    except Exception as error:
        report['errors'].append(str(error));report['traceback']=traceback.format_exc()
        if 'native' in locals():report['observations']['failureWindows']=native.windows()
    finally:
        for process in launches:
            if process.poll() is None:
                subprocess.run(['taskkill','/PID',str(process.pid),'/T','/F'],capture_output=True)
        (args.output/'lifecycle.json').write_text(json.dumps(report,indent=2))
        print(json.dumps(report,indent=2))
    return int(bool(report['errors']))

if __name__=='__main__':raise SystemExit(main())
