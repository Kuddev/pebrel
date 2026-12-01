"""Compare descendant lock owners with the kernel foreground group on a private PTY."""
import json
import os
import pty
import select
import signal
import subprocess
import sys
import tempfile
from pathlib import Path


def compare(root):
    os.chdir(root)
    signal.signal(signal.SIGTTOU, signal.SIG_IGN)
    exe = root / 'agy'
    source = '#include <fcntl.h>\n#include <unistd.h>\nint main(int n,char**v){if(n!=2||open(v[1],O_CREAT|O_RDONLY,0600)<0)return 1;if(write(1,"R",1)!=1)return 2;for(;;)pause();}\n'
    subprocess.run(['cc', '-Wall', '-Werror', '-x', 'c', '-', '-o', exe], input=source, text=True, check=True)
    jobs = []
    try:
        for label in ['A', 'B']:
            proc = subprocess.Popen([exe, root / (label + '.lock')], process_group=0, stdout=subprocess.PIPE)
            jobs.append(proc)
            assert select.select([proc.stdout], [], [], 10)[0] and proc.stdout.read(1) == b'R'
        results = []
        for current in jobs:
            os.tcsetpgrp(0, current.pid)
            foreground = os.tcgetpgrp(0)
            assert foreground == current.pid
            pids = ','.join(str(p.pid) for p in jobs)
            # Both live named children match the candidate's descendant filter.
            raw = subprocess.check_output(['/usr/sbin/lsof', '-n', '-P', '-a', '-p', pids, '-F0pfn'], timeout=10)
            owners = {}
            for field in raw.split(b'\0'):
                field = field.lstrip(b'\n')
                if field.startswith(b'p'):
                    owner = int(field[1:])
                if field in [b'n' + os.fsencode(root / (key + '.lock')) for key in ['A','B']]:
                    owners[owner] = Path(os.fsdecode(field[1:])).stem
            assert set(owners) == {p.pid for p in jobs}
            selected = [owners[p.pid] for p in jobs if os.getpgid(p.pid) == foreground]
            assert selected == [owners[current.pid]]
            results.append({'foreground': owners[current.pid], 'descendantLocks': sorted(owners.values()), 'foregroundLocks': selected})
        (root / 'result.json').write_text(json.dumps(results, indent=2) + '\n')
    finally:
        for job in jobs:
            job.kill();job.wait(timeout=5)


if __name__ == '__main__':
    with tempfile.TemporaryDirectory() as temp:
        root = Path(temp).resolve()
        pid, master = pty.fork()
        if pid == 0:
            try:
                compare(root)
            except BaseException as error:
                (root / 'error.txt').write_text(repr(error));os._exit(1)
            os._exit(0)
        _, status = os.waitpid(pid, 0)
        os.close(master)
        if status:
            raise RuntimeError((root / 'error.txt').read_text() if (root / 'error.txt').exists() else status)
        Path(sys.argv[1]).write_bytes((root / 'result.json').read_bytes())
