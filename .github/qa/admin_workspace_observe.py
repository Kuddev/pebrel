"""Exercise real product snapshots with ordinary and elevated synthetic profiles."""
from __future__ import annotations
import argparse
import ctypes
from ctypes import wintypes as wt
import hashlib
import json
import os
from pathlib import Path
import struct
import subprocess
import sys
import tempfile
import time

REPO = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(REPO / 'scripts/conformance'))
from windows_standard_user import WindowsTokens


def write_json(path, value):
    path.parent.mkdir(parents=True, exist_ok=True)
    temporary = path.with_suffix('.tmp')
    temporary.write_text(json.dumps(value, indent=2) + '\n', encoding='utf-8')
    os.replace(temporary, path)


def wait_for(label, test, timeout=25):
    deadline = time.monotonic() + timeout
    while time.monotonic() < deadline:
        value = test()
        if value:
            return value
        time.sleep(.1)
    raise TimeoutError(label)


def records(path):
    if not path.exists():
        return []
    return [json.loads(line) for line in path.read_text(encoding='utf-8').splitlines() if line]


def workspace(path):
    try:
        return json.loads(path.read_text(encoding='utf-8'))
    except (FileNotFoundError, json.JSONDecodeError):
        return None


def normalized(path):
    return os.path.normcase(os.path.normpath(str(path)))


def current_user_sid():
    api = WindowsTokens()
    token = api.current_token()
    try:
        size = wt.DWORD()
        api.security.GetTokenInformation(token, 1, None, 0, ctypes.byref(size))
        buffer = ctypes.create_string_buffer(size.value)
        api.require(api.security.GetTokenInformation(token, 1, buffer, size, ctypes.byref(size)))
        sid = ctypes.cast(buffer, ctypes.POINTER(wt.LPVOID))[0]
        text = wt.LPWSTR()
        api.require(api.security.ConvertSidToStringSidW(sid, ctypes.byref(text)))
        try:
            user = text.value
        finally:
            api.kernel.LocalFree(ctypes.cast(text, wt.HANDLE))
    finally:
        api.kernel.CloseHandle(token)
    return user


