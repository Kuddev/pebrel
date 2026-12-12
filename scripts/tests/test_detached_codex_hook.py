"""Detached Codex commands must deliver only to a verified foreground PTY."""
import base64
import errno
import json
import os
from pathlib import Path
import re
import select
import sys
import tempfile
import time
import unittest

BRIDGE = Path(__file__).resolve().parents[2] / "pebrel_app/res/hooks/remote_bridge.py"
TOKEN = "0123456789abcdef0123456789abcdef"


@unittest.skipUnless(sys.platform == "linux", "requires Linux devpts and procfs")
class DetachedCodexHookTests(unittest.TestCase):
    def run_provider(self, mode):
        import pty

        with tempfile.TemporaryDirectory() as home:
            root = Path(home)
            binary = root / ".local/bin/codex"
            binary.parent.mkdir(parents=True)
            binary.symlink_to("/usr/bin/true" if mode == "wrong_binary" else sys.executable)
            provider = root / "codex"
            provider.write_text(
                "import json, os, subprocess, sys\n"
                "if sys.argv[1] == 'background':\n"
                " raise SystemExit(subprocess.run([sys.executable, __file__, 'child'], process_group=0, timeout=5).returncode)\n"
                "if sys.argv[1] == 'redirected':\n"
                " os.dup2(os.open(os.devnull, os.O_RDONLY), 0)\n"
                "payload = json.dumps({'hook_event_name':'Stop', 'session_id':'test', 'pid':1})\n"
                f"result = subprocess.run([sys.executable, {str(BRIDGE)!r}, 'codex', '--hooks=full'], "
                "input=payload, text=True, capture_output=True, start_new_session=True, timeout=4, check=True)\n"
                "assert not result.stdout and not result.stderr\n",
                encoding="utf-8",
            )
            pid, master = pty.fork()
            if pid == 0:
                os.execve(sys.executable, [sys.executable, str(provider), mode], {
                    "HOME": home, "PATH": os.environ["PATH"], "PEBREL_REMOTE_HOOK_TOKEN": TOKEN,
                })
            output = bytearray()
            try:
                deadline = time.monotonic() + 8
                while time.monotonic() < deadline:
                    if not select.select([master], [], [], 0.1)[0]:
                        continue
                    try:
                        chunk = os.read(master, 65536)
                    except OSError as error:
                        if error.errno == errno.EIO:
                            break
                        raise
                    if not chunk:
                        break
                    output.extend(chunk)
                else:
                    os.kill(pid, 9)
                    self.fail("provider exceeded the PTY read budget")
            finally:
                os.close(master)
                _, status = os.waitpid(pid, 0)
            self.assertEqual(status, 0, output)
            return pid, output

    def test_detached_native_hook_writes_one_frame_to_the_foreground_provider(self):
        pid, output = self.run_provider("foreground")
        match = re.fullmatch(rb"\x1b\]777;nebula-hook;" + TOKEN.encode() + rb";([^\x07]+)\x07", output)
        self.assertIsNotNone(match, output)
        header, payload = base64.b64decode(match[1]).split(b"\n", 1)
        self.assertIn(f"source=codex process={pid}:".encode(), header)
        self.assertIn(b"codex_hooks=full", header)
        self.assertEqual(json.loads(payload)["hook_event_name"], "Stop")

    def test_unverified_or_background_providers_do_not_receive_the_frame(self):
        for mode in ("wrong_binary", "redirected", "background"):
            with self.subTest(mode=mode):
                _, output = self.run_provider(mode)
                self.assertEqual(output, b"")
