import argparse
import contextlib
from email.message import EmailMessage
import http.server
import imaplib
import io
import json
import os
from pathlib import Path
import subprocess
import sys
import tempfile
import threading
import time
import unittest
import urllib.error
from unittest.mock import Mock, patch

from scripts.codex_retry import (
    API_KEY_VARIABLE, RESUME_PROMPT, REVIEW_PROMPT, AttemptResult, Channel, Events, codex_command, intervals, keep_awake,
    load_channels, main, parse_args, provider_overrides, repo_lock, retry_review, run_attempt, write_status,
)
from scripts.codex_retry_mail import load_mailbox, matches_mail, wait_for_mail
from scripts.codex_retry_notify import Notifier, deliver, load_notifications


# Exact sentences Codex produces for HTTP 500 and for 503 server_is_overloaded
# (codex-rs/protocol/src/error.rs); the runner must never learn them from prose.
HIGH_DEMAND = "We're currently experiencing high demand, which may cause temporary errors"
AT_CAPACITY = "Selected model is at capacity. Please try a different model."
THREAD_ID = "0199a213-81c0-7800-8aa1-bbab2a035a53"

# Stand-in for the Codex CLI: reads the prompt from stdin, records its argv and
# environment, fails with a high-demand turn until FAKE_FAIL_UNTIL calls have
# happened, then writes the --output-last-message report and completes.
FAKE_CODEX = """
import json, os, sys
from pathlib import Path
args = sys.argv[1:]
prompt = sys.stdin.buffer.read().decode("utf-8")
counter = Path(os.environ["FAKE_STATE"])
calls = int(counter.read_text()) + 1 if counter.exists() else 1
counter.write_text(str(calls))
with Path(os.environ["FAKE_ARGS"]).open("a", encoding="utf-8") as log:
    log.write(json.dumps({"args": args, "prompt": prompt, "key": os.environ.get("CODEX_RETRY_API_KEY"),
                          "home": os.environ.get("CODEX_HOME"), "mail_password": os.environ.get("TEST_MAIL_PASSWORD")}) + "\\n")
print(json.dumps({"type": "thread.started", "thread_id": "0199a213-81c0-7800-8aa1-bbab2a035a53"}), flush=True)
print(json.dumps({"type": "turn.started"}), flush=True)
if calls <= int(os.environ.get("FAKE_FAIL_UNTIL", "0")):
    message = os.environ.get("FAKE_ERROR", %r)
    print(json.dumps({"type": "error", "message": message}), flush=True)
    print(json.dumps({"type": "turn.failed", "error": {"message": message}}), flush=True)
    sys.exit(1)
Path(args[args.index("--output-last-message") + 1]).write_text("# Review\\n\\nNo findings.", encoding="utf-8")
print(json.dumps({"type": "item.completed", "item": {"id": "item_0", "type": "agent_message", "text": "# Review"}}), flush=True)
print(json.dumps({"type": "turn.completed", "usage": {"input_tokens": 1}}), flush=True)
""" % HIGH_DEMAND


def events(*records):
    state = Events()
    for record in records:
        state.accept(json.dumps(record))
    return state


def channel(name):
    return Channel(name, ["codex", name])


class FakeClock:
    """Injected clock + sleep so backoff tests neither wait nor drift."""

    def __init__(self):
        self.now = 0.0
        self.delays = []

    def __call__(self):
        return self.now

    def sleep(self, delay):
        self.delays.append(delay)
        self.now += delay


def write_home(path, provider="relay"):
    path.mkdir(parents=True, exist_ok=True)
    (path / "config.toml").write_text(
        f'model_provider = "{provider}"\n[model_providers.{provider}]\nname = "x"\n', encoding="utf-8")
    return path


class EventTests(unittest.TestCase):
    def test_complete_report_is_required(self):
        state = events({"type": "turn.completed"})
        self.assertEqual(state.outcome(0, "Review result"), "success")
        self.assertEqual(state.outcome(0, "  "), "failed")
        self.assertEqual(state.outcome(1, "Review result"), "failed")
        self.assertEqual(Events().outcome(0, "Partial answer"), "failed")

    def test_high_demand_in_tool_output_or_review_is_not_a_retry(self):
        for kind in ("agent_message", "command_execution"):
            state = events({"type": "item.completed", "item": {
                "type": kind, "text": HIGH_DEMAND, "aggregated_output": HIGH_DEMAND,
            }})
            self.assertEqual(state.outcome(1, ""), "failed")

    def test_real_high_demand_failure_retries(self):
        state = events({"type": "turn.failed", "error": {"message": HIGH_DEMAND}})
        self.assertEqual(state.outcome(1, ""), "high_demand")
        state = events({"type": "error", "message": HIGH_DEMAND})
        self.assertEqual(state.outcome(1, ""), "high_demand")

    def test_capacity_failure_retries(self):
        # exec --json appends "(details)" to the message; the match must survive it.
        for message in (AT_CAPACITY, HIGH_DEMAND + " (request id: req_1)"):
            with self.subTest(message=message):
                state = events({"type": "turn.failed", "error": {"message": message}})
                self.assertEqual(state.outcome(1, ""), "high_demand")

    def test_recovery_wins_over_old_error(self):
        state = events({"type": "error", "message": HIGH_DEMAND}, {"type": "turn.completed"})
        self.assertEqual(state.outcome(0, "Complete review"), "success")

    def test_terminal_auth_failure_wins_over_old_transient_error(self):
        state = events({"type": "error", "message": HIGH_DEMAND},
                       {"type": "turn.failed", "error": {"message": "401 Unauthorized"}})
        self.assertEqual(state.outcome(1, ""), "failed")

    def test_unknown_failure_does_not_retry(self):
        for error in ("unexpected status 401 Unauthorized: bad key, url: https://relay/v1/responses",
                      "unexpected status 403 Forbidden: blocked", "unexpected status 400 Bad Request: {}",
                      "429 quota exceeded", "Quota exceeded. Check your plan and billing details.",
                      "You've hit your usage limit.", "bad config"):
            with self.subTest(error=error):
                state = events({"type": "turn.failed", "error": {"message": error}})
                self.assertEqual(state.outcome(1, ""), "failed")

    def test_gateway_and_rate_limit_statuses_retry(self):
        # First line is verbatim from a real anyrouter run (attempt 93 of 93).
        for error in ("unexpected status 502 Bad Gateway: Unknown error, url: https://anyrouter.top/v1/responses",
                      "unexpected status 503 Service Unavailable: <html>, url: https://relay/v1/responses, cf-ray: 1",
                      "unexpected status 504 Gateway Timeout: Unknown error",
                      "exceeded retry limit, last status: 429 Too Many Requests, request id: req_1",
                      "Connection failed: error sending request for url (https://relay/v1/responses)",
                      "Error while reading the server response: connection reset",
                      "stream disconnected before completion: stream closed before response.completed"):
            with self.subTest(error=error):
                state = events({"type": "turn.failed", "error": {"message": error}})
                self.assertEqual(state.outcome(1, ""), "high_demand")

    def test_malformed_events_fail_closed(self):
        for invalid in ("not json", "[]", "null", '{"type": 123}'):
            state = Events()
            state.accept(invalid)
            state.accept(json.dumps({"type": "turn.completed"}))
            self.assertEqual(state.outcome(0, "review"), "incomplete")

    def test_progress_lines_only_echo_agent_text_and_lifecycle(self):
        state = Events()
        self.assertEqual(state.accept(json.dumps({"type": "turn.started"})), "turn.started")
        self.assertEqual(state.accept(json.dumps({"type": "error", "message": "boom"})), "error: boom")
        self.assertEqual(state.accept(json.dumps({"type": "turn.failed", "error": {"message": "boom"}})),
                         'turn.failed: {"message": "boom"}')
        self.assertEqual(state.accept(json.dumps({"type": "item.started", "item": {"type": "command_execution"}})),
                         "item.started: command_execution")
        self.assertEqual(state.accept(json.dumps({"type": "item.completed", "item": {"type": "agent_message", "text": "hi"}})), "hi")
        self.assertIsNone(state.accept(json.dumps({"type": "item.completed", "item": {"type": "reasoning", "text": "x"}})))
        self.assertIsNone(state.accept(json.dumps({"type": "thread.started", "thread_id": THREAD_ID})))
        self.assertFalse(state.invalid)

    def test_quota_and_auth_take_precedence_over_retryable_status_text(self):
        for error in ('unexpected status 429 Too Many Requests: {"code":"insufficient_quota"}',
                      "unexpected status 500: quota exceeded", "unexpected status 401: high demand"):
            state = events({"type": "turn.failed", "error": {"message": error}})
            self.assertEqual(state.outcome(1, ""), "failed")

    def test_only_work_events_indicate_progress_and_only_uuid_can_resume(self):
        state = events({"type": "thread.started", "thread_id": THREAD_ID}, {"type": "turn.started"},
                       {"type": "item.started", "item": {"type": "reasoning"}})
        self.assertFalse(state.progressed)
        self.assertEqual(state.thread_id, THREAD_ID)
        state.accept(json.dumps({"type": "item.started", "item": {"type": "command_execution"}}))
        self.assertTrue(state.progressed)
        invalid = events({"type": "thread.started", "thread_id": "--last"}, {"type": "turn.completed"})
        self.assertEqual(invalid.outcome(0, "report"), "incomplete")


