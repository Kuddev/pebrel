"""Give the Rust test two live process groups on a fresh controlling terminal."""
import os
import pty
import signal
import subprocess


def drive(request, reply):
    signal.signal(signal.SIGTTOU, signal.SIG_IGN)
    jobs = []
    try:
        for _ in range(2):
            jobs.append(subprocess.Popen(['/bin/sleep', '30'], preexec_fn=os.setpgrp))
        for line in request:
            pid = jobs[int(line)].pid
            os.tcsetpgrp(0, pid)
            assert os.tcgetpgrp(0) == pid
            print(os.getpid(), *(p.pid for p in jobs), file=reply, flush=True)
    finally:
        for job in jobs:
            job.kill()
            job.wait(timeout=5)


with os.fdopen(os.dup(0)) as request, os.fdopen(os.dup(1), 'w') as reply:
    pid, master = pty.fork()
    if pid == 0:
        # stderr is attached to the fixture PTY after forkpty; signal any failure by status.
        try:
            drive(request, reply)
        except BaseException:
            os._exit(1)
        os._exit(0)
    _, status = os.waitpid(pid, 0)
    os.close(master)
    raise SystemExit(os.waitstatus_to_exitcode(status))