def scope_path(app, config, elevated):
    if not elevated:
        return config / 'session.json'
    user = current_user_sid()
    digest = hashlib.sha256(user.encode('utf-8'))
    for path in (app.resolve(), config.resolve()):
        text = str(path)
        if text.startswith('\\\\?\\UNC\\'):
            text = '\\\\' + text[8:]
        elif text.startswith('\\\\?\\'):
            text = text[4:]
        encoded = text.encode('utf-16-le')
        digest.update(struct.pack('<Q', len(encoded) // 2))
        digest.update(encoded)
    # The product resolves the native known folder; this isolated runner's path
    # is independently checked against its explicit ProgramData environment.
    return Path(os.environ['ProgramData']).resolve() / 'PebrelAdminWorkspaces' / digest.hexdigest() / 'session.json'


def allow_fixture_user(directory):
    # These newly created synthetic directories are shared by the two actual
    # tokens. Never adjust the product's ProgramData workspace permissions.
    sid = current_user_sid()
    subprocess.run(['icacls', str(directory), '/grant', f'*{sid}:(OI)(CI)F'], check=True, capture_output=True)
    subprocess.run(['icacls', str(directory), '/setintegritylevel', '(OI)(CI)M'], check=True, capture_output=True)


class Windows:
    def __init__(self):
        self.user = ctypes.WinDLL('user32', use_last_error=True)
        self.callback = ctypes.WINFUNCTYPE(wt.BOOL, wt.HWND, wt.LPARAM)
        for name, result, args in [
            ('EnumWindows', wt.BOOL, [self.callback, wt.LPARAM]),
            ('GetWindowThreadProcessId', wt.DWORD, [wt.HWND, ctypes.POINTER(wt.DWORD)]),
            ('IsWindowVisible', wt.BOOL, [wt.HWND]),
            ('GetWindowRect', wt.BOOL, [wt.HWND, ctypes.POINTER(wt.RECT)]),
            ('PostMessageW', wt.BOOL, [wt.HWND, wt.UINT, wt.WPARAM, wt.LPARAM]),
        ]:
            function = getattr(self.user, name)
            function.restype, function.argtypes = result, args

    def window(self, pid):
        found = []
        @self.callback
        def visit(hwnd, _):
            owner = wt.DWORD()
            self.user.GetWindowThreadProcessId(hwnd, ctypes.byref(owner))
            if owner.value == pid and self.user.IsWindowVisible(hwnd):
                rectangle = wt.RECT()
                self.user.GetWindowRect(hwnd, ctypes.byref(rectangle))
                area = (rectangle.right - rectangle.left) * (rectangle.bottom - rectangle.top)
                if area > 10000:
                    found.append((area, hwnd))
            return True
        self.user.EnumWindows(visit, 0)
        return max(found)[1] if found else None

    def close(self, process, report, output):
        from pywinauto import Desktop
        hwnd = wait_for('visible product window', lambda: self.window(process.pid))
        if not self.user.PostMessageW(hwnd, 0x0010, 0, 0):  # actual WM_CLOSE path
            raise ctypes.WinError(ctypes.get_last_error())
        deadline = time.monotonic() + 20
        observed = []
        confirmed = False
        while time.monotonic() < deadline:
            if process.poll() is not None:
                return
            time.sleep(.25)
            if process.poll() is not None:
                return
            try:
                window = Desktop(backend='uia').window(handle=hwnd)
                buttons = window.descendants(control_type='Button')
                observed = [button.window_text() for button in buttons]
                force = [button for button in buttons if button.window_text() in ('Force close', '强制关闭')]
                if force and not confirmed:
                    image = output.with_name(output.stem + '-close-confirmation.png')
                    window.capture_as_image().save(image)
                    report.setdefault('close_confirmations', []).append({'label': force[0].window_text(), 'image': image.name, 'buttons': observed})
                    force[0].invoke()
                    confirmed = True
            except Exception as error:
                report['last_close_observer_error'] = f'{type(error).__name__}: {error}'
        report['close_buttons_at_timeout'] = observed
        try:
            image = output.with_name(output.stem + '-close-timeout.png')
            Desktop(backend='uia').window(handle=hwnd).capture_as_image().save(image)
            report['close_timeout_image'] = image.name
        except Exception as error:
            report['close_timeout_capture_error'] = f'{type(error).__name__}: {error}'
        raise TimeoutError('product did not finish native close/confirmation within20s')


def role(args):
    app, config, work = args.app.resolve(), args.config.resolve(), args.work.resolve()
    api = WindowsTokens()
    token = api.current_token()
    try:
        elevated = api.elevated(token)
    finally:
        api.kernel.CloseHandle(token)
    assert elevated == (args.role == 'administrator'), 'actual token differs from requested role'
    selected = scope_path(app, config, elevated)
    trace = work / (args.role + '-launches.jsonl')
    paths = [work / (args.role + '-' + name) for name in ('one', 'two')]
    expected = sorted(normalized(path) for path in paths)
    for path in paths:
        path.mkdir(parents=True, exist_ok=True)
    environment = os.environ.copy()
    environment.update(PEBREL_CONFIG_DIR=str(config), NEBULA_CONFIG_DIR=str(config))
    environment.pop('PEBREL_UPDATE_RESTORE', None)
    report = {'role': args.role, 'phase': args.phase, 'elevated': elevated,
              'selected': str(selected), 'expected_cwds': expected, 'passed': False}
    process = None
    child = None
    before = records(trace)
    try:
        if args.phase in ('prepare', 'prepare-kill', 'baseline'):
            scripts = []
            for index, path in enumerate(paths):
                script = work / f'{args.role}-{index}.cmd'
                command = subprocess.list2cmdline([sys.executable, str(Path(__file__).resolve()),
                    '--emit', str(trace), '--label', str(index)])
                script.write_text('@echo off\n' + command + '\n', encoding='utf-8')
                assert ' ' not in str(script), 'fixture command path must not require cmd quote reinterpretation'
                scripts.append(script)
            process = subprocess.Popen([str(app), '--gpui', '--working-directory', str(paths[0]),
                '--shell', f'profile:cmd|qa-{args.role}-0'], env=environment)
            wait_for('first real shell startup receipt', lambda: len(records(trace)) >= len(before) + 1)
            child = subprocess.Popen([str(app), '--gpui', '--working-directory', str(paths[1]),
                '--shell', f'profile:cmd|qa-{args.role}-1'], env=environment)
            child.wait(timeout=20)
            launched = wait_for('two real shell startup receipts', lambda: records(trace)[len(before):] if len(records(trace)) >= len(before) + 2 else None)
            assert sorted(normalized(row['cwd']) for row in launched) == expected
            report['initial_shells'] = launched
            report['launch_contract'] = 'imported profile --shell; second launch hands over to the existing same-token window'
            report['initial_pid'] = process.pid
            if args.phase == 'baseline':
                # The public administrator product must actually launch both tabs
                # before absence of persistence can count as the negative control.
                time.sleep(3)
                report['snapshot_present'] = selected.exists()
                report['ordinary_snapshot_present'] = (config / 'session.json').exists()
                Windows().close(process, report, args.result)
                process = subprocess.Popen([str(app), '--gpui'], env=environment)
                wait_for('baseline restarted visible window', lambda: Windows().window(process.pid))
                time.sleep(4)
                report['resumed_shell_receipts'] = records(trace)[len(before) + 2:]
                report['passed'] = (not report['snapshot_present'] and not report['ordinary_snapshot_present']
                                    and not report['resumed_shell_receipts'])
            else:
                def saved():
                    snapshot = workspace(selected)
                    return snapshot if snapshot and sorted(normalized(tab['cwd']) for tab in snapshot['tabs']) == expected else None
                report['checkpoint'] = wait_for('exact product checkpoint tabs', saved)
                if args.ready:
                    write_json(args.ready, {'ready': True, 'pid': process.pid, 'shells': launched, 'selected': str(selected)})
                    wait_for('coordinator close signal', lambda: args.control.exists(), timeout=70)
                if args.phase == 'prepare-kill':
                    process.kill()
                    process.wait(timeout=10)
                else:
                    Windows().close(process, report, args.result)
                    assert workspace(selected)['clean_exit'] is True
                report['passed'] = True
        elif args.phase == 'restore':
            snapshot = workspace(selected)
            assert snapshot is not None
            assert sorted(normalized(tab['cwd']) for tab in snapshot['tabs']) == expected
            process = subprocess.Popen([str(app), '--gpui'], env=environment)
            launched = wait_for('restored real shell startup receipts', lambda: records(trace)[len(before):] if len(records(trace)) >= len(before) + 2 else None)
            assert sorted(normalized(row['cwd']) for row in launched) == expected
            previous_pids = {row['shell_pid'] for row in before}
            assert not previous_pids.intersection(row['shell_pid'] for row in launched)
            report['restored_shells'] = launched
            report['restored_pid'] = process.pid
            Windows().close(process, report, args.result)
            assert workspace(selected)['clean_exit'] is True
            report['passed'] = True
        else:
            raise ValueError(args.phase)
    except Exception as error:
        report['error'] = f'{type(error).__name__}: {error}'
    finally:
        report['final_shell_receipts'] = records(trace)
        report['final_snapshot'] = workspace(selected)
        for owned in (child, process):
            if owned is not None and owned.poll() is None:
                subprocess.run(['taskkill', '/PID', str(owned.pid), '/T', '/F'], capture_output=True, timeout=10)
                owned.wait(timeout=10)
        report['alive_after_cleanup'] = [owned.pid for owned in (child, process) if owned is not None and owned.poll() is None]
        write_json(args.result, report)
    return 0 if report['passed'] and not report['alive_after_cleanup'] else 1


def coordinator(args):
    if os.environ.get('RUNNER_ENVIRONMENT') != 'github-hosted':
        raise RuntimeError('Only isolated hosted QA is supported')
    args.output.mkdir(parents=True, exist_ok=False)
    api = WindowsTokens()
    token = api.current_token()
    try:
        assert api.elevated(token), 'native runner must supply an actual elevated parent token'
    finally:
        api.kernel.CloseHandle(token)
    results = []
    managers = []
    summary = {'product': str(args.app.resolve()), 'baseline': str(args.baseline.resolve()),
               'cases': results, 'passed': False}
    temporary = tempfile.TemporaryDirectory(prefix='pebrel-admin-qa-')
    root = Path(temporary.name).resolve()
    allow_fixture_user(root)
    allow_fixture_user(args.output.resolve())
    try:
        plans = [('baseline', args.baseline, ['administrator'], 'baseline')]
        plans += [('ordinary-first', args.app, ['ordinary', 'administrator'], 'prepare'),
                  ('administrator-first', args.app, ['administrator', 'ordinary'], 'prepare'),
                  ('forced-termination', args.app, ['ordinary', 'administrator'], 'prepare-kill')]
        for name, app, roles, preparation in plans:
            work = root / name
            config = work / 'config'
            config.mkdir(parents=True)
            (config / 'pebrel_settings.txt').write_text('language=en-US\nshell=cmd\ntray=0\nkeep_session=0\nrestore_session=1\nresume_ai=0\nsilent_start=0\n', encoding='utf-8')
            # -e intentionally launches a separate ordinary process. Imported
            # shell profiles exercise the supported same-window tab handover.
            profiles = [
                {'id': f'qa-{who}-{index}', 'name': f'QA {who} {index}',
                 'command': os.environ['COMSPEC'], 'args': ['/d', '/k', str(work / f'{who}-{index}.cmd')],
                 'shell_id': 'cmd'}
                for who in ('ordinary', 'administrator') for index in range(2)
            ]
            write_json(config / 'terminal_profiles.json', {'version': 1, 'profiles': profiles})

            def start(who, phase, asynchronous=False):
                result = args.output.resolve() / f'{name}-{who}-{phase}.json'
                command = [sys.executable]
                if who == 'ordinary':
                    command.append(str(REPO / 'scripts/conformance/windows_standard_user.py'))
                command += [str(Path(__file__).resolve()), '--app', str(app.resolve()),
                    '--role', who, '--phase', phase, '--config', str(config), '--work', str(work),
                    '--result', str(result)]
                ready, control = work / (who + '.ready.json'), work / (who + '.control')
                if asynchronous:
                    command += ['--ready', str(ready), '--control', str(control)]
                manager = subprocess.Popen(command)
                managers.append(manager)
                return manager, result, ready, control

            def finish(who, phase, item):
                manager, result, _, _ = item
                code = manager.wait(timeout=120)
                record = json.loads(result.read_text(encoding='utf-8'))
                results.append({'case': name, 'role': who, 'phase': phase, 'exit': code,
                                'passed': record['passed'], 'file': result.name})
                write_json(args.output / 'summary.json', summary)
                if code or not record['passed']:
                    raise AssertionError(f'{name} {who} {phase}: {record.get("error", "unexpected baseline outcome")}')

            if preparation == 'baseline':
                finish('administrator', preparation, start('administrator', preparation))
            else:
                active = {}
                # Both products use the same config and stay open together. Only
                # their real Windows tokens select distinct automatic stores.
                for who in roles:
                    item = start(who, preparation, asynchronous=True)
                    active[who] = item
                    manager, _, ready, _ = item
                    def ready_or_failed():
                        if manager.poll() is not None:
                            raise AssertionError(f'{who} exited before concurrent checkpoint')
                        return ready.exists()
                    wait_for(f'{who} concurrent checkpoint ready', ready_or_failed, timeout=55)
                assert all(item[0].poll() is None for item in active.values())
                protected = scope_path(app.resolve(), config, True)
                assert protected.is_file()
                denial = args.output.resolve() / f'{name}-ordinary-protected-denial.json'
                denied = subprocess.run([sys.executable, str(REPO / 'scripts/conformance/windows_standard_user.py'),
                    str(Path(__file__).resolve()), '--deny', str(protected), '--result', str(denial)], timeout=20)
                assert denied.returncode == 0, 'ordinary process could access the administrator snapshot'

                for who in roles:
                    active[who][3].write_text('finish', encoding='utf-8')
                    finish(who, preparation, active[who])
                for who in roles:
                    finish(who, 'restore', start(who, 'restore'))
            # Only this exact executable/config scope's synthetic file is removed.
            selected = scope_path(app.resolve(), config, True)
            if selected.exists():
                selected.unlink()
                selected.parent.rmdir()
        summary['passed'] = True
    except Exception as error:
        summary['error'] = f'{type(error).__name__}: {error}'
    finally:
        for manager in managers:
            if manager.poll() is None:
                subprocess.run(['taskkill', '/PID', str(manager.pid), '/T', '/F'], capture_output=True, timeout=10)
                manager.wait(timeout=10)
        write_json(args.output / 'summary.json', summary)
        temporary.cleanup()
    print(json.dumps(summary))
    return 0 if summary['passed'] else 1


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--app', type=Path)
    parser.add_argument('--baseline', type=Path)
    parser.add_argument('--output', type=Path)
    parser.add_argument('--role', choices=['ordinary', 'administrator'])
    parser.add_argument('--phase')
    parser.add_argument('--config', type=Path)
    parser.add_argument('--work', type=Path)
    parser.add_argument('--result', type=Path)
    parser.add_argument('--ready', type=Path)
    parser.add_argument('--control', type=Path)
    parser.add_argument('--emit', type=Path)
    parser.add_argument('--label')
    parser.add_argument('--deny', type=Path)
    args = parser.parse_args()
    if args.deny:
        api = WindowsTokens()
        token = api.current_token()
        try:
            assert not api.elevated(token)
        finally:
            api.kernel.CloseHandle(token)
        denied = {}
        for mode in ('rb', 'r+b'):
            try:
                with args.deny.open(mode):
                    denied[mode] = False
            except PermissionError:
                denied[mode] = True
        write_json(args.result, {'denied': denied, 'passed': all(denied.values())})
        return 0 if all(denied.values()) else 1
    if args.emit:
        with args.emit.open('a', encoding='utf-8') as stream:
            stream.write(json.dumps({'cwd': os.getcwd(), 'shell_pid': os.getppid(), 'label': args.label}) + '\n')
        return 0
    return role(args) if args.role else coordinator(args)


if __name__ == '__main__':
    raise SystemExit(main())
