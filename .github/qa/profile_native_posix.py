"""Compare a packaged release and a release build using only synthetic shell input."""
from contextlib import contextmanager
import errno
import json
import os
from pathlib import Path
import re
import shlex
import subprocess as sp
import sys
import tempfile
import time
import uuid

from codex_profile_roundtrip import SOURCE
from profile_codex_peer import configure, record_and_exec

QUESTION = 'qa-fixture-message'


@contextmanager
def desktop_home():
    tmp = tempfile.TemporaryDirectory(prefix='pebrel-profile-')
    try:
        yield Path(tmp.name).resolve()
    finally:
        deadline = time.monotonic() + 3
        while True:
            try:
                tmp.cleanup()
                break
            except OSError as err:
                # A terminating CLI can finish writing within its disposable home.
                if err.errno != errno.ENOTEMPTY or time.monotonic() >= deadline:
                    raise
                time.sleep(.1)


def close_desktop(process, action):
    action('close')
    try: process.wait(timeout=4)
    except sp.TimeoutExpired:
        action('enter'); process.wait(timeout=25)
    if process.returncode != 0:
        raise RuntimeError(f'desktop close exited {process.returncode}')
    return process.returncode


def editor_signals(text):
    lines = [line.strip().lower() for line in text.splitlines()]
    prompts = [line[1:].strip() for line in lines if line.startswith('›')]
    counts = [m[1] for line in lines if (m := re.fullmatch(r'(\d+) hooks? (?:is|are) new or changed\.',line))]
    return {'input': bool(prompts) and any('for shortcuts' in line for line in lines),
            'typed': QUESTION in prompts,
            'reviewCount': int(counts[0]) if len(counts)==1 and 'hooks need review' in lines else 0,
            'reviewSelected': '1. review hooks' in prompts,
            'trustSelected': '2. trust all and continue' in prompts,
            'shortcutHint': any('for shortcuts' in line for line in lines),
            'hookPrompt': any('hook' in line and ('trust' in line or 'approve' in line) for line in lines),
            'trust': any('trust' in line and 'folder' in line for line in lines),
            'login': any('sign in' in line or 'log in' in line for line in lines),
            'error': any('error' in line for line in lines)}


def owned_hook_count(home, helper):
    current=json.loads((home/'hooks.json').read_text())
    owned=json.loads((home/'hooks.pebrel-managed.json').read_text())['groups']
    events={'SessionStart','UserPromptSubmit','PermissionRequest','PreToolUse','PostToolUse','Stop','Interrupt','SessionEnd'}
    assert set(owned)==events and current=={'hooks':owned}
    assert helper.is_file() and os.access(helper,os.X_OK)
    quoted="'"+str(helper).replace("'", "'\\''")+"'"
    for event,groups in owned.items():
        group={'hooks':[{'type':'command','command':quoted+' codex --hooks=full','timeout':3}]}
        if event=='PreToolUse': group['matcher']='^request_user_input$'
        assert groups==[group], f'unexpected hook for {event}'
    return len(owned)


def wait(label, probe, timeout=35):
    deadline = time.monotonic() + timeout
    while time.monotonic() < deadline:
        if result := probe():
            return result
        time.sleep(.15)
    raise TimeoutError(label)


def record(path, fallback):
    try:
        return json.loads(path.read_text())
    except (FileNotFoundError, json.JSONDecodeError):
        return fallback