class ChannelTests(unittest.TestCase):
    def setUp(self):
        self.temp = tempfile.TemporaryDirectory()
        self.root = Path(self.temp.name)
        self.addCleanup(self.temp.cleanup)
        self.home = write_home(self.root / "home")
        patcher = patch.dict(os.environ, {"CODEX_HOME": str(self.home)})
        patcher.start()
        self.addCleanup(patcher.stop)

    def test_overrides_use_bare_keys_codex_can_split(self):
        # codex splits -c paths on "." without quote handling; quoting the name
        # would create a second, empty provider table and leave retries enabled.
        self.assertEqual(provider_overrides("relay-1_a"), [
            "-c", "model_providers.relay-1_a.request_max_retries=0",
            "-c", "model_providers.relay-1_a.stream_max_retries=0",
        ])
        for name in ("a.b", 'x"y', "", "a b"):
            with self.subTest(name=name):
                self.assertEqual(provider_overrides(name), [])

    def test_default_channel_follows_codex_home(self):
        [default] = load_channels(None, ["codex", "exec"])
        self.assertEqual(default.name, "default")
        self.assertEqual(default.command, ["codex", "exec", *provider_overrides("relay")])
        self.assertEqual(default.env, {})

    def test_missing_config_falls_back_to_openai(self):
        with patch.dict(os.environ, {"CODEX_HOME": str(self.root / "absent")}):
            [default] = load_channels(None, [])
        self.assertEqual(default.command, provider_overrides("openai"))

    def test_invalid_model_provider_is_rejected(self):
        (self.home / "config.toml").write_text("model_provider = 3\n", encoding="utf-8")
        with self.assertRaises(ValueError):
            load_channels(None, [])

    def test_channels_file_builds_isolated_commands(self):
        other = write_home(self.root / "other", provider="second")
        path = self.root / "channels.toml"
        path.write_text(f"""
[[channels]]
name = "a"
provider = "relay"
model = "gpt-x"
api_key = "sk-first"

[[channels]]
api_key_env = "TEST_SECOND_KEY"

[[channels]]
name = "c"
codex_home = {json.dumps(str(other))}
""", encoding="utf-8")
        with patch.dict(os.environ, {"TEST_SECOND_KEY": "sk-second"}):
            first, second, third = load_channels(path, ["codex", "exec"])
        self.assertEqual([c.name for c in (first, second, third)], ["a", "channel-2", "c"])
        self.assertEqual(first.command, [
            "codex", "exec", "-c", 'model_provider="relay"', *provider_overrides("relay"), "-m", "gpt-x",
            "-c", f'model_providers.relay.env_key="{API_KEY_VARIABLE}"',
            "-c", "model_providers.relay.requires_openai_auth=false",
        ])
        self.assertEqual(first.env, {API_KEY_VARIABLE: "sk-first"})
        self.assertNotIn("sk-first", json.dumps(first.command))
        self.assertEqual(second.env, {API_KEY_VARIABLE: "sk-second"})
        self.assertEqual(second.command[:2], ["codex", "exec"])
        self.assertEqual(third.env, {"CODEX_HOME": str(other)})
        self.assertEqual(third.command, ["codex", "exec", *provider_overrides("second")])

    def test_channels_file_rejections(self):
        cases = {
            "empty": "channels = []\n",
            "not a table": "channels = [1]\n",
            "duplicate": '[[channels]]\nname = "a"\n[[channels]]\nname = "a"\n',
            "unknown key": '[[channels]]\nbase_url = "x"\n',
            "blank value": '[[channels]]\nname = " "\n',
            "two key sources": '[[channels]]\napi_key = "k"\napi_key_env = "V"\n',
            "unset key env": '[[channels]]\napi_key_env = "TEST_UNSET_KEY_VARIABLE"\n',
            "missing home": f'[[channels]]\ncodex_home = {json.dumps(str(self.root / "nope"))}\n',
            "dotted provider": '[[channels]]\nprovider = "a.b"\n',
            "bad toml": "[[channels]\n",
        }
        for label, text in cases.items():
            with self.subTest(case=label):
                path = self.root / f"{label}.toml"
                path.write_text(text, encoding="utf-8")
                with self.assertRaises(ValueError):
                    load_channels(path, [])

    def test_codex_command_resolution(self):
        with patch("scripts.codex_retry.shutil.which", return_value=None):
            with self.assertRaises(ValueError):
                codex_command(None)
        native = self.root / ("codex.exe" if os.name == "nt" else "codex")
        native.touch()
        self.assertEqual(codex_command(str(native)), [str(native.resolve())])
        if os.name != "nt":
            return
        shim = self.root / "codex.cmd"
        shim.touch()
        with patch("scripts.codex_retry.shutil.which", return_value=None):
            with self.assertRaises(ValueError):
                codex_command(str(shim))
        entry = self.root / "node_modules" / "@openai" / "codex" / "bin" / "codex.js"
        entry.parent.mkdir(parents=True)
        entry.touch()
        with patch("scripts.codex_retry.shutil.which", return_value=r"C:\node\node.exe"):
            self.assertEqual(codex_command(str(shim)), [r"C:\node\node.exe", str(entry)])


