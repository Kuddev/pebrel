"""One-off #1342 A/B on disposable Windows CI; no network package installation."""
import base64
import ctypes as c
from ctypes import wintypes as wt
import hashlib
import json
import os
from pathlib import Path
import re
import shutil
import subprocess
import sys
import tempfile
import time

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
from conformance.harness import ConformanceContext, ResolvedApp, require


PACKAGES = {
    '2.7.0': 'ec3637430c39138c5a737d207b757611881d8eabfa1e194e101131297048caad',
    '2.7.1': 'ad2b591633cdd92e726ef7bdef3d1f7a04da8a97c6708aee81bafe5e492be70e',
}
SERVER = '''
const http = require('node:http');
const fs = require('node:fs');
const server = http.createServer((req,res) => res.end('ok'));
server.listen(0, '127.0.0.1', () => {
  fs.writeFileSync('ready.json', JSON.stringify({node:process.version, yarn:process.env.npm_config_user_agent}));
  console.log('BUILD_OK_LISTENING');
});
const timer = setInterval(() => {
  if (fs.existsSync('stop')) {
    clearInterval(timer);
    server.close(() => console.log('STOPPED_OK'));
  }
}, 400);
'''


def check_zip(path, digest):
    with path.open('rb') as source:
        require(hashlib.file_digest(source, 'sha256').hexdigest() == digest, 'package mismatch')


class AppMeter:
    def __init__(self, ctx):
        self.ctx = ctx
        job = ctx._windows_job
        api = job._api
        self.pid = int(ctx.snapshot()['process_id'])
        self.api = api
        self.handle = api.OpenProcess(0x1000, False, self.pid)
        require(self.handle, 'missing application')
        try:
            member = wt.BOOL()
            require(api.IsProcessInJob(self.handle, job._handle, c.byref(member)) and member.value,
                    'wrong containment job')
            api.GetProcessTimes.argtypes = [wt.HANDLE] + [c.POINTER(c.c_ulonglong)] * 4
            # Only the GUI process for this private conformance launch. The harness
            # process is a gate and its CPU would be the wrong metric.
            self.window = wt.HWND(int(subprocess.check_output([
                'pwsh', '-NoLogo', '-NoProfile', '-NonInteractive', '-Command',
                f'[Diagnostics.Process]::GetProcessById({self.pid}).MainWindowHandle.ToInt64()',
            ], timeout=12)))
            self.ui = c.WinDLL('user32', use_last_error=True)
            self.ui.GetForegroundWindow.restype = wt.HWND
            self.ui.GetDC.restype = wt.HDC
            dc = wt.HDC(self.ui.GetDC(self.window))
            try:
                self.hz = c.WinDLL('gdi32').GetDeviceCaps(dc, 116)
            finally:
                self.ui.ReleaseDC(self.window, dc)
            self.check(False)
            tid = self.ui.GetWindowThreadProcessId(self.window, None)
            api.OpenThread.argtypes = [wt.DWORD, wt.BOOL, wt.DWORD]
            api.OpenThread.restype = wt.HANDLE
            api.GetThreadTimes.argtypes = api.GetProcessTimes.argtypes
            self.thread = api.OpenThread(0x0800, False, tid)
            require(self.thread, 'window thread query')
        except BaseException:
            self.close()
            raise

    def close(self):
        if getattr(self, 'thread', None):
            self.api.CloseHandle(self.thread)
        self.api.CloseHandle(self.handle)

    def check(self, minimized):
        owner = wt.DWORD()
        self.ui.GetWindowThreadProcessId(self.window, c.byref(owner))
        require(owner.value == self.pid and self.ui.IsWindowVisible(self.window), 'no app window')
        require(bool(self.ui.IsIconic(self.window)) == minimized, 'wrong window state')
        return self.ui.GetForegroundWindow() == self.window.value

    def cpu(self):
        values = [c.c_ulonglong() for _ in range(4)]
        require(self.api.GetProcessTimes(self.handle, *[c.byref(v) for v in values]), 'CPU read')
        total = values[2].value + values[3].value
        require(self.api.GetThreadTimes(self.thread, *[c.byref(v) for v in values]), 'UI clock')
        return total / 10_000_000, (values[2].value + values[3].value) / 10_000_000

    def resize(self, width, height):
        self.check(False)
        require(self.ui.SetWindowPos(self.window, None, 0, 0, width, height, 0x0006), 'resize')

    def pointer(self, x, y):
        self.check(False)
        dpi = self.ui.GetDpiForWindow(self.window)
        require(96 <= dpi <= 240, 'unexpected scale')
        lparam = (round(y*dpi/96) << 16) | round(x*dpi/96)
        require(self.ui.PostMessageW(self.window, 0x0200, 0, lparam), 'move over owned client')

    def capture(self, label):
        result = self.ctx.api('window.capture', {'window_id': self.ctx.window_id}, timeout=12)
        data = base64.b64decode(result.pop('png_base64'), validate=True)
        require(data.startswith(b'\x89PNG\r\n\x1a\n'), 'missing native capture')
        dest = Path('diagnostic-output', label+'.png')
        with dest.open('xb') as f:
            f.write(data)

    def measure(self, phase, seconds):
        minimized = phase == 'minimized'
        time.sleep(2.5)
        foreground = self.check(minimized)
        rect = wt.RECT()
        require(self.ui.GetClientRect(self.window, c.byref(rect)), 'client size')
        if not minimized:
            require(rect.right > 200 and rect.bottom > 100, 'not a visible main window')
        (used, ui_used), then = self.cpu(), time.perf_counter()
        samples = []
        ui_samples = []
        for _ in range(seconds):
            time.sleep(1)
            (current, ui_current), now = self.cpu(), time.perf_counter()
            scale = 100 / (now - then) / os.cpu_count()
            samples.append(round((current - used) * scale, 3))
            ui_samples.append(round((ui_current - ui_used) * scale, 3))
            used, ui_used, then = current, ui_current, now
            foreground &= self.check(minimized)
        row = dict(phase=phase, foreground=foreground, size=[rect.right, rect.bottom],
                   mean=round(sum(samples) / len(samples), 3), samples=samples,
                   ui_mean=round(sum(ui_samples)/len(ui_samples), 3), ui_samples=ui_samples)
        print(json.dumps(row), flush=True)
        return row


