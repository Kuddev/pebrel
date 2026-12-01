"""QA-only observations before and after macOS login-shell initialization."""

from __future__ import annotations

import hashlib
import re
import shlex
import time
from pathlib import Path


KEYS = ('LANG', 'LC_ALL', 'LC_CTYPE')
ASSIGN = re.compile(r'(?:^|[;\s])(?:export\s+)?(LANG|LC_ALL|LC_CTYPE)=([^;\s#]+)')
PUBLIC = re.compile(r'(?:C|POSIX|UTF-?8|[a-z]{2}(?:_[A-Z]{2})?(?:\.[uU][tT][fF]-?8)?)\Z')
# $0 identifies the active shell; $SHELL is only an account preference.
SAMPLE = '''printf '%s\\n' "$0" "$$" "${LANG-<unset>}" "${LC_ALL-<unset>}" "${LC_CTYPE-<unset>}"
/usr/bin/locale charmap && LANG=C /usr/bin/locale charmap && LC_ALL=C /usr/bin/locale charmap'''


def profile_facts():
    result = {}
    for name in ('/etc/profile', '/etc/bashrc', '/etc/bashrc_Apple_Terminal', '~/.bash_profile',
                 '~/.bash_login', '~/.profile', '~/.bashrc', '/etc/zshenv', '~/.zshenv'):
        path = Path(name).expanduser()
        if not path.is_file() or path.is_symlink():
            result[name] = {'regular': False}
            continue
        raw = path.read_bytes()
        facts = []
        for i, line in enumerate(raw.decode('utf-8', errors='replace').splitlines(), 1):
            for key, value in ASSIGN.findall(line.partition('#')[0]):
                value = value.strip('\"\'')
                facts.append([i, key, value if PUBLIC.fullmatch(value) else '<expression>'])
        result[name] = {'sha256': hashlib.sha256(raw).hexdigest(), 'assignments': facts}
    return result


def reading(text):
    shell, pid, *values = text.splitlines()
    if len(values) != 6 or not pid.isdecimal():
        raise ValueError('incomplete locale sample')
    def safe(s):
        return s if s in ('', '<unset>', 'US-ASCII', 'ANSI_X3.4-1968') or PUBLIC.fullmatch(s) else '<other>'
    return {'shell': Path(shell).name, 'pid': int(pid),
            'selectors': dict(zip(KEYS, map(safe, values[:3]))),
            'charmaps': dict(zip(('default', 'lang_c', 'lc_all_c'), map(safe, values[3:])))}


def sample(ctx, root):
    def child(argv):
        reply = ctx.api('pane.exec', {'window_id': ctx.window_id, 'pane_id': ctx.pane_id, 'argv': argv})
        if not reply['success'] or reply['exit_code'] != 0:
            raise RuntimeError('locale probe child failed')
        return reading(reply['stdout'])

    # A synthetic private tab writes only these fields; do not scrape its transcript.
    script, receipt = root / 'sample.sh', root / 'login.txt'
    script.write_text(SAMPLE + '\n', encoding='utf-8')
    ctx.prompt(f'. {shlex.quote(str(script))} > {shlex.quote(str(receipt))}')
    for _ in range(100):
        if receipt.exists() and len(receipt.read_text().splitlines()) == 8:
            break
        time.sleep(.1)
    return {'direct_sh': child(['/bin/sh', '-c', SAMPLE]),
            'bash_no_profile': child(['/bin/bash', '--noprofile', '--norc', '-lic', SAMPLE]),
            'bash_login': child(['/bin/bash', '-lic', SAMPLE]),
            'live_login': reading(receipt.read_text()), 'startup_files': profile_facts()}