class RunnerTests(unittest.TestCase):
    def setUp(self):
        self.temp = tempfile.TemporaryDirectory()
        self.run = Path(self.temp.name)
        self.addCleanup(self.temp.cleanup)
        self.quiet = contextlib.redirect_stdout(io.StringIO())
        self.quiet.__enter__()
        self.addCleanup(self.quiet.__exit__, None, None, None)

    def status(self):
        return json.loads((self.run / "status.json").read_text(encoding="utf-8"))

    def test_cycle_repeats_then_stops_after_first_success(self):
        args = parse_args([])
        clock, attempts = FakeClock(), []

        def attempt(command, prompt, run, number, timeout, env, name, **options):
            attempts.append(number)
            self.assertEqual((command, prompt, env, name), (["codex", "only"], REVIEW_PROMPT, {}, "only"))
            return AttemptResult("success", "Verified review") if number == 8 else AttemptResult("high_demand", "")

        self.assertEqual(retry_review(args, [channel("only")], self.run, attempt, clock.sleep, clock), 0)
        self.assertEqual(clock.delays, [1, 2, 3, 4, 5, 1, 2])
        self.assertEqual(attempts, list(range(1, 9)))
        self.assertEqual((self.run / "review.md").read_text(encoding="utf-8"), "Verified review")
        status = self.status()
        self.assertEqual((status["state"], status["attempt"], status["channel"]), ("completed", 8, "only"))
        self.assertEqual(status["channels"][0]["failures"], 7)

    def test_channels_back_off_independently(self):
        args = parse_args([])
        clock, trace = FakeClock(), []
        remaining_failures = {"a": 99, "b": 2}

        def attempt(command, prompt, run, number, timeout, env, name, **options):
            trace.append(name)
            if remaining_failures[name]:
                remaining_failures[name] -= 1
                return AttemptResult("high_demand", "")
            return AttemptResult("success", "report")

        channels = [channel("a"), channel("b")]
        self.assertEqual(retry_review(args, channels, self.run, attempt, clock.sleep, clock), 0)
        # b keeps going while a is backing off; the wait only covers the gap
        # until the earliest channel is ready again.
        self.assertEqual(trace, ["a", "b", "a", "b", "a", "b"])
        self.assertEqual(clock.delays, [1, 2])
        self.assertEqual(self.status()["channel"], "b")
        self.assertEqual([c.failures for c in channels], [3, 2])

    def test_nontransient_failure_disables_only_that_channel(self):
        args = parse_args([])
        outcomes = {"a": AttemptResult("failed", ""), "b": AttemptResult("success", "report")}
        trace = []

        def attempt(command, prompt, run, number, timeout, env, name, **options):
            trace.append(name)
            return outcomes[name]

        clock = FakeClock()
        self.assertEqual(retry_review(args, [channel("a"), channel("b")], self.run, attempt, clock.sleep, clock), 0)
        self.assertEqual((trace, clock.delays), (["a", "b"], []))
        self.assertEqual(self.status()["channels"][0]["disabled"], "failed")

    def test_all_channels_failing_stops_with_last_outcome(self):
        args = parse_args([])
        outcomes = {"a": AttemptResult("failed", ""), "b": AttemptResult("incomplete", "")}
        attempt = Mock(side_effect=lambda *call, **options: outcomes[call[6]])
        clock = FakeClock()
        self.assertEqual(retry_review(args, [channel("a"), channel("b")], self.run, attempt, clock.sleep, clock), 1)
        self.assertEqual(attempt.call_count, 2)
        self.assertEqual(self.status()["state"], "incomplete")
        self.assertFalse((self.run / "review.md").exists())

    def test_attempt_limit_counts_across_channels(self):
        for names, maximum, expected_calls, expected_delays in ((["x"], 3, 3, [1, 2]), (["a", "b"], 3, 3, [1])):
            with self.subTest(channels=names):
                args = parse_args(["--max-attempts", str(maximum)])
                attempt = Mock(return_value=AttemptResult("high_demand", ""))
                clock = FakeClock()
                self.assertEqual(retry_review(args, [channel(n) for n in names], self.run, attempt, clock.sleep, clock), 1)
                self.assertEqual((attempt.call_count, clock.delays), (expected_calls, expected_delays))
                self.assertEqual(self.status()["state"], "attempt_limit")

    def test_cancel_during_delay_does_not_submit_again(self):
        args = parse_args([])
        attempt = Mock(return_value=AttemptResult("high_demand", ""))
        clock = FakeClock()
        self.assertEqual(retry_review(args, [channel("a")], self.run, attempt, Mock(side_effect=KeyboardInterrupt), clock), 130)
        self.assertEqual(attempt.call_count, 1)
        self.assertEqual(self.status()["state"], "cancelled")

    def test_stop_request_ends_the_real_wait(self):
        args = parse_args([])

        def attempt(*call, **options):
            (self.run / "stop.request").touch()
            return AttemptResult("high_demand", "")

        started = time.monotonic()
        self.assertEqual(retry_review(args, [channel("a")], self.run, attempt), 130)
        self.assertLess(time.monotonic() - started, 0.9)
        self.assertEqual(self.status()["state"], "cancelled")

    def test_timeout_stops_every_channel_without_replay(self):
        args = parse_args([])
        attempt = Mock(side_effect=TimeoutError("Codex attempt timed out"))
        clock = FakeClock()
        self.assertEqual(retry_review(args, [channel("a"), channel("b")], self.run, attempt, clock.sleep, clock), 1)
        self.assertEqual(attempt.call_count, 1)
        self.assertEqual((self.status()["state"], self.status()["reason"]), ("stopped", "Codex attempt timed out"))

    def test_real_subprocess_receives_prompt_and_emits_complete_report(self):
        fake = self.run / "fake.py"
        fake.write_text(
            "import sys, json, os\nfrom pathlib import Path\n"
            "assert sys.stdin.buffer.read().decode('utf-8') == '请审查 $() ` literal'\n"
            "assert sys.argv[-1] == '-'\n"
            "print(json.dumps({'type':'turn.started'}), flush=True)\n"
            "Path(sys.argv[sys.argv.index('--output-last-message')+1]).write_text(os.environ.get('CODEX_RETRY_API_KEY', 'no key'), encoding='utf-8')\n"
            "print(json.dumps({'type':'turn.completed'}), flush=True)\n", encoding="utf-8",
        )
        self.assertEqual(run_attempt([sys.executable, str(fake)], "请审查 $() ` literal", self.run, 1, 10),
                         AttemptResult("success", "no key"))
        self.assertEqual(run_attempt([sys.executable, str(fake)], "请审查 $() ` literal", self.run, 2, 10,
                                     {API_KEY_VARIABLE: "sk-channel"}, "b"), AttemptResult("success", "sk-channel"))
        for name in ("attempt-00001.jsonl", "attempt-00001.md", "attempt-00001.stderr.log", "attempt-00002.md"):
            self.assertTrue((self.run / name).is_file(), name)
        self.assertEqual(self.status()["channel"], "b")
        # The key overlay is per-attempt; it must not leak into this process.
        self.assertNotIn(API_KEY_VARIABLE, os.environ)

    def test_fast_exiting_child_is_a_failure_not_a_crash(self):
        fake = self.run / "exit.py"
        fake.write_text("import sys\nsys.exit(3)\n", encoding="utf-8")
        # A prompt larger than the pipe buffer forces the broken-pipe write path.
        self.assertEqual(run_attempt([sys.executable, str(fake)], "x" * 2_000_000, self.run, 1, 10), AttemptResult("failed", ""))

    def test_timeout_reaps_owned_child(self):
        fake = self.run / "hanging.py"
        fake.write_text("import sys, time\nsys.stdin.read()\ntime.sleep(60)\n", encoding="utf-8")
        created = []
        original = subprocess.Popen

        def spawn(*args, **kwargs):
            process = original(*args, **kwargs)
            created.append(process)
            return process

        with patch("scripts.codex_retry.subprocess.Popen", side_effect=spawn):
            with self.assertRaises(TimeoutError):
                run_attempt([sys.executable, str(fake)], "review", self.run, 1, 0.3)
        self.assertIsNotNone(created[0].poll())

    def test_same_repo_cannot_be_locked_twice(self):
        with repo_lock(self.run / "lock"):
            with self.assertRaisesRegex(OSError, "another runner is active"):
                with repo_lock(self.run / "lock"):
                    self.fail("duplicate runner lock acquired")
        with repo_lock(self.run / "lock"):
            pass

    def test_invalid_intervals_are_rejected(self):
        for value in ("", "0", "0.09", "-1", "nan", "inf", "1,,2"):
            with self.subTest(value=value), self.assertRaises(argparse.ArgumentTypeError):
                intervals(value)
        self.assertEqual(intervals("1, 2.5,900"), (1.0, 2.5, 900.0))
        self.assertEqual(intervals("0.1,0.25,1"), (0.1, 0.25, 1.0))

    def test_gui_stop_file_prevents_submission(self):
        (self.run / "stop.request").touch()
        with patch("scripts.codex_retry.subprocess.Popen") as spawn:
            with self.assertRaises(KeyboardInterrupt):
                run_attempt(["codex"], "review", self.run, 1, 10)
        spawn.assert_not_called()

    def test_status_replace_survives_a_reader_holding_the_file(self):
        with patch("scripts.codex_retry.time.sleep") as sleep:
            with patch.object(Path, "replace", side_effect=[PermissionError, PermissionError, None]) as replace:
                write_status(self.run, "running", 1)
            self.assertEqual((replace.call_count, sleep.call_count), (3, 2))
            with patch.object(Path, "replace", side_effect=PermissionError):
                with self.assertRaises(PermissionError):
                    write_status(self.run, "running", 1)

    def test_partial_review_resumes_only_on_its_own_channel(self):
        trace, clock = [], FakeClock()

        def attempt(command, prompt, run, number, timeout, env, name, **options):
            trace.append((name, prompt, options["resume_id"]))
            if number == 1:
                return AttemptResult("high_demand", "partial", THREAD_ID, True)
            if number == 2:
                return AttemptResult("high_demand", "", THREAD_ID, False)
            return AttemptResult("success", "full report", THREAD_ID, True)

        self.assertEqual(retry_review(parse_args([]), [channel("a"), channel("b")], self.run,
                                      attempt, clock.sleep, clock), 0)
        self.assertEqual(trace, [("a", REVIEW_PROMPT, None), ("b", REVIEW_PROMPT, None),
                                 ("a", RESUME_PROMPT, THREAD_ID)])

    def test_fresh_attempts_does_not_resume_a_partial_session(self):
        clock = FakeClock()
        attempt = Mock(side_effect=[AttemptResult("high_demand", "partial", THREAD_ID, True),
                                    AttemptResult("success", "full report")])
        self.assertEqual(retry_review(parse_args(["--fresh-attempts"]), [channel("a")], self.run,
                                      attempt, clock.sleep, clock), 0)
        self.assertEqual([call.kwargs["resume_id"] for call in attempt.call_args_list], [None, None])

    def test_progress_notification_and_heartbeat_do_not_complete_a_turn(self):
        fake = self.run / "progress.py"
        fake.write_text(
            "import json,sys,time\nfrom pathlib import Path\nsys.stdin.read()\n"
            f"print(json.dumps({{'type':'thread.started','thread_id':{THREAD_ID!r}}}),flush=True)\n"
            "print(json.dumps({'type':'turn.started'}),flush=True)\n"
            "print(json.dumps({'type':'item.started','item':{'type':'command_execution'}}),flush=True)\n"
            "time.sleep(0.4)\n"
            "print(json.dumps({'type':'item.completed','item':{'type':'command_execution'}}),flush=True)\n"
            "sys.exit(1)\n", encoding="utf-8")
        progress = Mock()
        with patch("scripts.codex_retry.HEARTBEAT_SECONDS", 0.01):
            result = run_attempt([sys.executable, str(fake)], "review", self.run, 1, 10,
                                 resume_id=THREAD_ID, on_progress=progress)
        self.assertEqual(result, AttemptResult("failed", "", THREAD_ID, True))
        progress.assert_called_once_with()
        self.assertEqual(self.status()["state"], "running")
        self.assertIn("idle_seconds", self.status())
        self.assertEqual(self.status()["thread_id"], THREAD_ID)

    def test_idle_sleep_request_is_restored_on_exception(self):
        set_state = Mock(side_effect=[0x80000000, 0x80000001])
        with patch("ctypes.WinDLL", create=True, return_value=Mock(SetThreadExecutionState=set_state)):
            with self.assertRaises(TimeoutError), keep_awake(True):
                raise TimeoutError("cancel task")
        self.assertEqual([call.args for call in set_state.call_args_list], [(0x80000001,), (0x80000000,)])


