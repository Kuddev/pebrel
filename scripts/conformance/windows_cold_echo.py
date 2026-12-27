"""Replay a single initial command in each fresh, contained Windows launch."""
import hashlib
import json
import os
from pathlib import Path
import sys
import tempfile
import time

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
from conformance.harness import ConformanceContext, ResolvedApp, require
from conformance.cases import boot


class FirstRead(ConformanceContext):
    first_nonempty = None

    def read(self, *args, **kwargs):
        reply = super().read(*args, **kwargs)
        if self.first_nonempty is None and reply['text'].strip():
            self.first_nonempty = classify(reply)
        return reply


def classify(reply):
    text = reply['text'].strip()
    return dict(length=len(text), arrow=text.endswith('❯'), echo='Write-Output' in text,
                result='NEBULA_ECHO_OK' in text, state=reply['task_state'])


def run_once(app, round_no):
    with tempfile.TemporaryDirectory(prefix='fresh-shell-') as tmp:
        root = Path(tmp)
        ctx = FirstRead(app, 'windows-x86_64', root/'cfg', root/'work', root/'logs')
        ctx.prepare()
        try:
            ctx.start()
            b = boot.run(ctx)
            require(ctx.shell in ['pwsh','powershell'], 'expected the Windows default shell')
            started = time.monotonic()
            ctx.prompt(ctx.marker_command('NEBULA_ECHO_', 'OK'))
            def elapsed():
                return round((time.monotonic()-started)*1000, 1)
            receipt = elapsed()
            echoed = None
            while True:
                actual = classify(ctx.read(lines=160))
                current = elapsed()
                if actual['echo'] and echoed is None:
                    echoed = current
                if actual['result'] or current > 10000:
                    break
                time.sleep(0.05)
            return dict(index=round_no, initial=ctx.first_nonempty, boot_ms=b['startup_ms'],
                        shell=ctx.shell, receipt_ms=receipt, first_echo_ms=echoed,
                        result_ms=current if actual['result'] else None, last=actual)
        finally:
            ctx.stop(force=True)


def main():
    require(os.name == 'nt', 'Windows only')
    source = Path('diagnostic-runtime/pebrel.exe')
    with source.open('rb') as f:
        sha = hashlib.file_digest(f, 'sha256').hexdigest()
    app = ResolvedApp(source)
    results = []
    output = Path('diagnostic-output/initial-input.json')
    output.parent.mkdir(exist_ok=True)
    try:
        for i in range(12):
            item = run_once(app, i)
            print(json.dumps(item), flush=True)
            results.append(item)
            output.write_text(json.dumps(dict(sha256=sha, data=results), indent=2), encoding='utf8')
        require(all(item['result_ms'] is not None for item in results), 'missing initial result')
    finally:
        app.close()


if __name__ == '__main__':
    main()
