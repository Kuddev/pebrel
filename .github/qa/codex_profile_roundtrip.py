"""Record only synthetic argv from an actual Pebrel cold restart on hosted Windows."""
import hashlib
import json
import os
from pathlib import Path
import shutil
import subprocess as sp
import sys
import tempfile
import time
import urllib.request
import zipfile

ROOT = Path(__file__).resolve().parents[2]
OUT = ROOT / 'profile-results'
SOURCE = '03b47c0861958335743a791a240d69269a05ef60'
THREAD = '00000000-0000-4000-8000-000000001146'
ARCHIVE = 'Pebrel-v2.6.4-windows-x64.zip'
ARCHIVE_SHA = 'fcde65a463ca3916705a30648e736fdac621e0ba3e29ef5eec8a6447f047d97e'


def append(row):
    with Path(os.environ['QA_TRACE']).open('a', encoding='utf-8') as f:
        f.write(json.dumps(row) + '\n')


def synthetic(argv):
    append({'argv': argv, 'pid': os.getpid()})
    hook = [os.environ['QA_HOOK'], 'codex', '--hooks=full']
    def event(name):
        sp.run(hook, input=json.dumps({'hook_event_name': name, 'session_id': THREAD}),
               text=True, check=True, timeout=10)
    event('SessionStart')
    if sys.stdin.readline().strip() == 'qa-fixture-message':
        event('UserPromptSubmit')
        append({'chatAccepted': True})
    time.sleep(180)


def sessions(value):
    if isinstance(value, list):
        for item in value:
            yield from sessions(item)
    if isinstance(value, dict):
        if value.get('source') == 'codex' and value.get('session_id') == THREAD:
            yield value
        for item in value.values():
            yield from sessions(item)


def observe(app, hook, name):
    from native_window_ops import Windows, records, wait_for, workspace, write_json
    from pywinauto import Desktop
    report = {'case': name, 'thread': THREAD, 'passed': False}
    result = OUT / (name + '.json')
    process = None
    # A ConPTY descendant can still hold its cwd after the GUI exits. The
    # hosted runner owns this disposable directory; upload only the reports.
    with tempfile.TemporaryDirectory(prefix='profile1146-', dir=OUT, delete=False) as tmp:
        work = Path(tmp).resolve()
        config = work / 'config'
        config.mkdir()
        (config / 'pebrel_settings.txt').write_text('language=en-US\nshell=cmd\ntray=0\nkeep_session=0\nrestore_session=1\nresume_ai=1\nsilent_start=0\n')
        trace = work / 'trace.jsonl'
        (work / 'codex.cmd').write_text('@echo off\r\n' + sp.list2cmdline([sys.executable, str(Path(__file__).resolve()), 'synthetic']) + ' %*\r\n')
        env = dict(os.environ, PEBREL_CONFIG_DIR=str(config), NEBULA_CONFIG_DIR=str(config),
                   PATH=str(work) + os.pathsep + os.environ['PATH'], CODEX_HOME=str(work / 'empty-codex-home'),
                   QA_HOOK=str(hook), QA_TRACE=str(trace))
        screen = Windows()
        def launch(*args):
            with (work/'desktop-stderr.txt').open('ab') as err:
                return sp.Popen([str(app), '--gpui', *args], env=env, cwd=work, stderr=err)
        def window():
            handle = wait_for('visible product window', lambda: screen.window(process.pid))
            win = Desktop(backend='uia').window(handle=handle)
            win.set_focus()
            return win
        def launches():
            return [v for v in records(trace) if 'argv' in v]
        try:
            process = launch('--working-directory', str(work))
            report['initialAppPid'] = process.pid
            win = window()
            # The native window becomes visible before the shell accepts keys.
            # Reprobe only our empty marker; do not type the actual launch twice.
            for attempt in range(1,5):
                if process.poll() is not None:
                    raise RuntimeError(f'app exited before prompt: {process.returncode}')
                win.type_keys('mkdir qa-ready{ENTER}', with_spaces=True, pause=.075)
                try:
                    wait_for('interactive cmd shell', lambda: (work/'qa-ready').is_dir(), timeout=5)
                    break
                except TimeoutError:
                    if attempt == 4:
                        raise
                    win.set_focus()
            report['shellReadyAttempt'] = attempt
            win.type_keys('codex -p qa-work{ENTER}', with_spaces=True, pause=.075)
            first = wait_for('initial invocation', lambda: launches())
            assert first[0]['argv'] == ['-p','qa-work'], first
            win.type_keys('qa-fixture-message{ENTER}', with_spaces=True, pause=.075)
            wait_for('synthetic conversation', lambda: any(r.get('chatAccepted') for r in records(trace)))
            agent = wait_for('checkpoint for the exact conversation', lambda: next(sessions(workspace(config/'session.json')), None))
            report.update(initial=first[0], snapshotProfile=agent.get('codex_profile'))
            expected = ['-p','qa-work'] if name == 'candidate' else []
            assert agent.get('codex_profile') == ('qa-work' if expected else None), report
            screen.close(process, report, result)
            report['firstExit'] = process.returncode
            saved = next(sessions(workspace(config/'session.json')), None)
            report['savedOnClose'] = saved is not None
            assert saved is not None and saved.get('codex_profile') == agent.get('codex_profile'), report
            # A directory argument requests a new terminal instead of restoring.
            process = launch()
            report['reopenedAppPid'] = process.pid
            assert process.pid != report['initialAppPid'], report
            window()
            second = wait_for('restored invocation', lambda: launches()[1:])
            report['restored'] = second[0]
            assert second[0]['pid'] != first[0]['pid'] and second[0]['argv'] == expected + ['resume', THREAD], report
            report['passed'] = True
        except Exception as error:
            report['failure'] = f'{type(error).__name__}: {error}'
            report['appExit'] = process.poll() if process is not None else None
            report['visibleWindow'] = bool(process and screen.window(process.pid))
            stderr = work/'desktop-stderr.txt'
            if stderr.is_file():
                lines = stderr.read_text(encoding='utf-8',errors='replace').splitlines()
                for index,line in enumerate(lines):
                    if 'panicked at' in line:
                        report['appPanic'] = lines[index:index+6]
                        break
            if report['visibleWindow'] and (handle := screen.window(process.pid)):
                try:
                    Desktop(backend='uia').window(handle=handle).capture_as_image().save(OUT/(name+'-failed.png'))
                except Exception as capture:
                    report['captureError'] = type(capture).__name__
            raise
        finally:
            if process is not None and process.poll() is None:
                sp.run(['taskkill','/PID',str(process.pid),'/T','/F'], capture_output=True, timeout=15)
                process.wait(timeout=10)
            write_json(result, report)


