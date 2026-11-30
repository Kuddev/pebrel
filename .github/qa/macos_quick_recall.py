"""Observe the existing QuickTerminal action, native activation and one live shell."""
import argparse
import json
import os
from pathlib import Path
import subprocess
import time

MODIFIERS = (1 << 18) | (1 << 19)
KEY_P = 35


def call(tool, action, app, *args):
    result = subprocess.run([str(tool), action, str(app), *map(str, args)],
                            capture_output=True, text=True, check=True, timeout=10)
    return json.loads(result.stdout)


def wait(read, accept, stage, seconds=12):
    until = time.monotonic() + seconds
    last = None
    while time.monotonic() < until:
        last = read()
        if accept(last):
            return last
        time.sleep(.15)
    raise AssertionError(f"{stage}: {last}")


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument('app', type=Path)
    parser.add_argument('tool', type=Path)
    parser.add_argument('output', type=Path)
    args = parser.parse_args()
    args.output.mkdir(parents=True, exist_ok=True)
    reference_file = args.output / 'carbon-reference.json'
    reference = subprocess.Popen([str(args.tool), 'reference', str(reference_file), str(KEY_P)])
    result = {'checks': [], 'errors': [], 'observations': {}}
    try:
        wait(lambda: json.loads(reference_file.read_text()) if reference_file.exists() else [],
             lambda rows: bool(rows) and rows[0]['status'] == 0, 'independent Carbon registration')
        call(args.tool, 'key', args.app, KEY_P, MODIFIERS)
        result['carbon'] = wait(lambda: json.loads(reference_file.read_text()),
                               lambda rows: any(row['event'] == 'pressed' for row in rows),
                               'independent Carbon receives the actual key')
    finally:
        reference.terminate()
        reference.wait(timeout=5)
    config = args.output / 'config'
    config.mkdir()
    (config / 'pebrel_settings.txt').write_text(
        'keep_session=0\nrestore_session=0\nresume_ai=0\ntray=0\nfetch=0\nai_hooks=0\n'
        'auto_check_updates=0\nquick_terminal_mode=existing\nquick_terminal_hotkey=Ctrl+Alt+P\n')
    work = args.output / 'work'
    work.mkdir()
    beat = args.output / 'heartbeat.txt'
    shells = args.output / 'shell-pids.txt'
    script = 'printf "%s\\n" "$$" >> "$1"; while :; do date +%s >> "$2"; sleep 1; done'
    command = ['/usr/bin/open', '-n', '-W', '-a', str(args.app), '--env', f'PEBREL_CONFIG_DIR={config}',
               '--env', f'NEBULA_CONFIG_DIR={config}', '--env', 'LANG=en_US.UTF-8', '--args',
               '--working-directory', str(work), '-e', '/bin/sh', '-c', script,
               'quick-recall-fixture', str(shells), str(beat)]
    with (args.output / 'launch.log').open('wb') as log:
        launch = subprocess.Popen(command, stdout=log, stderr=log)
        try:
            state = lambda: call(args.tool, 'state', args.app)
            first = wait(state, lambda d: len([w for w in d['windows'] if w['onscreen']]) == 1, 'first visible window')
            window_id = next(w['id'] for w in first['windows'] if w['onscreen'])
            app_pid = first['applications'][0]['pid']
            result['windowID'] = window_id
            result['applicationPID'] = app_pid
            wait(lambda: shells.read_text().splitlines() if shells.exists() else [], lambda p: len(p) == 1, 'one shell')
            shell_pid = shells.read_text().strip()
            def active(d):
                return d['frontmostPID'] == app_pid and any(a['pid'] == app_pid and a['active'] for a in d['applications'])
            def same(d):
                return any(w['id'] == window_id and w['onscreen'] for w in d['windows'])
            wait(state, active, 'initial product activation')
            for index in range(3):
                before = beat.stat().st_size
                call(args.tool, 'deactivate', args.app)
                background = wait(state, lambda d: not active(d) and same(d), 'visible background window')
                wait(lambda: beat.stat().st_size, lambda n: n > before, 'same shell runs while in background')
                call(args.tool, 'key', args.app, KEY_P, MODIFIERS)
                recalled = wait(state, lambda d: active(d) and same(d), 'existing QuickTerminal recalls app and original window')
                result['observations'][f'recall-{index}'] = {'background': background, 'recalled': recalled}
                assert shells.read_text().splitlines() == [shell_pid], 'Recall created a replacement shell'
                call(args.tool, 'key', args.app, KEY_P, MODIFIERS)
                time.sleep(.4)
                assert active(state()) and same(state()), 'Existing action hid its already active workspace'
            result['checks'] += ['three-background-recalls', 'same-window-id', 'same-application-pid',
                                 'one-original-shell-pid', 'background-heartbeat-continued', 'active-press-does-not-hide']
            subprocess.run(['screencapture', '-x', str(args.output / 'recalled.png')], check=True)
            result['shellPID'] = int(shell_pid)
        except Exception as error:
            result['errors'].append(str(error))
            result['failureState'] = call(args.tool, 'state', args.app)
            subprocess.run(['screencapture', '-x', str(args.output / 'failure.png')], check=False)
        finally:
            call(args.tool, 'terminate', args.app)
            try:
                launch.wait(timeout=10)
            except subprocess.TimeoutExpired:
                launch.kill()
                launch.wait(timeout=3)
            result['closed'] = call(args.tool, 'state', args.app)
            if result['closed']['applications']:
                result['errors'].append('Product did not close after normal terminate request')
    (args.output / 'quick-recall.json').write_text(json.dumps(result, indent=2) + '\n')
    print(json.dumps({'checks': result['checks'], 'errors': result['errors']}))
    return int(bool(result['errors']))


if __name__ == '__main__':
    raise SystemExit(main())
