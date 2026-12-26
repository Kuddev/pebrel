"""Native LaunchServices regression for #1352, isolated hosted macOS runner only."""
from pathlib import Path
import os
import plistlib
import shutil
import subprocess
import sys
import tempfile
import time
import uuid

from macos_launch import owned_processes
from conformance.harness import ConformanceContext, ResolvedApp, RuntimeClient, require


def check_targets(client, paths):
    deadline = time.monotonic() + 20
    stable = None
    last = []
    while time.monotonic() < deadline:
        snapshot = client.request('runtime.snapshot')['result']
        windows = snapshot['windows']
        require(len(windows) <= len(paths),
                f'expected {len(paths)} requested windows, got {len(windows)}')
        last = [(w['id'], [p['cwd'] for tab in w['tabs'] for p in tab['panes']]) for w in windows]
        actual = [Path(cwd[0]).resolve() for _, cwd in last if len(cwd) == 1 and cwd[0]]
        if sorted(actual) == sorted(paths):
            stable = stable or time.monotonic()
            if time.monotonic() - stable > 1.5:
                return {int(i): str(Path(c[0]).resolve()) for i, c in last}
        else:
            stable = None
        time.sleep(0.12)
    raise AssertionError(f'wrong launch directory or window count: {len(paths)} requested, {last!r}')


def launch(binary, count):
    with tempfile.TemporaryDirectory(prefix='pebrel-open-') as tmp:
        root = Path(tmp).resolve()
        app = root / 'Finder Test.app'
        contents = app / 'Contents'
        (contents / 'MacOS').mkdir(parents=True)
        plist = plistlib.loads((Path(__file__).resolve().parents[2] / 'packaging/macos/Info.plist').read_bytes())
        plist['CFBundleIdentifier'] = 'io.github.kuddev.pebrel.foldertest.' + uuid.uuid4().hex
        (contents / 'Info.plist').write_bytes(plistlib.dumps(plist))
        executable = contents / 'MacOS/pebrel'
        shutil.copy2(binary, executable)
        subprocess.run(['/usr/bin/codesign', '--force', '--sign', '-', '--timestamp=none', str(app)], check=True, timeout=45)
        context = ConformanceContext(ResolvedApp(app), 'macos', root / 'config', root / 'work', root / 'logs')
        context.prepare()
        with (context.config_dir / 'pebrel_settings.txt').open('a') as file:
            file.write('silent_start=0\nshell=zsh\n')
        dirs = [root / name for name in ['first project', '中文 #2', 'warm project']]
        for d in dirs:
            d.mkdir()
        command = ['/usr/bin/open', '-n', '-W', '-a', str(app),
                   '--env', f'PEBREL_CONFIG_DIR={context.config_dir}',
                   '--env', f'NEBULA_CONFIG_DIR={context.config_dir}',
                   '--env', 'PATH=/usr/bin:/bin:/usr/sbin:/sbin', *map(str, dirs[:count])]
        process = subprocess.Popen(command, cwd='/', stdin=subprocess.DEVNULL)
        try:
            deadline = time.monotonic() + 40
            while time.monotonic() < deadline:
                require(process.poll() is None, 'app exited before startup')
                if context.port_file.is_file():
                    try:
                        client = RuntimeClient.from_port_file(context.port_file, timeout=3)
                        snapshot = client.request('runtime.snapshot')['result']
                    except (OSError, RuntimeError, ValueError, KeyError):
                        time.sleep(.1)
                        continue
                    require(snapshot['process_id'] in owned_processes(executable), 'not our disposable app')
                    break
                time.sleep(.1)
            else:
                raise AssertionError('no runtime for the installed test app')
            cold = check_targets(client, dirs[:count])
            subprocess.run(['/usr/bin/open', '-a', str(app), str(dirs[-1])], check=True, timeout=10)
            warm = check_targets(client, dirs[:count] + [dirs[-1]])
            require(cold.items() <= warm.items(), 'warm launch replaced an existing window')
            for wid in warm:
                client.request('window.close', {'window_id': wid})
            process.wait(timeout=10)
        finally:
            for pid, born in owned_processes(executable).items():
                if owned_processes(executable).get(pid) == born:
                    os.kill(pid, 15)
            if process.poll() is None:
                process.terminate()
                process.wait(timeout=5)


if __name__ == '__main__':
    require(sys.platform == 'darwin' and os.getenv('RUNNER_ENVIRONMENT') == 'github-hosted', 'requires hosted macOS')
    for num in (1, 2):
        launch(Path(sys.argv[1]).resolve(), num)
