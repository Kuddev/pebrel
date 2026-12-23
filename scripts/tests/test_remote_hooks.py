"""Real PTY delivery and transactional SSH file-adapter regressions."""
import base64
import errno
import importlib.util
import io
import json
import os
from pathlib import Path
import re
import select
import subprocess
import sys
import tempfile
import time
import unittest
from unittest.mock import patch

ASSETS = Path(__file__).resolve().parents[2] / "pebrel_app/res/hooks"
TOKEN = "0123456789abcdef0123456789abcdef"


def module(name):
    spec = importlib.util.spec_from_file_location(name, ASSETS / (name + ".py"))
    result = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(result)
    return result


def wait_for_provider(pid, deadline):
    # Closing the last slave fd can signal PTY EOF before the child is waitable.
    while True:
        waited, status = os.waitpid(pid, os.WNOHANG)
        if waited == pid:
            return status
        remaining = deadline - time.monotonic()
        if remaining <= 0:
            return None
        time.sleep(min(0.01, remaining))


@unittest.skipUnless(os.name == "posix", "remote adapter targets POSIX SSH hosts")
class RemoteHooksTests(unittest.TestCase):
    def setUp(self):
        self.tmp = tempfile.TemporaryDirectory(prefix="pebrel-remote-hooks-")
        self.addCleanup(self.tmp.cleanup)
        # macOS exposes its temporary directory through a system symlink.
        # Ordinary fixture paths must exercise transactions, while redirection
        # is supplied explicitly by the negative tests below.
        self.root = Path(self.tmp.name).resolve()
        env = {"HOME": str(self.root), "PATH": os.environ["PATH"], "SHELL": "/bin/bash",
               "XDG_DATA_HOME": str(self.root / "data"), "XDG_CACHE_HOME": str(self.root / "cache"),
               "PEBREL_REMOTE_HOOK_TOKEN": TOKEN}
        self.environment = patch.dict(os.environ, env, clear=True)
        self.environment.start()
        self.addCleanup(self.environment.stop)

    def test_disabled_ssh_snapshot_skips_other_files_and_probes_only_for_automatic_setup(self):
        adapter = module("remote_files")
        root, paths = adapter.locations()
        root.mkdir(parents=True)
        paths["disabled"].touch()
        paths["codex_config"].parent.mkdir()
        paths["codex_config"].write_bytes(b"\xff")
        with patch.object(adapter, "find_program") as find, patch.object(adapter, "capture") as capture:
            result = adapter.snapshot(automatic=True)
            self.assertEqual(list(result["files"]), ["disabled"])
            self.assertEqual(result["providers"], {})
            find.assert_not_called()
            capture.assert_not_called()
            with self.assertRaises(UnicodeDecodeError):
                adapter.snapshot()
            paths["codex_config"].unlink()
            self.assertTrue(adapter.snapshot()["providers"]["codex"])
            find.assert_called_once_with("codex")

    def test_ssh_without_codex_configuration_skips_launcher_search(self):
        adapter = module("remote_files")
        with patch.object(adapter, "find_program", return_value=None) as find:
            self.assertFalse(adapter.snapshot(automatic=True)["providers"]["codex"])
            find.assert_not_called()
            self.assertFalse(adapter.snapshot(detect_codex=True)["providers"]["codex"])
            find.assert_called_once_with("codex")

    def test_detached_claude_hook_returns_one_authenticated_terminal_sequence(self):
        for event in ["PermissionRequest", "StopFailure"]:
            payload = {"hook_event_name": event, "session_id": "fixture", "error": "unknown"}
            result = subprocess.run(
                [sys.executable, str(ASSETS / "remote_bridge.py"), "claude"],
                input=json.dumps(payload), capture_output=True, text=True,
                start_new_session=True, timeout=8, check=True,
            )
            self.assertEqual(result.stderr, "")
            response = json.loads(result.stdout)
            self.assertEqual(list(response), ["terminalSequence"])
            frame = response["terminalSequence"]
            self.assertTrue(frame.startswith("\x1b]777;nebula-hook;" + TOKEN + ";"))
            self.assertTrue(frame.endswith("\x07"))
            header, body = base64.b64decode(frame.split(";", 3)[3][:-1]).split(b"\n", 1)
            self.assertTrue(header.startswith(b"nebula-hook/1 source=claude"))
            body = json.loads(body)
            self.assertEqual(body["hook_event_name"], event)
            self.assertEqual(body["session_id"], "fixture")
            self.assertEqual(body["error"], "unknown")
            self.assertGreater(body["bridge_sequence"], 0)
        with patch.dict(os.environ, {"PEBREL_REMOTE_HOOK_TOKEN": "invalid"}):
            rejected = subprocess.run(
                [sys.executable, str(ASSETS / "remote_bridge.py"), "claude"],
                input=json.dumps(payload), capture_output=True, text=True,
                start_new_session=True, timeout=8, check=True,
            )
        self.assertEqual(rejected.stdout, "")

    def test_stdout_fallback_requires_claude_and_no_controlling_terminal(self):
        bridge = module("remote_bridge")
        for source, error in [("codex", errno.ENXIO), ("pi", errno.ENXIO),
                              ("opencode", errno.ENXIO), ("claude", errno.EACCES)]:
            with self.subTest(source=source, error=error), patch.object(
                bridge.os, "open", side_effect=OSError(error, "unavailable")
            ), patch.object(bridge.sys, "stdout", io.StringIO()) as output:
                with self.assertRaises(OSError):
                    bridge.write_terminal(b"\x07", source)
                self.assertEqual(output.getvalue(), "")

    def test_claude_with_controlling_terminal_does_not_duplicate_stdout(self):
        bridge = module("remote_bridge")
        with patch.object(bridge.os, "open", return_value=42), patch.object(
            bridge.os, "close"
        ), patch.object(bridge.select, "select", return_value=([], [42], [])), patch.object(
            bridge.os, "write", return_value=1
        ) as write, patch.object(bridge.sys, "stdout", io.StringIO()) as output:
            bridge.write_terminal(b"\x07", "claude")
            write.assert_called_once_with(42, b"\x07")
            self.assertEqual(output.getvalue(), "")

    def test_pty_eof_waits_for_exit_status_within_the_original_deadline(self):
        with patch.object(os, "waitpid", side_effect=[(0, 0), (42, 256)]), patch.object(
            time, "monotonic", return_value=5
        ), patch.object(time, "sleep"):
            self.assertEqual(wait_for_provider(42, 6), 256)
        with patch.object(os, "waitpid", return_value=(0, 0)), patch.object(
            time, "monotonic", return_value=6
        ), patch.object(time, "sleep", side_effect=AssertionError("deadline exceeded")):
            self.assertIsNone(wait_for_provider(42, 6))

    @unittest.skipUnless(sys.platform == "linux", "requires Linux procfs and a devpts terminal")
    def test_detached_claude_session_end_reaches_its_foreground_terminal(self):
        import pty

        provider = self.root / "claude"
        bridge = ASSETS / "remote_bridge.py"
        provider.write_text(
            "import json, os, subprocess, sys\n"
            "if sys.argv[1] == 'background':\n"
            " raise SystemExit(subprocess.run([sys.executable, __file__, 'worker'], process_group=0, timeout=5).returncode)\n"
            "if sys.argv[1] == 'redirected':\n"
            " fd = os.open(os.devnull, os.O_RDONLY)\n"
            " os.dup2(fd, 0)\n"
            " os.close(fd)\n"
            "payload = json.dumps({'hook_event_name': 'SessionEnd', 'session_id': 'fixture', 'pid': 1})\n"
            f"result = subprocess.run([sys.executable, {str(bridge)!r}, 'claude'], input=payload, "
            "text=True, capture_output=True, start_new_session=True, check=True, timeout=4)\n"
            # Claude ignores the terminalSequence response during SessionEnd.
            "print('response=' + ('fallback' if result.stdout else 'empty'))\n"
        )
        for mode in ("foreground", "redirected", "background"):
            with self.subTest(mode=mode):
                pid, master = pty.fork()
                if pid == 0:
                    os.execv(sys.executable, [sys.executable, str(provider), mode])
                output = bytearray()
                status = None
                try:
                    deadline = time.monotonic() + 6
                    while time.monotonic() < deadline:
                        if select.select([master], [], [], 0.1)[0]:
                            try:
                                part = os.read(master, 65536)
                            except OSError as error:
                                if error.errno != errno.EIO:
                                    raise
                                break
                            if not part:
                                break
                            output.extend(part)
                    status = wait_for_provider(pid, deadline)
                    self.assertIsNotNone(status, "provider did not finish within the PTY budget")
                    self.assertEqual(status, 0, output)
                finally:
                    os.close(master)
                    if status is None:
                        try:
                            os.kill(pid, 9)
                        except ProcessLookupError:
                            pass
                        os.waitpid(pid, 0)
                frames = re.findall(
                    rb"\x1b\]777;nebula-hook;" + TOKEN.encode() + rb";([^\x07]+)\x07", output
                )
                if mode != "foreground":
                    self.assertEqual(frames, [])
                    self.assertIn(b"response=fallback", output)
                    continue
                self.assertEqual(len(frames), 1, output)
                header, body = base64.b64decode(frames[0]).split(b"\n", 1)
                self.assertTrue(header.startswith(f"nebula-hook/1 source=claude process={pid}:".encode()))
                self.assertEqual(json.loads(body)["hook_event_name"], "SessionEnd")
                self.assertIn(b"response=empty", output)

    @unittest.skipUnless(sys.platform == "linux", "relies on the Linux TTY write lock")
    def test_routed_frame_is_not_split_by_another_terminal_writer(self):
        import pty
        import threading
        import tty

        bridge = module("remote_bridge")
        master, slave = pty.openpty()
        self.addCleanup(os.close, master)
        self.addCleanup(os.close, slave)
        tty.setraw(slave)
        path = os.ttyname(slave)
        route = {"tty": path, "device": os.stat(path).st_rdev}
        # Stands in for the multiplexer server, which repaints the same PTY.
        repaint = subprocess.Popen(
            [sys.executable, "-c",
             ("import os, sys\n"
              "fd = os.open(sys.argv[1], os.O_WRONLY | os.O_NONBLOCK | os.O_NOCTTY)\n"
              "while True:\n"
              "    try:\n"
              "        os.write(fd, b'\\x1b[m')\n"
              "    except BlockingIOError:\n"
              "        pass\n"),
             path])
        self.addCleanup(repaint.wait)
        self.addCleanup(repaint.kill)
        output = bytearray()
        stop = threading.Event()

        def drain():
            while not stop.is_set():
                if select.select([master], [], [], 0.05)[0]:
                    output.extend(os.read(master, 4096))
                    time.sleep(0.001)

        reader = threading.Thread(target=drain)
        reader.start()
        self.addCleanup(reader.join)
        self.addCleanup(stop.set)
        deadline = time.monotonic() + 2
        while b"\x1b[m" not in output:
            self.assertLess(time.monotonic(), deadline)
            time.sleep(0.01)
        frame = b"\x1b]777;nebula-hook;" + b"A" * 60000 + b"\x07"
        for _ in range(5):
            bridge.write_terminal(frame, "claude", route)
        deadline = time.monotonic() + 2
        while output.count(b"\x07") < 5 and time.monotonic() < deadline:
            time.sleep(0.01)
        self.assertEqual(output.count(frame), 5)

    @unittest.skipUnless(os.name == "posix", "needs a POSIX PTY")
    def test_routed_frame_to_a_stalled_terminal_still_times_out(self):
        import pty
        import signal

        bridge = module("remote_bridge")
        master, slave = pty.openpty()
        self.addCleanup(os.close, master)
        self.addCleanup(os.close, slave)
        path = os.ttyname(slave)
        route = {"tty": path, "device": os.stat(path).st_rdev}
        previous = signal.getsignal(signal.SIGALRM)
        started = time.monotonic()
        with self.assertRaises(TimeoutError):
            bridge.write_terminal(b"A" * (1024 * 1024), "claude", route)
        self.assertLess(time.monotonic() - started, 2)
        self.assertEqual(signal.getsignal(signal.SIGALRM), previous)
        self.assertEqual(signal.getitimer(signal.ITIMER_REAL), (0.0, 0.0))

    def test_claude_partial_terminal_frame_is_cancelled_without_stdout_retry(self):
        bridge = module("remote_bridge")
        writes = []

        def write(fd, value):
            writes.append(value)
            return 2 if len(writes) == 1 else len(value)

        with patch.object(bridge.os, "open", return_value=5), patch.object(
            bridge.os, "close"
        ), patch.object(bridge.os, "write", write), patch.object(
            bridge.select, "select", side_effect=[([], [5], []), ([], [], []), ([], [5], [])]
        ), patch.object(bridge.sys, "stdout", io.StringIO()) as output:
            with self.assertRaises(TimeoutError):
                bridge.write_terminal(b"\x1b]777;partial\x07", "claude")
            self.assertEqual(writes[-1], b"\x18")
            self.assertEqual(output.getvalue(), "")

    def test_discovery_finds_nvm_cli_and_its_interpreter_without_login_path(self):
        files = module("remote_files")
        bindir = self.root / ".nvm/versions/node/v24.18.0/bin"
        bindir.mkdir(parents=True)
        node = bindir / "node"
        node.write_text("#!/bin/sh\nprintf 'hooks stable true\\n'\n")
        node.chmod(0o700)
        cli = bindir / "codex"
        cli.write_text("#!/usr/bin/env node\n")
        cli.chmod(0o700)
        with patch.dict(os.environ, {"PATH": "/usr/bin:/bin"}):
            self.assertEqual(files.find_program("codex"), str(cli))
            self.assertEqual(files.capture(str(cli), "features", "list"), "hooks stable true\n")
            configured = self.root / "bin"
            configured.mkdir()
            preferred = configured / "codex"
            preferred.write_text("#!/bin/sh\n")
            preferred.chmod(0o700)
            with patch.dict(os.environ, {"PATH": str(configured)}):
                self.assertEqual(files.find_program("codex"), str(preferred))

    def test_initial_wsl_codex_launch_is_detected_before_its_config_directory_exists(self):
        adapter = module("remote_files")
        binary = self.root / "bin/codex"
        binary.parent.mkdir()
        binary.write_text("#!/bin/sh\nprintf '%s\\n' \"$1\"\n")
        binary.chmod(0o700)
        with patch.dict(os.environ, {"PATH": str(binary.parent)}):
            self.assertFalse(adapter.snapshot()["providers"]["codex"])
            first = adapter.snapshot(detect_codex=True)
            self.assertTrue(first["providers"]["codex"])
            self.assertEqual(first["codex_version"], "--version\n")
            self.assertEqual(first["codex_features"], "features\n")
        self.assertFalse((self.root / ".codex").exists())

    def test_compare_and_swap_does_not_overwrite_concurrent_user_edit(self):
        files = module("remote_files")
        snapshot = files.snapshot()
        root, paths = files.locations()
        paths["claude"].parent.mkdir(parents=True)
        paths["claude"].write_text("user change")
        plan = [{"name": "claude", "expected": snapshot["files"]["claude"]["sha256"], "content": "new"}]
        with self.assertRaisesRegex(ValueError, "changed during setup"):
            files.apply(plan)
        self.assertEqual(paths["claude"].read_text(), "user change")

    def test_transaction_rolls_back_only_its_writes(self):
        files = module("remote_files")
        real_replace = files.replace
        root, paths = files.locations()
        def replace(path, content, executable=False):
            if path == paths["bridge.py"]:
                raise OSError("fixture write failure")
            real_replace(path, content, executable)
        plan = [{"name": name, "expected": None, "content": "new"} for name in ["pebrel-hook", "bridge.py"]]
        with patch.object(files, "replace", replace), self.assertRaises(OSError):
            files.apply(plan)
        self.assertFalse(paths["pebrel-hook"].exists())
        self.assertFalse(paths["bridge.py"].exists())

    def test_unknown_name_and_symlink_cannot_redirect_writes(self):
        files = module("remote_files")
        with self.assertRaises(ValueError):
            files.apply([{"name": "../outside", "expected": None, "content": "bad"}])
        root, paths = files.locations()
        outside = self.root / "outside"
        outside.write_text("preserve")
        paths["bridge.py"].symlink_to(outside)
        with self.assertRaises(ValueError):
            files.apply([{"name": "bridge.py", "expected": None, "content": "bad"}])
        self.assertEqual(outside.read_text(), "preserve")

    def test_symlinked_integration_directory_cannot_redirect_writes(self):
        files = module("remote_files")
        root, paths = files.locations()
        outside = self.root / "outside"
        outside.mkdir()
        root.parent.mkdir(parents=True)
        root.symlink_to(outside, target_is_directory=True)
        with self.assertRaisesRegex(ValueError, "symbolic link"):
            files.apply([{"name": "bridge.py", "expected": None, "content": "bad"}])
        self.assertEqual(list(outside.iterdir()), [])

    def test_bsd_ancestry_recognizes_interpreted_provider_without_trusting_other_arguments(self):
        bridge = module("remote_bridge")
        prefix = "400 Sat Sep 19 12:00:00 2026 "
        for source, command in [
            ("codex", "/usr/bin/python3 /private/var/fixture/codex"),
            ("claude", "/usr/bin/node /opt/modules/@anthropic-ai/claude-code/cli.js"),
            ("pi", "/usr/bin/node /opt/modules/pi-coding-agent/dist/cli.js"),
        ]:
            def ps_output(args, **kwargs):
                observed = command if "args=" in args else command.split()[0]
                return (prefix + observed).encode()
            with self.subTest(source=source), patch.object(bridge.os, "getppid", return_value=500), patch.object(bridge.Path, "read_text", side_effect=FileNotFoundError), patch.object(bridge.subprocess, "check_output", side_effect=ps_output):
                self.assertRegex(bridge.process_identity(source), r"^500:[a-f0-9]{16}$")
        row = b"1 Sat Sep 19 12:00:00 2026 /usr/bin/python3 worker.py unrelated codex"
        with patch.object(bridge.os, "getppid", return_value=500), patch.object(bridge.Path, "read_text", side_effect=FileNotFoundError), patch.object(bridge.subprocess, "check_output", return_value=row):
            self.assertIsNone(bridge.process_identity("codex"))

    def test_installed_launcher_delivers_native_stdin_over_real_controlling_tty(self):
        import pty
        provider = self.root / "codex"
        bridge = ASSETS / "remote_bridge.py"
        # Parent ancestry supplies process identity, never a PID from JSON.
        provider.write_text(
            "import json, subprocess, sys\n"
            f"bridge={str(bridge)!r}\n"
            "for event in ['SessionStart','UserPromptSubmit','PermissionRequest','PreToolUse','Stop']:\n"
            " p={'hook_event_name':event,'session_id':'main','turn_id':'turn','pid':1, 'transcript_path':'/home/user/.codex/sessions/rollout-date-0199a213-c2a4-7cf5-8f6b-d746fbb6e86c.jsonl'}\n"
            " if event == 'PreToolUse': p.update(tool_name='request_user_input',tool_input={'questions':[{'id':'scope','question':'Which scope?'}]})\n"
            " if event == 'Stop': p['last_assistant_message']='x'*70000\n"
            " subprocess.run([sys.executable,bridge,'codex','--hooks=full'],input=json.dumps(p).encode(),check=True)\n"
        )
        pid, master = pty.fork()
        if pid == 0:
            os.execv(sys.executable, [sys.executable, str(provider)])
        output = b""
        try:
            deadline = time.monotonic() + 8
            while time.monotonic() < deadline:
                if select.select([master], [], [], 0.1)[0]:
                    try:
                        part = os.read(master, 65536)
                    except OSError:
                        break
                    if not part:
                        break
                    output += part
            waited, status = os.waitpid(pid, 0)
            self.assertEqual(status, 0, output.decode(errors="replace"))
        finally:
            os.close(master)
        envelopes = re.findall(rb"\x1b\]777;nebula-hook;" + TOKEN.encode() + rb";([^\x07]+)\x07", output)
        self.assertEqual(len(envelopes), 5, output[:2000])
        decoded = [base64.b64decode(value).split(b"\n", 1) for value in envelopes]
        for header, payload in decoded:
            self.assertIn(f"process={pid}:".encode(), header)
            self.assertIn(b"codex_hooks=full", header)
            self.assertLessEqual(len(header) + len(payload) + 1, 65536)
        payloads = [json.loads(payload) for _, payload in decoded]
        self.assertEqual([p["bridge_sequence"] for p in payloads], [1, 2, 3, 4, 5])
        self.assertEqual(payloads[3]["tool_input"]["questions"][0]["question"], "Which scope?")
        self.assertEqual(payloads[-1]["hook_event_name"], "Stop")
        self.assertEqual(payloads[-1]["transcript_path"], payloads[0]["transcript_path"])
        self.assertNotIn("last_assistant_message", payloads[-1])

    def test_completion_results_in_oversized_events_use_the_remaining_wire_budget(self):
        bridge = module("remote_bridge")
        cases = [
            ("claude", False, {"hook_event_name": "Stop"}, "last_assistant_message"),
            ("codex", True, {"hook_event_name": "Stop"}, "last_assistant_message"),
            ("codex", False, {"type": "agent-turn-complete"}, "last-assistant-message"),
            ("pi", False, {"kind": "done", "stop_reason": "stop"}, "message"),
            ("opencode", False, {"kind": "done", "outcome": "failed"}, "message"),
        ]
        for source, native, event, key in cases:
            for copies, fits in [(1, True), (16000, True), (30000, False)]:
                with self.subTest(source=source, native=native, copies=copies):
                    answer = "中" * copies
                    payload = {**event, key: answer, "unused": "z" * 70000}
                    with patch.object(bridge, "write_terminal") as write:
                        bridge.send(source, native, "--hooks=full", payload, TOKEN, owner="42:1")
                    frame = write.call_args.args[0]
                    envelope = base64.b64decode(frame.split(b";", 3)[3][:-1])
                    self.assertLessEqual(len(envelope), bridge.MAX_ENVELOPE)
                    body = json.loads(envelope.split(b"\n", 1)[1])
                    self.assertNotIn("unused", body)
                    for field, value in event.items():
                        self.assertEqual(body[field], value)
                    if fits:
                        self.assertEqual(body.get(key), answer)
                        self.assertNotIn("pebrel_truncated_output", body)
                    else:
                        self.assertNotIn(key, body)
                        self.assertEqual(body["pebrel_truncated_output"], answer[:4000])

    def test_cli_cannot_supply_its_own_preview_or_displace_the_completion_edge(self):
        bridge = module("remote_bridge")
        for extra in [{}, {"transcript_path": "p" * 65000, "last_assistant_message": "x" * 80000}]:
            payload = {"hook_event_name": "Stop", "pebrel_truncated_output": "fake", **extra}
            with patch.object(bridge, "write_terminal") as write:
                bridge.send("claude", False, "", payload, TOKEN, owner="42:1")
            envelope = base64.b64decode(write.call_args.args[0].split(b";", 3)[3][:-1])
            self.assertLessEqual(len(envelope), bridge.MAX_ENVELOPE)
            body = json.loads(envelope.split(b"\n", 1)[1])
            self.assertNotIn("pebrel_truncated_output", body)
            self.assertEqual(body["hook_event_name"], "Stop")

    def test_oversized_claude_events_preserve_valid_prompt_identity_separately_from_turn(self):
        bridge = module("remote_bridge")
        for prompt in ["valid-id", "x" * 129, "", 42]:
            payload = {"hook_event_name": "Stop", "prompt_id": prompt, "turn_id": "turn",
                       "unused": "z" * 70000}
            with patch.object(bridge, "write_terminal") as write:
                bridge.send("claude", False, "", payload, TOKEN, owner="42:1")
            frame = base64.b64decode(write.call_args.args[0].split(b";", 3)[3][:-1])
            body = json.loads(frame.split(b"\n", 1)[1])
            self.assertEqual(body["turn_id"], "turn")
            self.assertEqual(body.get("prompt_id"), prompt if prompt == "valid-id" else None)

    def test_oversized_failure_keeps_turn_identity_and_bounds_only_the_diagnostic(self):
        bridge = module("remote_bridge")
        for source, native in [("claude", False), ("codex", True)]:
            for text, path, expected in [
                ("short", "log", "short"),
                ("中" * 30000, "log", "中" * 512 + " [truncated]"),
                ("x" * 70000, "p" * 65200, None),
            ]:
                with self.subTest(source=source, size=len(text)):
                    identity = {"hook_event_name": "StopFailure", "session_id": "session",
                                "turn_id": "turn", "transcript_path": path}
                    payload = {**identity, "error": text, "unused": "x" * 70000}
                    with patch.object(bridge, "write_terminal") as write:
                        bridge.send(source, native, "--hooks=full", payload, TOKEN, owner="42:1")
                    write.assert_called_once()
                    envelope = base64.b64decode(write.call_args.args[0].split(b";", 3)[3][:-1])
                    self.assertLessEqual(len(envelope), bridge.MAX_ENVELOPE)
                    body = json.loads(envelope.split(b"\n", 1)[1])
                    for key, value in identity.items():
                        self.assertEqual(body[key], value)
                    self.assertEqual(body.get("error"), expected)
                    self.assertEqual(body["bridge_sequence"], payload["bridge_sequence"])

    def test_large_pi_events_keep_the_native_file_and_bridge_lifetime(self):
        bridge = module("remote_bridge")
        payload = {"kind": "done", "session_id": "pi-native", "session_file": "/sessions/pi.jsonl",
                   "bridge_instance": "process-start", "stop_reason": "stop",
                   "last_assistant_message": "x" * 70000}
        with patch.object(bridge, "write_terminal") as write:
            bridge.send("pi", False, "", payload, TOKEN)
        frame = write.call_args.args[0]
        encoded = frame.split(b";", 3)[3].removesuffix(b"\x07")
        body = json.loads(base64.b64decode(encoded).split(b"\n", 1)[1])
        for key in ["session_id", "session_file", "bridge_instance", "stop_reason"]:
            self.assertEqual(body[key], payload[key])
        self.assertNotIn("last_assistant_message", body)

    def test_invalid_token_never_writes_and_failed_delivery_keeps_notify_chain(self):
        bridge = module("remote_bridge")
        with patch.dict(os.environ, {"PEBREL_REMOTE_HOOK_TOKEN": "bad"}), patch.object(bridge, "send") as send:
            bridge.run(["codex", '{"type":"agent-turn-complete"}'])
            send.assert_not_called()
        for payload in ['{"type":"agent-turn-complete"}', "malformed"]:
            with patch.object(bridge, "send", side_effect=OSError("no tty")), patch.object(bridge.subprocess, "Popen") as popen:
                with self.assertRaises((OSError, ValueError)):
                    bridge.run(["codex", "--chain", "user-notifier", "original-arg", payload])
                self.assertEqual(popen.call_args.args[0], ["user-notifier", "original-arg", payload])

    def test_partial_terminal_frame_is_cancelled_on_timeout(self):
        bridge = module("remote_bridge")
        writes = []
        def write(fd, value):
            writes.append(value)
            return 2 if len(writes) == 1 else len(value)
        with patch.object(bridge.os, "open", return_value=5), patch.object(bridge.os, "close"), patch.object(bridge.os, "write", write), patch.object(bridge.select, "select", side_effect=[([], [5], []), ([], [], []), ([], [5], [])]):
            with self.assertRaises(TimeoutError):
                bridge.write_terminal(b"\x1b]777;partial\x07")
        self.assertEqual(writes[-1], b"\x18")


if __name__ == "__main__":
    unittest.main()