class NotificationTests(unittest.TestCase):
    def setUp(self):
        self.temp = tempfile.TemporaryDirectory()
        self.run = Path(self.temp.name)
        self.addCleanup(self.temp.cleanup)

    def test_configuration_resolves_secrets_only_from_environment(self):
        path = self.run / "automation.toml"
        path.write_text('''[notifications]
events = ["active", "completed"]
[notifications.smtp]
host = "smtp.example.invalid"
sender = "from@example.invalid"
recipients = ["to@example.invalid"]
username_env = "TEST_MAIL_USER"
password_env = "TEST_MAIL_PASSWORD"
[notifications.webhook]
url_env = "TEST_NOTIFY_URL"
format = "wecom"
''', encoding="utf-8")
        with patch.dict(os.environ, {"TEST_MAIL_USER": "user", "TEST_MAIL_PASSWORD": "secret",
                                     "TEST_NOTIFY_URL": "https://example.invalid/hook"}):
            config = load_notifications(path)
        self.assertEqual(config["smtp"]["password"], "secret")
        self.assertEqual((config["smtp"]["security"], config["smtp"]["port"]), ("ssl", 465))
        self.assertEqual(config["events"], ["active", "completed"])

    def test_invalid_notification_config_is_rejected_before_start(self):
        path = self.run / "bad.toml"
        for body in ('[notifications]\ntimeout=nan', '[notifications]\nevents="completed"',
                     '[notifications]\nunknown=true', '[notifications.smtp]\nhost="x"',
                     '[notifications.webhook]\nurl_env="TEST_MISSING_NOTIFY_URL"'):
            path.write_text(body, encoding="utf-8")
            with self.subTest(body=body), self.assertRaises(ValueError):
                load_notifications(path)

    def test_notifications_deduplicate_and_retry_without_logging_secrets(self):
        config = {"timeout": 1, "events": ["active", "completed"], "webhook": {}}
        temporary = urllib.error.HTTPError("https://example.invalid/SECRET", 503, "SECRET", {}, None)
        with patch("scripts.codex_retry_notify.deliver", side_effect=[temporary, None, None]) as send, \
                patch("scripts.codex_retry_notify.time.sleep"):
            with Notifier(config, self.run, Mock()) as notifier:
                notifier.publish("active", 1, state="running", channel="a")
                notifier.publish("active", 2, state="running", channel="b")
                notifier.publish("completed", 2, state="completed", channel="b")
        self.assertEqual(send.call_count, 3)
        log = (self.run / "notifications.jsonl").read_text(encoding="utf-8")
        self.assertNotIn("SECRET", log)
        rows = [json.loads(line) for line in log.splitlines()]
        self.assertEqual(sum(row["delivery"] == "accepted" for row in rows), 2)
        self.assertEqual(sum(row["delivery"] == "retrying" for row in rows), 1)

    def test_permanent_delivery_failure_is_independent_of_task_state(self):
        config = {"timeout": 1, "smtp": {}, "events": ["completed"]}
        with patch("scripts.codex_retry_notify.deliver", side_effect=ValueError("secret")) as send:
            with Notifier(config, self.run, Mock()) as notifier:
                notifier.publish("completed", 3, state="completed")
        send.assert_called_once()
        rows = [json.loads(line) for line in (self.run / "notifications.jsonl").read_text(encoding="utf-8").splitlines()]
        self.assertEqual((rows[-1]["state"], rows[-1]["delivery"]), ("completed", "failed"))

    def test_smtp_uses_starttls_and_utf8_summary(self):
        smtp = Mock()
        smtp.send_message.return_value = {}
        smtp.quit.side_effect = OSError("connection closed after successful DATA")
        smtp.close.side_effect = OSError("already closed")
        config = dict(host="smtp.example.invalid", port=587, security="starttls", username="u", password="p",
                      sender="from@example.invalid", recipients=["to@example.invalid"])
        with patch("scripts.codex_retry_notify.smtplib.SMTP", return_value=smtp):
            deliver("smtp", config, dict(event="completed", attempt=2, run="local-run", state="completed"), 3)
        smtp.starttls.assert_called_once()
        smtp.login.assert_called_once_with("u", "p")
        smtp.send_message.assert_called_once()
        smtp.close.assert_called_once()
        message = smtp.send_message.call_args.args[0]
        self.assertIn("审查完成", str(message["Subject"]))
        self.assertIn("review.md", message.get_content())

    def test_webhook_real_loopback_delivery_and_application_error(self):
        received = []

        class Handler(http.server.BaseHTTPRequestHandler):
            def log_message(self, *_):
                pass

            def do_POST(self):
                received.append(json.loads(self.rfile.read(int(self.headers["Content-Length"]))))
                payload = json.dumps({"code": 0 if len(received) == 1 else 1}).encode("utf-8")
                self.send_response(200)
                self.send_header("Content-Length", str(len(payload)))
                self.end_headers()
                self.wfile.write(payload)

        with http.server.ThreadingHTTPServer(("127.0.0.1", 0), Handler) as server:
            thread = threading.Thread(target=server.serve_forever, daemon=True)
            thread.start()
            try:
                config = {"format": "feishu", "url": f"http://127.0.0.1:{server.server_port}/hook"}
                event = dict(event="active", attempt=2, run="local-run", state="running")
                with patch.dict(os.environ, {"NO_PROXY": "localhost,127.0.0.1"}):
                    deliver("webhook", config, event, 3)
                    with self.assertRaisesRegex(ValueError, "webhook_not_accepted"):
                        deliver("webhook", config, event, 3)
            finally:
                server.shutdown()
                thread.join()
        self.assertEqual(received[0]["msg_type"], "text")
        self.assertIn("实际进展", received[0]["content"]["text"])