def prepare():
    from native_window_ops import allow_fixture_user
    OUT.mkdir()
    allow_fixture_user(OUT)
    sp.run(['git','diff','--exit-code',SOURCE,'HEAD','--',':(exclude).github/qa',':(exclude).github/workflows/qa-codex-profile-cx.yml'],check=True)
    packed = Path(os.environ['RUNNER_TEMP']) / ARCHIVE
    urllib.request.urlretrieve('https://github.com/Kuddev/pebrel/releases/download/v2.6.4/' + ARCHIVE, packed)
    with packed.open('rb') as stream:
        assert hashlib.file_digest(stream, 'sha256').hexdigest() == ARCHIVE_SHA
    with zipfile.ZipFile(packed) as z:
        assert z.testzip() is None
        z.extractall('profile-baseline')
    baseline, = Path('profile-baseline').resolve().rglob('pebrel.exe')
    fixed_dir = (ROOT/'profile-candidate').resolve()
    shutil.copytree(baseline.parent,fixed_dir)
    fixed = fixed_dir/'pebrel.exe'
    hooks = [baseline.parent/'runtime/pebrel-hook.exe', fixed_dir/'runtime/pebrel-hook.exe']
    hashes = {}
    for dest in (fixed,hooks[1]):
        src=ROOT/'target/release'/dest.name
        shutil.copy2(src,dest)
        with src.open('rb') as a, dest.open('rb') as b:
            hashes[dest.name]=hashlib.file_digest(a,'sha256').hexdigest()
            assert hashlib.file_digest(b,'sha256').hexdigest()==hashes[dest.name]
    (OUT/'sources.json').write_text(json.dumps({'product':SOURCE,'control':'v2.6.4','archiveSha256':ARCHIVE_SHA, 'candidateFiles':hashes, 'buildProfile':'release', 'buildRun':os.environ['GITHUB_RUN_ID']}))
    failures = []
    for name, app, hook in zip(('candidate','baseline'),(fixed,baseline),reversed(hooks)):
        run = sp.run([sys.executable,'scripts/conformance/windows_standard_user.py',str(Path(__file__).resolve()),'observe',str(app),str(hook),name])
        if run.returncode:
            failures.append(name)
    if failures:
        raise RuntimeError('Product comparison failed: ' + ', '.join(failures))


if __name__ == '__main__':
    assert os.environ.get('RUNNER_ENVIRONMENT') == 'github-hosted' and os.name == 'nt'
    if sys.argv[1] == 'synthetic':
        synthetic(sys.argv[2:])
    elif sys.argv[1] == 'observe':
        observe(Path(sys.argv[2]), Path(sys.argv[3]), sys.argv[4])
    else:
        prepare()
