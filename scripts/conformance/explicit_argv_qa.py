"""Compare a Windows child's actual argv directly and via released Pebrel -e."""
import json
import os
from pathlib import Path
import subprocess
import sys
import tempfile
import time


def main():
    if sys.argv[1] == 'record':
        path = Path(os.environ['QA_ARGV_DEST'])
        tmp = path.with_suffix('.tmp')
        tmp.write_text(json.dumps(sys.argv[2:]), encoding='utf-8')
        tmp.replace(path)
        return
    assert os.name == 'nt' and os.environ.get('RUNNER_ENVIRONMENT') == 'github-hosted'
    args = ['plain', 'two words', '', 'tail']
    with tempfile.TemporaryDirectory(ignore_cleanup_errors=True) as directory:
        root = Path(directory)
        settings = root / 'pebrel_settings.txt'
        settings.write_text('restore_session=0\nkeep_session=0\nfetch=0\ntray=0\n'
                            'auto_check_updates=0\nai_hooks=0\n', encoding='utf-8')
        child = [sys.executable, str(Path(__file__).resolve()), 'record', *args]
        for label, command in [('direct', child), ('released', [sys.argv[1], '-e', *child])]:
            output = root / (label + '.json')
            env = dict(os.environ, QA_ARGV_DEST=str(output), PEBREL_CONFIG_DIR=directory,
                       NEBULA_CONFIG_DIR=directory)
            proc = subprocess.Popen(command, env=env)
            try:
                deadline = time.monotonic() + 45
                while not output.is_file() and time.monotonic() < deadline:
                    time.sleep(.1)
                observed = json.loads(output.read_text(encoding='utf-8'))
                print(label, json.dumps(observed), flush=True)
                expected = args if label == 'direct' else ['plain', 'two', 'words', 'tail']
                assert observed == expected, (label, expected, observed)
            finally:
                if proc.poll() is None:
                    proc.terminate()
                proc.wait(timeout=10)


if __name__ == '__main__':
    main()