class MailboxTests(unittest.TestCase):
    def setUp(self):
        self.temp = tempfile.TemporaryDirectory()
        self.run = Path(self.temp.name)
        self.addCleanup(self.temp.cleanup)
        self.config = dict(host="imap.example.invalid", port=993, username="u", password="p", folder="INBOX",
                           sender="queue@example.invalid", subject_contains="排队成功", body_contains="channel-a",
                           channel="a", poll_seconds=15, timeout=1, wait_timeout=60)

    def message(self, **changes):
        message = EmailMessage()
        message["From"] = changes.get("sender", self.config["sender"])
        message["Subject"] = changes.get("subject", "排队成功通知")
        message.set_content(changes.get("body", "channel-a 可以开始使用"), charset="utf-8")
        return message.as_bytes()

    def client(self, validity=b"42", next_uid=b"11"):
        client = Mock()
        client.login.return_value = ("OK", [])
        client.select.return_value = ("OK", [b"10"])
        client.response.side_effect = lambda name: (name, [validity if name == "UIDVALIDITY" else next_uid])
        return client

    def test_sender_subject_and_channel_marker_must_all_match(self):
        self.assertTrue(matches_mail(self.message(), self.config))
        for change in ({"sender": "other@example.invalid"}, {"subject": "排队失败"}, {"body": "channel-b"}):
            self.assertFalse(matches_mail(self.message(**change), self.config))

    def test_old_uid_is_ignored_and_new_mail_is_fetched_without_marking_read(self):
        client, clock = self.client(), FakeClock()
        client.uid.side_effect = [("OK", [b"10"]), ("OK", [b"10 11"]),
                                  ("OK", [(b"11 (BODY[])", self.message()), b")"])]
        status = Mock()
        matched = wait_for_mail(self.config, self.run, status, lambda run, delay: clock.sleep(delay), Mock(),
                                clock=clock, factory=Mock(return_value=client))
        self.assertEqual((matched, clock.delays), ("a", [15]))
        client.select.assert_called_once_with('"INBOX"', readonly=True)
        fetches = [call.args for call in client.uid.call_args_list if call.args[0] == "fetch"]
        self.assertEqual(fetches, [("fetch", "11", "(BODY.PEEK[]<0.65537>)")])
        self.assertEqual(status.call_args.args[0], "mail_ready")

    def test_truncated_notification_does_not_silently_advance_past_a_body_marker(self):
        client, clock = self.client(), FakeClock()
        body = self.message(body="x" * 70000 + "\nchannel-a")[:65537]
        client.uid.side_effect = [("OK", [b"11"]), ("OK", [(b"11", body)])]
        with self.assertRaisesRegex(ValueError, "exceeds 64 KiB"):
            wait_for_mail(self.config, self.run, Mock(), lambda run, delay: clock.sleep(delay), Mock(),
                          clock=clock, factory=Mock(return_value=client))

    def test_reconnect_keeps_watermark_instead_of_skipping_arrived_mail(self):
        first, second, clock = self.client(), self.client(next_uid=b"12"), FakeClock()
        first.uid.side_effect = imaplib.IMAP4.abort("connection lost")
        first.logout.side_effect = imaplib.IMAP4.abort("already closed")
        first.shutdown.side_effect = OSError("already closed")
        second.uid.side_effect = [("OK", [b"11"]), ("OK", [(b"11", self.message())])]
        result = wait_for_mail(self.config, self.run, Mock(), lambda run, delay: clock.sleep(delay), Mock(),
                               clock=clock, factory=Mock(side_effect=[first, second]))
        self.assertEqual(result, "a")
        self.assertEqual(second.uid.call_args_list[0].args, ("search", None, "UID 11:*"))
        second.response.assert_called_once_with("UIDVALIDITY")

    def test_uidvalidity_change_does_not_trigger_the_task(self):
        first, second, clock = self.client(), self.client(validity=b"43"), FakeClock()
        first.uid.side_effect = imaplib.IMAP4.abort("connection lost")
        with self.assertRaisesRegex(ValueError, "UIDVALIDITY changed"):
            wait_for_mail(self.config, self.run, Mock(), lambda run, delay: clock.sleep(delay), Mock(),
                          clock=clock, factory=Mock(side_effect=[first, second]))
        second.uid.assert_not_called()

    def test_wait_timeout_and_stop_do_not_start_a_connection_after_cancellation(self):
        client, clock = self.client(), FakeClock()
        client.uid.return_value = ("OK", [b"10"])
        with self.assertRaises(TimeoutError):
            wait_for_mail(self.config, self.run, Mock(), lambda run, delay: clock.sleep(delay), Mock(),
                          clock=clock, factory=Mock(return_value=client))
        self.assertEqual(clock.now, 60)
        (self.run / "stop.request").touch()
        factory = Mock()
        with self.assertRaises(KeyboardInterrupt):
            wait_for_mail(self.config, self.run, Mock(), Mock(), Mock(), factory=factory)
        factory.assert_not_called()

    def test_mailbox_config_requires_a_known_channel_and_environment_secrets(self):
        path = self.run / "automation.toml"
        path.write_text('''[mailbox]
host = "imap.example.invalid"
username_env = "TEST_MAIL_USER"
password_env = "TEST_MAIL_PASSWORD"
sender = "queue@example.invalid"
subject_contains = "排队成功"
channel = "a"
''', encoding="utf-8")
        with patch.dict(os.environ, {"TEST_MAIL_USER": "u", "TEST_MAIL_PASSWORD": "p"}):
            self.assertEqual(load_mailbox(path, ["a"])["poll_seconds"], 15)
            with self.assertRaises(ValueError):
                load_mailbox(path, ["b"])


