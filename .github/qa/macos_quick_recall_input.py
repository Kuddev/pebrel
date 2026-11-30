"""Check whether a recalled window sends real keyboard input to its original shell."""
import argparse
import json
from pathlib import Path
import secrets
import subprocess

from macos_quick_recall import call, wait, KEY_P, MODIFIERS


def main():
    parser = argparse.ArgumentParser()
    for arg in ('app', 'tool', 'output'):
        parser.add_argument(arg, type=Path)
    args = parser.parse_args()
    out = args.output
    out.mkdir(parents=True, exist_ok=True)
    config = out / 'fixture-config'
    config.mkdir()
    (config / 'pebrel_settings.txt').write_text(
        'keep_session=0\nrestore_session=0\nresume_ai=0\ntray=0\nfetch=0\nai_hooks=0\n'
        'auto_check_updates=0\nquick_terminal_mode=existing\nquick_terminal_hotkey=Ctrl+Alt+P\n')
    # The challenge is generated after recall and is never passed to the child process.
    # Only the original shell reading its actual terminal can produce the expected receipt.
    script = ('printf "%s\\n" "$$" >> "$1"; printf "Ready for input\\n"; '
              'while IFS= read -r line; do printf "%s %s\\n" "$$" "$line" >> "$2"; '
              'printf "Received %s\\n" "$line"; done')
    launch = subprocess.Popen(['/usr/bin/open', '-n', '-W', '-a', str(args.app),
        '--env', f'PEBREL_CONFIG_DIR={config}', '--env', f'NEBULA_CONFIG_DIR={config}',
        '--args', '--working-directory', str(out), '-e', '/bin/sh', '-c', script,
        'recall-input-fixture', str(out / 'original-pid'), str(out / 'received')])
    state = lambda: call(args.tool, 'state', args.app)
    capture = lambda name: subprocess.run(['screencapture', '-x', str(out / name)], check=True)
    evidence = {}
    try:
        original = wait(lambda: (out / 'original-pid').read_text().strip() if
                        (out / 'original-pid').exists() else '', str.isdigit, 'original shell')
        first = wait(state, lambda row: len(row['applications']) == 1 and
                     len([w for w in row['windows'] if w['onscreen']]) == 1 and
                     row['frontmostPID'] == row['applications'][0]['pid'], 'original foreground window')
        app_pid = first['frontmostPID']
        window_id = next(w['id'] for w in first['windows'] if w['onscreen'])
        evidence.update(originalShell=int(original), application=app_pid, window=window_id)
        assert call(args.tool, 'deactivate', args.app)['accepted']
        evidence['before'] = wait(state, lambda row: row['frontmostPID'] != app_pid, 'Finder in front')
        call(args.tool, 'key', args.app, KEY_P, MODIFIERS)
        evidence['after'] = wait(state, lambda row: row['frontmostPID'] == app_pid and
                                 any(w['id'] == window_id and w['onscreen'] for w in row['windows']),
                                 'recalled original window')
        capture('before-input.png')
        digits = ''.join(secrets.choice('0123456789') for _ in range(8))
        keycodes = (29, 18, 19, 20, 21, 23, 22, 26, 28, 25)
        evidence['challenge'] = digits
        for char in digits:
            call(args.tool, 'key', args.app, keycodes[int(char)], 0)
        call(args.tool, 'key', args.app, 36, 0)
        receipt = out / 'received'
        evidence['received'] = wait(lambda: receipt.read_text().splitlines() if receipt.exists() else [],
                                    lambda lines: lines == [f'{original} {digits}'], 'original shell input')
        assert (out / 'original-pid').read_text().splitlines() == [original], 'multiple shells started'
        capture('after-input.png')
        evidence['passed'] = True
    except Exception as error:
        evidence['error'] = str(error)
        raise
    finally:
        if not evidence.get('passed'):
            subprocess.run(['screencapture', '-x', str(out / 'failure.png')], check=False)
        (out / 'input-result.json').write_text(json.dumps(evidence, indent=2) + '\n')
        call(args.tool, 'terminate', args.app)
        launch.wait(timeout=12)


if __name__ == '__main__':
    main()
