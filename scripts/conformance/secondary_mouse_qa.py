"""Compare real X11 gestures against bytes read from two independent PTYs."""
import itertools
import json
import os
from pathlib import Path
import re
import shlex
import subprocess
import sys
import tempfile
import time
import tty

def record(path):
    tty.setraw(0)
    os.write(1, b'\x1b[?1049h\x1b[?1002h\x1b[?1006hREADY')
    with path.open('xb', buffering=0) as stream:
        while data := os.read(0, 4096):
            stream.write(data)


def xdo(*args):
    return subprocess.check_output(['xdotool', *map(str, args)], text=True).strip()


def run(ctx, root, baseline):
    ctx.prepare()
    ctx.start()
    ctx.refresh_targets()
    left = ctx.pane_id
    right = ctx.api('pane.split', dict(window_id=ctx.window_id, pane_id=left,
                                        direction='left_right'))['action']['pane_id']
    paths = [root / f'{pane}.raw' for pane in (left, right)]
    for pane, path in zip((left, right), paths):
        ctx.poll(lambda: ctx.read(pane)['text'], lambda s: bool(s.strip()), 'shell ready')
        ctx.prompt(shlex.join([sys.executable, str(Path(__file__).resolve()), 'record', str(path)]), pane)
        ctx.poll(path.is_file, bool, 'recorder did not start')
        ctx.poll(lambda: ctx.read(pane)['text'], lambda s: 'READY' in s, 'terminal not ready')
    pid = ctx.snapshot()['process_id']
    windows = xdo('search', '--onlyvisible', '--pid', pid).splitlines()
    assert len(windows) == 1, windows
    wid = windows[0]
    xdo('windowfocus', wid)
    geo = dict(line.split('=', 1) for line in xdo('getwindowgeometry', '--shell', wid).splitlines())
    width, height = int(geo['WIDTH']), int(geo['HEIGHT'])

    def move(side):
        xdo('mousemove', '--window', wid, int(width * (0.27, 0.76)[side]), height // 2)
        time.sleep(.12)

    def gesture(side, button, cross=False, orphan=False):
        move(side)
        offsets = [p.stat().st_size for p in paths]
        if orphan:
            xdo('keydown', 'Shift_L')
        xdo('mousedown', button)
        time.sleep(.15)
        if orphan:
            xdo('keyup', 'Shift_L')
        if cross:
            move(1-side)
        xdo('mouseup', button)
        time.sleep(.35)
        raw = [p.read_bytes()[n:] for p, n in zip(paths, offsets)]
        print(json.dumps(dict(side=side, button=button, cross=cross, orphan=orphan,
                              raw=[data.hex() for data in raw])), flush=True)
        events = []
        for data in raw:
            matches = list(re.finditer(rb'\x1b\[<(\d+);\d+;\d+([Mm])', data))
            assert data == b''.join(m[0] for m in matches), data
            events.append([(int(m[1]), m[2]) for m in matches])
        return events[side], events[1-side]

    for side, button in itertools.product((0, 1), (1, 2, 3)):
        source, other = gesture(side, button)
        code = button - 1
        assert source == [(code, b'M'), (code, b'm')] and not other, (source, other)
        source, other = gesture(side, button, cross=True)
        if button == 1 or not baseline:
            assert (len(source) >= 3 and source[0] == (code, b'M') and source[-1] == (code, b'm')
                    and all(e == (code+32, b'M') for e in source[1:-1]) and not other), (source, other)
        else:
            assert source[0] == (code, b'M') and (code, b'm') not in source and (code, b'm') in other
    for side in (0, 1):
        source, other = gesture(side, 2, orphan=True)
        assert not other and source == ([(1, b'm')] if baseline else []), (source, other)
    print('Observed all expected PTY byte streams:', 'baseline defect' if baseline else 'fixed', flush=True)


if __name__ == '__main__':
    if sys.argv[1] == 'record':
        record(Path(sys.argv[2]))
        sys.exit(0)
    from .harness import ConformanceContext, ResolvedApp
    if os.environ.get('RUNNER_ENVIRONMENT') != 'github-hosted' or not os.environ.get('DISPLAY'):
        raise SystemExit('Requires an isolated hosted X11 desktop')
    with tempfile.TemporaryDirectory() as tmp:
        root = Path(tmp)
        app = ResolvedApp(sys.argv[1])
        ctx = ConformanceContext(app, 'linux-x86_64', root/'config', root/'work', root/'logs', 60)
        try:
            run(ctx, root, sys.argv[2] == 'baseline')
        finally:
            ctx.stop(force=True)
            app.close()