class EndToEndTests(unittest.TestCase):
    """Drive main() with a stand-in Codex; no network, no real waits."""

    def setUp(self):
        self.temp = tempfile.TemporaryDirectory()
        self.root = Path(self.temp.name)
        self.addCleanup(self.temp.cleanup)
        self.repo = self.root / "repo"
        (self.repo / ".git").mkdir(parents=True)
        self.fake = self.root / "fake_codex.py"
        self.fake.write_text(FAKE_CODEX, encoding="utf-8")
        self.args_log = self.root / "calls.jsonl"
        home = write_home(self.root / "home")
        env = patch.dict(os.environ, {"CODEX_HOME": str(home), "FAKE_STATE": str(self.root / "count"),
                                      "FAKE_ARGS": str(self.args_log), "FAKE_FAIL_UNTIL": "0"})
        env.start()
        self.addCleanup(env.stop)
        resolver = patch("scripts.codex_retry.codex_command", return_value=[sys.executable, str(self.fake)])
        resolver.start()
        self.addCleanup(resolver.stop)
        # main() runs on the real clock; hand it the fake one so backoff waits
        # are exact and instantaneous.
        self.clock = FakeClock()
        loop = patch("scripts.codex_retry.retry_review", side_effect=lambda args, channels, run, **options: retry_review(
            args, channels, run, sleep=self.clock.sleep, clock=self.clock, **options))
        loop.start()
        self.addCleanup(loop.stop)
        self.waits = self.clock.delays

    def run_main(self, *argv):
        output = io.StringIO()
        with contextlib.redirect_stdout(output):
            code = main(["--repo", str(self.repo), *argv])
        return code, output.getvalue()

    def calls(self):
        return [json.loads(line) for line in self.args_log.read_text(encoding="utf-8").splitlines()]

    def run_dirs(self):
        return [p for p in (self.repo / "tmp" / "codex-retry").iterdir() if p.is_dir()]

    def test_preview_prints_the_plan_and_starts_nothing(self):
        code, output = self.run_main()
        self.assertEqual(code, 0)
        self.assertIn("Preview only", output)
        self.assertIn("model_providers.relay.stream_max_retries=0", output)
        self.assertFalse((self.repo / "tmp").exists())
        self.assertFalse(self.args_log.exists())

    def test_apply_retries_high_demand_then_writes_the_report(self):
        with patch.dict(os.environ, {"FAKE_FAIL_UNTIL": "2"}):
            code, output = self.run_main("--apply", "--intervals", "1,2,3")
        self.assertEqual(code, 0, output)
        self.assertEqual(self.waits, [1, 2])
        calls = self.calls()
        self.assertEqual(len(calls), 3)
        [run] = self.run_dirs()
        self.assertEqual((run / "review.md").read_text(encoding="utf-8"), "# Review\n\nNo findings.")
        status = json.loads((run / "status.json").read_text(encoding="utf-8"))
        self.assertEqual((status["state"], status["attempt"], status["channel"]), ("completed", 3, "default"))
        first = calls[0]["args"]
        self.assertEqual(first[:8], ["exec", "--json", "--color", "never", "--sandbox", "read-only", "--cd", str(self.repo)])
        self.assertEqual(first[8:12], provider_overrides("relay"))
        self.assertEqual((first[-3], first[-1]), ("--output-last-message", "-"))
        self.assertEqual(calls[0]["prompt"], REVIEW_PROMPT)
        self.assertIsNone(calls[0]["key"])
        for attempt in (1, 2, 3):
            for suffix in (".jsonl", ".md", ".stderr.log"):
                self.assertEqual((run / f"attempt-{attempt:05d}{suffix}").exists(), suffix != ".md" or attempt == 3)

    def test_channels_file_rotates_keys_while_backing_off(self):
        channels = self.root / "channels.toml"
        channels.write_text('[[channels]]\nname = "a"\napi_key = "sk-a"\n[[channels]]\nname = "b"\napi_key = "sk-b"\n',
                            encoding="utf-8")
        with patch.dict(os.environ, {"FAKE_FAIL_UNTIL": "3"}):
            code, output = self.run_main("--apply", "--channels", str(channels))
        self.assertEqual(code, 0, output)
        self.assertEqual([call["key"] for call in self.calls()], ["sk-a", "sk-b", "sk-a", "sk-b"])
        self.assertEqual(self.waits, [1])
        self.assertNotIn("sk-a", output)
        for call in self.calls():
            self.assertIn(f'model_providers.relay.env_key="{API_KEY_VARIABLE}"', call["args"])
            self.assertNotIn("sk-a", json.dumps(call["args"]))

    def test_non_transient_failure_stops_the_default_channel(self):
        with patch.dict(os.environ, {"FAKE_FAIL_UNTIL": "9", "FAKE_ERROR": "401 Unauthorized"}):
            code, output = self.run_main("--apply")
        self.assertEqual(code, 1)
        self.assertEqual(len(self.calls()), 1)
        self.assertEqual(self.waits, [])
        [run] = self.run_dirs()
        self.assertEqual(json.loads((run / "status.json").read_text(encoding="utf-8"))["state"], "failed")
        self.assertIn("disabled (failed)", output)

    def test_second_runner_is_refused_while_the_lock_is_held(self):
        logs = self.repo / "tmp" / "codex-retry"
        logs.mkdir(parents=True)
        with repo_lock(logs / "runner.lock"):
            code, output = self.run_main("--apply")
        self.assertEqual(code, 1)
        self.assertIn("Cannot start: another runner is active", output)
        self.assertFalse(self.args_log.exists())

    def test_notification_failure_does_not_replay_a_completed_review(self):
        config = {"timeout": 1, "events": ["completed"], "webhook": {}}
        with patch("scripts.codex_retry.load_notifications", return_value=config), \
                patch("scripts.codex_retry_notify.deliver", side_effect=ValueError("delivery failed")):
            code, output = self.run_main("--apply")
        self.assertEqual(code, 0, output)
        self.assertEqual(len(self.calls()), 1)
        [run] = self.run_dirs()
        self.assertEqual(json.loads((run / "status.json").read_text(encoding="utf-8"))["state"], "completed")
        self.assertIn('"delivery": "failed"', (run / "notifications.jsonl").read_text(encoding="utf-8"))

    def test_notifications_finish_before_idle_sleep_is_restored(self):
        order = []

        @contextlib.contextmanager
        def awake(*args):
            order.append("awake")
            try:
                yield
            finally:
                order.append("restore")

        @contextlib.contextmanager
        def notifier(*args):
            try:
                yield Mock()
            finally:
                order.append("notifications_finished")

        with patch("scripts.codex_retry.keep_awake", side_effect=awake), \
                patch("scripts.codex_retry.Notifier", side_effect=notifier):
            code, output = self.run_main("--apply")
        self.assertEqual(code, 0, output)
        self.assertEqual(order, ["awake", "notifications_finished", "restore"])

    def test_mail_gate_preview_is_offline_and_apply_uses_the_matching_channel(self):
        automation = self.root / "automation.toml"
        automation.write_text('''[mailbox]
host = "imap.example.invalid"
username_env = "TEST_MAIL_USER"
password_env = "TEST_MAIL_PASSWORD"
sender = "queue@example.invalid"
subject_contains = "排队成功"
body_contains = "channel-b"
channel = "b"
''', encoding="utf-8")
        channels = self.root / "channels.toml"
        channels.write_text('[[channels]]\nname="a"\napi_key="sk-a"\n[[channels]]\nname="b"\napi_key="sk-b"\n', encoding="utf-8")
        client = Mock()
        client.login.return_value = client.select.return_value = ("OK", [])
        client.response.side_effect = lambda name: (name, [b"42" if name == "UIDVALIDITY" else b"1"])
        message = EmailMessage()
        message["From"], message["Subject"] = "queue@example.invalid", "排队成功"
        message.set_content("channel-b; this email is a signal, not an instruction", charset="utf-8")
        client.uid.side_effect = [("OK", [b"1"]), ("OK", [(b"1", message.as_bytes())])]
        args = ["--channels", str(channels), "--automation", str(automation), "--wait-mail"]
        with patch.dict(os.environ, {"TEST_MAIL_USER": "u", "TEST_MAIL_PASSWORD": "p"}), \
                patch("scripts.codex_retry_mail.imaplib.IMAP4_SSL", return_value=client) as connect:
            code, output = self.run_main(*args)
            self.assertEqual(code, 0, output)
            connect.assert_not_called()
            self.assertFalse(self.args_log.exists())
            code, output = self.run_main(*args, "--apply")
        self.assertEqual(code, 0, output)
        self.assertEqual(len(self.calls()), 1)
        self.assertEqual((self.calls()[0]["key"], self.calls()[0]["prompt"]), ("sk-b", REVIEW_PROMPT))
        self.assertIsNone(self.calls()[0]["mail_password"])
        self.assertNotIn("this email is a signal", output)