def observe(app, hook, case, out):
    result = {'case': case, 'source': os.environ.get('PACKAGED_SOURCE', SOURCE) if case == 'candidate' else 'v2.6.4',
              'platform': sys.platform, 'passed': False}
    process = None
    with desktop_home() as work:
        for name in ('bin', 'config', 'home'):
            (work/name).mkdir()
        trace = work/'synthetic.jsonl'
        command = shlex.join([sys.executable, str(Path(__file__).resolve()), 'trace-official'])
        shim = work/'bin/codex'
        shim.write_text(f'#!/bin/sh\nexec {command} "$@"\n'); shim.chmod(0o755)
        path = str(work/'bin') + ':' + os.environ['PATH']
        for rc in ('.bash_profile', '.bashrc', '.zprofile', '.zshrc'):
            (work/'home'/rc).write_text(f'export PATH={shlex.quote(str(work/"bin"))}:"$PATH"\n')
        cli_home = work/'home/.codex'
        peer = configure(work, cli_home)
        env = dict(os.environ, HOME=str(work/'home'), CODEX_HOME=str(cli_home),
                   PEBREL_CONFIG_DIR=str(work/'config'), NEBULA_CONFIG_DIR=str(work/'config'),
                   QA_TRACE=str(trace), PATH=path, PEBREL_HOOK_LOG=str(work/'hook-outcomes'))
        (work/'config/pebrel_settings.txt').write_text('language=en-US\ntray=0\nkeep_session=0\nrestore_session=1\nresume_ai=1\nsilent_start=0\nauto_check_updates=0\n')
        if os.environ.get('PACKAGED_SOURCE'):
            env['SHELL'] = '/bin/bash'
            (work/'qa-shell').write_text('if [[ -n $BASH_VERSION ]] && shopt -q login_shell && '
                'declare -F _nebula_precmd >/dev/null; then printf "%s\\n" "$BASH_VERSION" > qa-login-version; fi\n')

        def events():
            try:
                return [json.loads(line) for line in trace.read_text().splitlines()]
            except (FileNotFoundError, json.JSONDecodeError):
                return []

        def launches(): return [v for v in events() if v['foreground']]
        def screen():
            def ctl(*args):
                call=sp.run([str(app),*args],cwd=work,env=env,capture_output=True,timeout=5)
                return json.loads(call.stdout).get('result',{}) if call.returncode == 0 else {}
            panes=ctl('pane','list').get('panes',[])
            if len(panes)!=1: return {}
            row=ctl('pane','read',str(panes[0]['pane_id']),'--lines','40')
            marks=editor_signals(row.get('text',''))
            result['screenSignals']=marks
            return marks
        def editor_ready():
            marks=screen()
            return marks.get('input') and not marks['trust'] and not marks['login']
        def agent():
            stack=[record(work/'config/session.json', {})]
            while stack:
                node=stack.pop()
                if isinstance(node, dict):
                    if node.get('source')=='codex' and node.get('session_id'):
                        try: uuid.UUID(node['session_id'])
                        except ValueError: continue
                        return node
                    stack.extend(node.values())
                elif isinstance(node, list): stack.extend(node)

        def launch(*args):
            return sp.Popen([str(app), '--gpui', *args], cwd=work, env=env,
                            stdin=sp.DEVNULL, stdout=sp.DEVNULL, stderr=sp.DEVNULL)

        def window():
            if process.poll() is not None:
                raise RuntimeError(f'desktop exited {process.returncode}')
            if sys.platform == 'darwin':
                return sp.run([os.environ['MAC_KEYS'], str(process.pid), 'ready']).returncode == 0
            found = sp.run(['xdotool','search','--onlyvisible','--pid',str(process.pid)],capture_output=True,text=True)
            return found.stdout.splitlines()[-1] if found.stdout.strip() else None

        def input_(action, *text):
            win = wait('visible owned window', window)
            if sys.platform == 'darwin':
                sp.run([os.environ['MAC_KEYS'],str(process.pid),action,*text],check=True)
            elif action == 'close':
                sp.run(['wmctrl','-ic',hex(int(win))],check=True)
            else:
                sp.run(['xdotool','windowactivate','--sync',win],check=True,timeout=6)
                if text: sp.run(['xdotool','type','--clearmodifiers','--delay','45','--',*text],check=True)
                if action != 'draft': sp.run(['xdotool','key','--clearmodifiers','Down' if action=='down' else 'Return'],check=True)

        try:
            process = launch('--working-directory', str(work))
            result['initialAppPid'] = process.pid
            # A visible window can precede an interactive shell. Only retry the marker.
            for attempt in range(4):
                input_('type', 'mkdir qa-ready')
                try:
                    wait('interactive shell', (work/'qa-ready').is_dir, 5); break
                except TimeoutError:
                    if attempt == 3: raise
            if os.environ.get('PACKAGED_SOURCE'):
                input_('type', 'source qa-shell')
                v = wait('native login Bash and active prompt hook',lambda: (work/'qa-login-version').is_file())
                result['loginBashVersion'] = (work/'qa-login-version').read_text().strip()
                assert v and result['loginBashVersion']
            input_('type','codex -p qa-work')
            first = wait('first argv', launches)[0]
            result['initial'] = first
            assert first['argv'] == ['-p','qa-work'], first
            review=wait('native hook review in a fresh fixture',lambda: (m if (m:=screen()).get('reviewSelected') else None),45)
            installed=hook.parent/'runtime'/hook.name
            count=owned_hook_count(cli_home,installed if installed.is_file() else hook)
            assert review['reviewCount']==count
            input_('down')
            wait('known hooks selected',lambda: screen().get('trustSelected'))
            input_('enter'); result['ownedHooksReviewed']=count
            wait('official Codex input in the isolated terminal',editor_ready,45)
            input_('draft',QUESTION)
            wait('complete unsent question visible in Codex editor',lambda: screen().get('typed'))
            result['draftObserved']=True
            input_('enter')
            wait('official CLI sent the synthetic question to the loopback peer',peer.received.is_set,45)
            live=wait('official Codex session in the isolated workspace',agent,50)
            thread=live['session_id']; result['thread']=thread
            expected = 'qa-work' if case == 'candidate' else None
            def checkpoint():
                current = agent()
                return current if current and current['session_id']==thread and current.get('codex_profile')==expected else None
            before = wait('exact session checkpoint with launch options',checkpoint)
            result['snapshotProfile'] = before.get('codex_profile')
            assert result['snapshotProfile'] == expected, result
            result['firstExit'] = close_desktop(process, input_)
            saved = agent()
            result['savedOnClose'] = bool(saved and saved['session_id'] == thread and saved.get('codex_profile') == expected)
            assert result['savedOnClose']
            process = launch()
            result['reopenedAppPid'] = process.pid
            wait('visible reopened window', window)
            second = wait('cold restart argv',lambda: launches()[1:])[0]
            result['restored'] = second
            assert process.pid != result['initialAppPid'] and second['pid'] != first['pid']
            assert second['argv'] == (['-p',expected] if expected else []) + ['resume',thread], second
            result['reopenedExit'] = close_desktop(process, input_)
            result['passed'] = True
        except Exception as error:
            result['failure'] = f'{type(error).__name__}: {error}'
            if process and process.poll() is None:
                try: screen()
                except (OSError, sp.TimeoutExpired, ValueError): pass
            raise
        finally:
            result['snapshotPresent']=(work/'config/session.json').is_file()
            last=agent(); result['lastProfile']=last.get('codex_profile') if last else None
            result['localQuestionObserved']=peer.received.is_set()
            result['loopbackResponsePost']=peer.post_seen.is_set()
            result['versionProbes']=sum(v.get('argv') == ['--version'] for v in events())
            result['backgroundProbes']=[v for v in events() if not v['foreground']]
            peer.shutdown();peer.server_close()
            out.write_text(json.dumps(result, indent=2)+'\n')
            if process and process.poll() is None:
                process.kill(); process.wait(timeout=5)


if __name__ == '__main__':
    assert os.environ.get('RUNNER_ENVIRONMENT') == 'github-hosted'
    if sys.argv[1] == 'trace-official': record_and_exec(os.environ['QA_TRACE'],sys.argv[2:])
    else: observe(Path(sys.argv[1]), Path(sys.argv[2]), sys.argv[3], Path(sys.argv[4]))
