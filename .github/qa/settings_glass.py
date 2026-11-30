"""Photograph the actual X11 Settings window with four isolated configurations."""
import csv
import io
import json
import os
from pathlib import Path
import re
import signal
import subprocess
import sys
import tempfile
import time

from PIL import Image, ImageGrab


def command(*args):
    return subprocess.check_output(args, text=True, timeout=8).rstrip('\r\n')


def geometry(wid):
    info = command('xwininfo', '-id', wid)
    return tuple(int(re.search(key + r':\s*(-?\d+)', info)[1]) for key in
                 ['Absolute upper-left X', 'Absolute upper-left Y', 'Width', 'Height'])


def words_from_tsv(tsv):
    return [(r['text'].casefold().strip(' .:'), int(r['left']), int(r['top']),
             int(r['width']), int(r['height']))
            for r in csv.DictReader(io.StringIO(tsv), delimiter='\t', quoting=csv.QUOTE_NONE)
            if (r.get('text') or '').strip()]


def screenshot(wid, path):
    x, y, width, height = geometry(wid)
    if width < 900 or height < 600:
        raise RuntimeError(f'unexpected client area: {width}x{height}')
    ImageGrab.grab((x, y, x + width, y + height), xdisplay=os.environ['DISPLAY']).save(path)
    tsv = command('tesseract', str(path), 'stdout', '-l', 'eng', '--psm', '11', 'tsv')
    return words_from_tsv(tsv)


def select(wid, target, frame, required=True):
    for _ in range(6):
        words = screenshot(wid, frame)
        for text, x, y, w, h in words:
            if text == target and x < 245:
                command('xdotool', 'mousemove', '--window', wid, str(x + w // 2), str(y + h // 2), 'click', '1')
                time.sleep(0.6)
                return True
        time.sleep(0.4)
    if required:
        raise RuntimeError(f'{target} missing from native settings sidebar: {words}')
    return False


def appearance_rail(words):
    # The verified 1150x800 captures put Network at y=461 when collapsed,
    # and y=612 after the five Appearance rows expand. The bright wallpaper
    # obscures the OCR of the upper labels, but leaves this lower anchor.
    for text, x, y, *_ in words:
        if text == 'network' and x < 245:
            if abs(y - 461) <= 12:
                return 'collapsed'
            if abs(y - 612) <= 12:
                return 'expanded'
    return None


def select_bright_background(wid, frame):
    if geometry(wid)[2:] != (1150, 800):
        raise RuntimeError('the reference coordinates require a 1150x800 client')
    for _ in range(6):
        rail = appearance_rail(screenshot(wid, frame))
        if rail == 'expanded':
            command('xdotool', 'mousemove', '--window', wid, '150', '356', 'click', '1')
            return
        if rail == 'collapsed':
            command('xdotool', 'mousemove', '--window', wid, '134', '203', 'click', '1')
        time.sleep(0.5)
    raise RuntimeError('could not establish the expanded rail from the visible Network row')


def observe(binary, out, theme, enabled, wallpaper):
    case = f'{theme}-{"on" if enabled else "off"}'
    with tempfile.TemporaryDirectory() as directory:
        home = Path(directory)
        config = home / 'config'
        config.mkdir()
        opts = f'theme={theme}\nlocale=en\nfollow_system_theme=false\ntabs_position=sidebar\n'
        if enabled:
            opts += f'background_image={wallpaper}\nbackground_image_opacity=1.0\nbackground_image_cover_chrome=true\n'
        (config / 'pebrel_settings.txt').write_text(opts, encoding='utf-8')
        env = dict(os.environ, HOME=str(home), PEBREL_CONFIG_DIR=str(config), XDG_CONFIG_HOME=str(home/'xdg'),
                   XDG_DATA_HOME=str(home/'data'), XDG_CACHE_HOME=str(home/'cache'), XDG_SESSION_TYPE='x11')
        env.pop('WAYLAND_DISPLAY', None)
        app = subprocess.Popen([binary], cwd=home, env=env, start_new_session=True)
        try:
            limit = time.monotonic() + 40
            while time.monotonic() < limit and app.poll() is None:
                result = subprocess.run(['xdotool', 'search', '--onlyvisible', '--pid', str(app.pid)],
                                        text=True, capture_output=True)
                candidates = [(w*h, win) for win in result.stdout.splitlines()
                              for _, _, w, h in [geometry(win)] if w >= 480 and h >= 300]
                if candidates:
                    wid = max(candidates)[1]
                    break
                time.sleep(0.3)
            else:
                raise RuntimeError(f'{case}: no visible window belonging to PID {app.pid}')
            frame = out / (case + '.png')
            command('xdotool', 'windowsize', '--sync', wid, '1150', '800', 'windowmove', wid, '40', '50',
                    'windowactivate', '--sync', wid)
            for _ in range(15):
                if screenshot(wid, frame):
                    break
                time.sleep(0.4)
            else:
                raise RuntimeError(f'{case}: no text appeared in the native client before the shortcut')
            command('xdotool', 'key', '--clearmodifiers', 'ctrl+comma')
            time.sleep(1)
            if theme == 'NordLight' and enabled:
                select_bright_background(wid, frame)
            else:
                for _ in range(2):
                    if select(wid, 'background', frame, required=False):
                        break
                    select(wid, 'appearance', frame)
                else:
                    select(wid, 'background', frame)
            command('xdotool', 'mousemove', '1500', '950')
            time.sleep(0.8)
            words = screenshot(wid, frame)
            content = [w[0] for w in words if w[1] > 255]
            if not any(a.strip("‘'") == 'custom' and b.strip(".'") == 'background'
                       for a, b in zip(content, content[1:])):
                raise RuntimeError(f'{case}: background settings missing from content: {content}')
            return {'case': case, 'theme': theme, 'wallpaper': enabled, 'pid': app.pid,
                    'clientWindow': wid, 'content': content, 'image': frame.name}
        finally:
            if app.poll() is None:
                os.killpg(app.pid, signal.SIGTERM)
                try:
                    app.wait(timeout=6)
                except subprocess.TimeoutExpired:
                    os.killpg(app.pid, signal.SIGKILL)
                    app.wait()


def main():
    binary, out = map(lambda arg: Path(arg).resolve(), sys.argv[1:3])
    wallpaper = out / 'fixture.png'
    fixture = Image.new('RGB', (4, 2))
    fixture.putdata([(25, 48, 104), (84, 172, 193), (189, 89, 115), (208, 174, 53),
                     (83, 167, 101), (52, 49, 118), (191, 125, 84), (69, 125, 161)])
    fixture.resize((1100, 800), Image.Resampling.BILINEAR).save(wallpaper)
    results = []
    for theme in ('Nord', 'NordLight'):
        for enabled in (False, True):
            if '--bright-on-only' in sys.argv[3:] and (theme != 'NordLight' or not enabled):
                continue
            results.append(observe(binary, out, theme, enabled, wallpaper))
            (out / 'captures.json').write_text(json.dumps(results, indent=2) + '\n', encoding='utf-8')


if __name__ == '__main__':
    main()