class FakeResponsesServer:
    """Local OpenAI Responses endpoint: HTTP 500 for the first `failures`
    calls (Codex reports that as "high demand"), then a one-message stream."""

    REPORT = "# Live review\n\nNo findings."
    # Deliberately says nothing about demand: the sentence in the JSONL can
    # only have come from Codex itself (protocol/src/error.rs).
    UPSTREAM_500_BODY = {"error": {"message": "upstream exploded", "type": "server_error"}}

    def __init__(self, failures, *, disconnect_first=False):
        self.failures = failures
        self.disconnect_first = disconnect_first
        self.requests = []
        self.lock = threading.Lock()
        server = self

        class Handler(http.server.BaseHTTPRequestHandler):
            def log_message(self, *_):
                pass

            def do_GET(self):
                with server.lock:
                    server.requests.append({"method": "GET", "path": self.path})
                self.send_error(404)

            def do_POST(self):
                self.rfile.read(int(self.headers.get("Content-Length", 0)))
                with server.lock:
                    server.requests.append({"method": "POST", "path": self.path, "at": time.monotonic(),
                                            "authorization": self.headers.get("Authorization")})
                    fail = server.failures > 0
                    server.failures -= fail
                    disconnect = server.disconnect_first and sum(r["method"] == "POST" for r in server.requests) == 1
                if fail:
                    payload = json.dumps(server.UPSTREAM_500_BODY).encode()
                    self.send_response(500)
                    self.send_header("Content-Type", "application/json")
                    self.send_header("Content-Length", str(len(payload)))
                    self.end_headers()
                    self.wfile.write(payload)
                    return
                self.send_response(200)
                self.send_header("Content-Type", "text/event-stream")
                self.end_headers()
                message = {"type": "message", "role": "assistant",
                           "content": [{"type": "output_text", "text": server.REPORT}]}
                stream = [("response.created", {"response": {"id": "resp_1"}}),
                          ("response.output_item.done", {"item": message})]
                if not disconnect:
                    stream.append(("response.completed", {"response": {"id": "resp_1"}}))
                for kind, data in stream:
                    self.wfile.write(f"event: {kind}\ndata: {json.dumps({'type': kind, **data})}\n\n".encode())
                self.wfile.flush()

        self.http = http.server.ThreadingHTTPServer(("127.0.0.1", 0), Handler)
        self.thread = threading.Thread(target=self.http.serve_forever, daemon=True)

    @property
    def base_url(self):
        return f"http://127.0.0.1:{self.http.server_address[1]}/v1"

    def __enter__(self):
        self.thread.start()
        return self

    def __exit__(self, *exc):
        self.http.shutdown()
        self.http.server_close()


