"""Run on the isolated OpenSSH test host, in the foreground of its tmux pane."""
import json
import os
from pathlib import Path
import sys


directory = Path(sys.argv[0]).parent
role = Path(sys.argv[0]).name
identity = dict(role=role, pid=os.getpid(), tty=os.ttyname(0), pane=os.environ['TMUX_PANE'])
assert os.tcgetpgrp(0) == os.getpgrp()


def append(stream, record):
    stream.write(json.dumps(record) + '\n')
    stream.flush()


with (directory / 'receipts.jsonl').open('a') as receipts:
    # The reader resolves this fixture-owned transcript from the foreground process's open FD.
    with (directory / ('rollout-' + directory.name + '.jsonl')).open('a') as transcript:
        if role == 'codex':
            append(transcript, {'type': 'event_msg', 'payload': {
                'type': 'agent_message', 'message': 'ready-' + directory.name}})
        append(receipts, dict(identity, event='ready'))
        for line in sys.stdin:
            append(receipts, dict(identity, event='input', text=line.removesuffix('\n')))