def experiment(package, version, number):
    app = ResolvedApp(package)
    try:
        with tempfile.TemporaryDirectory(prefix='serve-test-') as tmp:
            root = Path(tmp)
            ctx = ConformanceContext(app, 'windows-x86_64', root / 'cfg', root / 'work', root / 'logs')
            ctx.prepare()
            with (ctx.config_dir / 'pebrel_settings.txt').open('a', encoding='utf8') as f:
                f.write('shell=pwsh\nrefresh_environment=0\n')
            work = ctx.work_dir
            (work / 'server.cjs').write_text(SERVER, encoding='utf8')
            (work / 'package.json').write_text(json.dumps({
                'name': 'test-service', 'private': True, 'version': '1.0.0',
                'scripts': {'serve': 'node server.cjs'},
            }), encoding='utf8')
            try:
                ctx.start()
                ctx.refresh_targets()
                ctx.poll(ctx.read, lambda item: bool(item['text'].strip()), 'empty prompt', 20)
                ctx.prompt("Write-Output ('READY_' + $PSVersionTable.PSVersion.Major)")
                ctx.wait_for_line(re.compile(r'READY_7'))
                meter = AppMeter(ctx)
                try:
                    meter.pointer(500, 320)
                    rows = [meter.measure('idle', 5)]
                    ctx.prompt('yarn.cmd --offline --silent run serve')
                    ctx.wait_for_line(re.compile('BUILD_OK_LISTENING'), timeout=25)
                    tools = json.loads((work / 'ready.json').read_text(encoding='utf8'))
                    require(tools.get('yarn', '').startswith('yarn/1.'), 'expected yarn classic')
                    print('toolchain', version, tools['node'], tools['yarn'].split()[0], flush=True)
                    for phase, position, size in [('large', (495, 280), (960, 670)),
                                                  ('small', (495, 280), (560, 375)),
                                                  ('small-hidden', (86, 114), (560, 375)),
                                                  ('small-again', (495, 280), (560, 375)),
                                                  ('large-again', (495, 280), (960, 670)),
                                                  ('large-hidden', (86, 114), (960, 670))]:
                        meter.resize(*size)
                        time.sleep(0.4)
                        meter.pointer(*position)
                        rows.append(meter.measure(phase, 7))
                        meter.capture(f'{number}-{phase}')
                        require('BUILD_OK_LISTENING' in ctx.read()['text'], 'service output missing')
                    meter.pointer(495, 280)
                    (work / 'stop').touch()
                    ctx.wait_for_line(re.compile('STOPPED_OK'), timeout=15)
                    rows.append(meter.measure('stopped', 5))
                    return dict(version=version, sha256=PACKAGES[version], stages=rows,
                                node=tools['node'], yarn=tools['yarn'].split()[0], hz=meter.hz,
                                os_build=sys.getwindowsversion().build, logical_cpus=os.cpu_count())
                finally:
                    meter.close()
            finally:
                ctx.stop(force=True)
    finally:
        app.close()


def main():
    require(os.name == 'nt', 'Windows only')
    require(shutil.which('node') and shutil.which('yarn.cmd'), 'expected runner Node and Yarn')
    os.environ['YARN_OFFLINE'] = 'true'
    os.environ['YARN_DISABLE_SELF_UPDATE_CHECK'] = 'true'
    for key in ['PEBREL_RESIZE_TRACE', 'PEBREL_BOOT_TRACE']:
        os.environ.pop(key, None)
    packages = {}
    for version, digest in PACKAGES.items():
        path = Path('service-packages', version, f'Pebrel-v{version}-windows-x64.zip')
        check_zip(path, digest)
        packages[version] = path
    output = Path('diagnostic-output', 'idle-cpu.json')
    output.parent.mkdir(parents=True, exist_ok=True)
    rows = []
    for number, version in enumerate(['2.7.1', '2.7.1']):
        print('measuring', version, flush=True)
        rows.append(experiment(packages[version], version, number))
        output.write_text(json.dumps(rows, indent=2), encoding='utf8')


if __name__ == '__main__':
    main()