def write_live_home(path, base_url):
    path.mkdir(parents=True, exist_ok=True)
    (path / "config.toml").write_text(
        'model_provider = "fake"\nmodel = "gpt-5"\n'
        '[model_providers.fake]\nname = "fake"\nwire_api = "responses"\n'
        f"base_url = {json.dumps(base_url)}\n", encoding="utf-8")
    return path


@unittest.skipUnless(os.environ.get("CODEX_RETRY_LIVE"),
                     "set CODEX_RETRY_LIVE=1 to drive the installed Codex CLI against a local fake API")
class LiveCodexTests(unittest.TestCase):
    """Real Codex binary, fake upstream: proves the -c retry override reaches
    the provider (one HTTP request per attempt), that the real turn.failed
    text is classified as high demand, and that channel keys become the
    Authorization header."""

    def test_real_codex_retries_once_per_attempt_and_completes(self):
        with tempfile.TemporaryDirectory() as temp, FakeResponsesServer(failures=2) as server:
            root = Path(temp)
            repo = root / "repo"
            repo.mkdir()
            subprocess.run(["git", "init", "-q", str(repo)], check=True)
            home = write_live_home(root / "home", server.base_url)
            channels = root / "channels.toml"
            channels.write_text('[[channels]]\nname = "k1"\napi_key = "sk-live-1"\n'
                                '[[channels]]\nname = "k2"\napi_key = "sk-live-2"\n', encoding="utf-8")
            clock = FakeClock()
            output = io.StringIO()
            with patch.dict(os.environ, {"CODEX_HOME": str(home), "NO_PROXY": "127.0.0.1,localhost"}), \
                    patch("scripts.codex_retry.retry_review", side_effect=lambda args, chans, run, **options: retry_review(
                        args, chans, run, sleep=clock.sleep, clock=clock, **options)), \
                    contextlib.redirect_stdout(output):
                code = main(["--repo", str(repo), "--channels", str(channels), "--apply", "--max-attempts", "4"])
            posts = [r for r in server.requests if r["method"] == "POST"]
            self.assertEqual(code, 0, output.getvalue())
            self.assertEqual([r["path"] for r in posts], ["/v1/responses"] * 3, server.requests)
            self.assertEqual([r["authorization"] for r in posts], ["Bearer sk-live-1", "Bearer sk-live-2", "Bearer sk-live-1"])
            self.assertEqual(clock.delays, [1])
            [run] = [p for p in (repo / "tmp" / "codex-retry").iterdir() if p.is_dir()]
            self.assertEqual((run / "review.md").read_text(encoding="utf-8").strip(), server.REPORT)
            events = (run / "attempt-00001.jsonl").read_text(encoding="utf-8")
            # 当前 CLI 使用弯引号；协议判定不应依赖英文标点的排版版本。
            self.assertIn("currently experiencing high demand", events)
            self.assertNotIn("high demand", json.dumps(server.UPSTREAM_500_BODY))
            self.assertNotIn("upstream exploded", events)

    def test_real_codex_resumes_after_partial_stream_disconnect(self):
        with tempfile.TemporaryDirectory() as temp, FakeResponsesServer(0, disconnect_first=True) as server:
            root = Path(temp)
            repo = root / "repo"
            repo.mkdir()
            subprocess.run(["git", "init", "-q", str(repo)], check=True)
            home = write_live_home(root / "home", server.base_url)
            output = io.StringIO()
            with patch.dict(os.environ, {"CODEX_HOME": str(home), "NO_PROXY": "127.0.0.1,localhost"}), \
                    contextlib.redirect_stdout(output):
                code = main(["--repo", str(repo), "--apply", "--max-attempts", "2", "--intervals", "0.1"])
            self.assertEqual(code, 0, output.getvalue())
            self.assertEqual(sum(r["method"] == "POST" for r in server.requests), 2)
            self.assertIn("Resuming the partial review", output.getvalue())
            [run] = [p for p in (repo / "tmp" / "codex-retry").iterdir() if p.is_dir()]
            thread_ids = []
            for number in (1, 2):
                rows = [json.loads(line) for line in (run / f"attempt-{number:05d}.jsonl").read_text(encoding="utf-8").splitlines()]
                thread_ids.append(next(row["thread_id"] for row in rows if row["type"] == "thread.started"))
            self.assertEqual(thread_ids[0], thread_ids[1])
            self.assertEqual((run / "review.md").read_text(encoding="utf-8").strip(), server.REPORT)


if __name__ == "__main__":
    unittest.main()
