#!/usr/bin/env python3
"""Run one read-only Codex review, retrying only explicit high-demand failures.

Standard library, Python 3.11+. Preview by default; --apply starts requests.
One or more channels (provider + key) back off independently; the review stops
at the first complete report on any channel. See codex-retry.md.
Launch with Windows Python to use the host's Codex identity.
"""

from __future__ import annotations

import argparse
from contextlib import contextmanager
from dataclasses import dataclass, field
from datetime import datetime, timezone
import errno
import json
import math
import os
from pathlib import Path
import re
import shutil
import signal
import subprocess
import tempfile
import time
import tomllib
import uuid

if __package__:
    from .codex_retry_mail import load_mailbox, wait_for_mail
    from .codex_retry_notify import Notifier, load_notifications
else:
    from codex_retry_mail import load_mailbox, wait_for_mail
    from codex_retry_notify import Notifier, load_notifications


REVIEW_PROMPT = """请对当前工作目录中的 Nebula/Pebrel 仓库进行代码 review，用中文回答。
先阅读 AGENTS.md、CONTRIBUTING.md、docs/architecture.md、docs/project-constraints.md，
并遵守被审查文件所在目录的分层 AGENTS.md。只审查，不修改、提交或发布代码。
先审查工作区未提交改动（包括未跟踪源码），随后检查相关核心实现中的正确性、
进程/线程生命周期、取消与错误处理、输入/终端状态和权限边界。
忽略 tmp/ 中的重试日志及构建产物。不要运行网络请求、安装依赖或启动其他 agent。
只报告有代码证据且可采取行动的问题：严重程度、文件路径和行号、触发条件、
实际后果及最小修复建议。清楚区分已验证的问题与尚未验证的风险；不要凑数。
如果没有发现明确问题，直说，并说明审查范围与验证限制。输出完整的最终审查报告。
"""
RESUME_PROMPT = """继续完成本会话中尚未完成的只读代码审查。复用已经获得的证据和进度，
不要从头重复已完成的工作。仍然不修改、提交或发布代码，不发网络请求、不启动其他 agent。
核对当前文件后输出完整的最终中文审查报告；不要仅汇报重连成功或阶段性进展。
"""

# Codex maps HTTP 500 to the "high demand" sentence and HTTP 503 with
# server_is_overloaded/slow_down to "at capacity" (codex-api/src/api_bridge.rs).
# Other 5xx and plain 429 surface as "unexpected status …" / "exceeded retry
# limit, last status: …" (protocol/src/error.rs); for a relay they are the same
# server-side unavailability, as are transport drops. Auth, quota, usage-limit
# and unknown errors intentionally stay non-retryable.
HIGH_DEMAND_TERMS = (
    "currently experiencing high demand", "is at capacity", "server is overloaded",
    "server_is_overloaded", "overloaded_error", "connection failed:",
    "error while reading the server response", "stream disconnected before completion",
)
TRANSIENT_STATUS = re.compile(r"(?:unexpected status|last status:) (?:5\d\d|429)\b")
TERMINAL_STATUS = re.compile(r"(?:unexpected status|last status:) (?:400|401|403|404)\b")
TERMINAL_TERMS = ("insufficient_quota", "quota exceeded", "exceeded your current quota", "usage limit",
                  "invalid_api_key", "authentication_error", "permission_denied")
HEARTBEAT_SECONDS = 15

# Per-channel API keys reach Codex through this variable, never through argv.
API_KEY_VARIABLE = "CODEX_RETRY_API_KEY"
BARE_NAME = re.compile(r"[A-Za-z0-9_-]+")


@dataclass
class Events:
    completed: bool = False
    failed: bool = False
    failure: str = ""
    error: str = ""
    invalid: bool = False
    thread_id: str | None = None
    progressed: bool = False

    def accept(self, line: str) -> str | None:
        try:
            event = json.loads(line)
            if not isinstance(event, dict) or not isinstance(event.get("type"), str):
                raise ValueError("not an event")
        except (ValueError, TypeError):
            self.invalid = True
            return None
        kind = event["type"]
        if kind == "thread.started":
            try:
                self.thread_id = str(uuid.UUID(event["thread_id"]))
            except (ValueError, TypeError, AttributeError, KeyError):
                self.invalid = True
        elif kind == "turn.completed":
            self.completed = True
        elif kind == "turn.failed":
            self.failed = True
            self.failure = json.dumps(event.get("error", ""), ensure_ascii=False)
            return f"turn.failed: {self.failure}"
        elif kind == "error":
            self.error = str(event.get("message", ""))
            return f"error: {self.error}"
        # Never search tool output or agent prose for retry keywords.
        item = event.get("item")
        if isinstance(item, dict):
            item_type = item.get("type")
            if (kind == "item.completed" and item_type in {
                "reasoning", "agent_message", "command_execution", "mcp_tool_call", "web_search",
            }) or (kind == "item.started" and item_type in {"command_execution", "mcp_tool_call", "web_search"}):
                # turn.started 在请求被上游接纳前就会发出，不能据此报告“已经挤入”。
                self.progressed = True
        if kind in {"turn.started", "turn.completed"}:
            return kind
        if kind == "item.started" and isinstance(event.get("item"), dict):
            return "item.started: " + str(event["item"].get("type", "unknown"))
        if kind == "item.completed" and isinstance(event.get("item"), dict):
            item = event["item"]
            if item.get("type") == "agent_message":
                return str(item.get("text", ""))
        return None

    def outcome(self, returncode: int, report: str) -> str:
        if self.invalid:
            return "incomplete"
        if returncode == 0 and self.completed and not self.failed and report.strip():
            return "success"
        reason = (self.failure if self.failed else self.error).lower()
        if any(term in reason for term in TERMINAL_TERMS) or TERMINAL_STATUS.search(reason):
            return "failed"
        if any(term in reason for term in HIGH_DEMAND_TERMS) or TRANSIENT_STATUS.search(reason):
            return "high_demand"
        return "failed"


@dataclass(frozen=True)
class AttemptResult:
    outcome: str
    report: str
    thread_id: str | None = None
    progressed: bool = False


@dataclass
class Channel:
    name: str
    command: list[str]
    env: dict[str, str] = field(default_factory=dict)
    failures: int = 0
    ready_at: float = 0.0
    last_used: int = 0
    disabled: str = ""
    resume_id: str | None = None

    def summary(self, now: float) -> dict:
        return dict(name=self.name, failures=self.failures, disabled=self.disabled,
                    ready_in_seconds=round(max(0.0, self.ready_at - now), 3), resume_id=self.resume_id)


def intervals(value: str) -> tuple[float, ...]:
    try:
        values = tuple(float(part) for part in value.split(","))
        if not values or any(not math.isfinite(v) or v < 0.1 for v in values):
            raise ValueError
        return values
    except ValueError as exc:
        raise argparse.ArgumentTypeError("intervals must be comma-separated seconds >= 0.1") from exc


def parse_args(argv=None):
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--repo", type=Path, default=Path(__file__).resolve().parents[1])
    parser.add_argument("--codex", help="Codex executable or npm shim path")
    parser.add_argument("--channels", type=Path, help="TOML file listing [[channels]]; default: one channel from the Codex config")
    parser.add_argument("--intervals", type=intervals, default=intervals("1,2,3,4,5"))
    parser.add_argument("--max-attempts", type=int, default=0, help="0 = unlimited high-demand retries (counted across channels)")
    parser.add_argument("--attempt-timeout", type=float, default=3600, help="stop on timeout; do not replay")
    parser.add_argument("--automation", type=Path, help="TOML with [notifications] and/or [mailbox]; otherwise read --channels")
    parser.add_argument("--wait-mail", action="store_true", help="wait for a matching NEW success email before starting")
    parser.add_argument("--keep-awake", action="store_true", help="prevent Windows idle sleep while this runner is active")
    parser.add_argument("--fresh-attempts", action="store_true", help="start over instead of resuming a channel's partial review")
    parser.add_argument("--apply", action="store_true", help="start the review (default: preview only)")
    args = parser.parse_args(argv)
    if args.max_attempts < 0 or not math.isfinite(args.attempt_timeout) or args.attempt_timeout <= 0:
        parser.error("max-attempts must be >= 0 and attempt-timeout must be finite and > 0")
    args.repo = args.repo.resolve()
    if not args.repo.is_dir() or not (args.repo / ".git").exists():
        parser.error("repo must be an existing Git worktree")
    if args.channels is not None and not args.channels.is_file():
        parser.error("channels must be an existing TOML file")
    if args.automation is not None and not args.automation.is_file():
        parser.error("automation must be an existing TOML file")
    if args.wait_mail and args.automation is None and args.channels is None:
        parser.error("--wait-mail requires --automation or --channels with a [mailbox] table")
    if args.keep_awake and os.name != "nt":
        parser.error("--keep-awake uses the Windows idle-sleep API")
    return args


def codex_command(explicit: str | None) -> list[str]:
    executable = explicit or shutil.which("codex")
    if not executable:
        raise ValueError("Codex CLI was not found on this operating system's PATH")
    path = Path(executable).resolve()
    if os.name == "nt" and path.suffix.lower() in {".cmd", ".bat", ".ps1"}:
        # Avoid cmd.exe quoting/injection: execute the npm JS entry via node directly.
        entry = path.parent / "node_modules" / "@openai" / "codex" / "bin" / "codex.js"
        node = shutil.which("node")
        if not entry.is_file() or not node:
            raise ValueError("Cannot resolve npm Codex shim; supply the native codex.exe with --codex")
        return [node, str(entry)]
    return [str(path)]


def provider_config(codex_home: Path | None = None) -> tuple[Path, str]:
    """Return the config path and default provider name of a Codex home."""
    home = codex_home or Path(os.environ.get("CODEX_HOME", str(Path.home() / ".codex")))
    config = home / "config.toml"
    data = tomllib.loads(config.read_text(encoding="utf-8-sig")) if config.exists() else {}
    provider = data.get("model_provider", "openai")
    if not isinstance(provider, str) or not provider:
        raise ValueError(f"Invalid model_provider in {config}")
    return config, provider


def provider_overrides(provider: str) -> list[str]:
    # Codex splits `-c` keys on every "." without quote handling
    # (codex-rs/config/src/overrides.rs), so a quoted or dotted provider name
    # would silently address a different, empty provider table. Only bare
    # names can be overridden; otherwise Codex keeps its own retry budget and
    # each attempt merely takes longer before the failure surfaces.
    if not BARE_NAME.fullmatch(provider):
        return []
    prefix = f"model_providers.{provider}."
    return ["-c", prefix + "request_max_retries=0", "-c", prefix + "stream_max_retries=0"]


def load_channels(path: Path | None, command: list[str]) -> list[Channel]:
    """Build one Channel per [[channels]] entry, or a single default channel."""
    if path is None:
        _, provider = provider_config()
        return [Channel("default", [*command, *provider_overrides(provider)])]
    try:
        data = tomllib.loads(path.read_text(encoding="utf-8-sig"))
    except tomllib.TOMLDecodeError as exc:
        raise ValueError(f"{path}: {exc}") from exc
    entries = data.get("channels")
    if not isinstance(entries, list) or not entries:
        raise ValueError(f"{path}: expected at least one [[channels]] table")
    channels: list[Channel] = []
    for index, entry in enumerate(entries, 1):
        if not isinstance(entry, dict):
            raise ValueError(f"{path}: channel {index} is not a table")
        allowed = {"name", "provider", "model", "api_key", "api_key_env", "codex_home"}
        unknown = set(entry) - allowed
        if unknown:
            raise ValueError(f"{path}: channel {index} has unknown keys {sorted(unknown)}")
        for key in entry:
            if not isinstance(entry[key], str) or not entry[key].strip():
                raise ValueError(f"{path}: channel {index}: {key} must be a non-empty string")
        name = entry.get("name", f"channel-{index}")
        if any(channel.name == name for channel in channels):
            raise ValueError(f"{path}: duplicate channel name {name!r}")
        env: dict[str, str] = {}
        home = None
        if "codex_home" in entry:
            home = Path(entry["codex_home"]).expanduser().resolve()
            if not home.is_dir():
                raise ValueError(f"{path}: channel {name!r}: codex_home {home} is not a directory")
            env["CODEX_HOME"] = str(home)
        _, provider = provider_config(home)
        extra: list[str] = []
        if "provider" in entry:
            provider = entry["provider"]
            if not BARE_NAME.fullmatch(provider):
                raise ValueError(f"{path}: channel {name!r}: provider must be a bare [model_providers.*] key")
            extra += ["-c", "model_provider=" + json.dumps(provider)]
        extra += provider_overrides(provider)
        if "model" in entry:
            extra += ["-m", entry["model"]]
        if "api_key" in entry and "api_key_env" in entry:
            raise ValueError(f"{path}: channel {name!r}: use either api_key or api_key_env")
        key = entry.get("api_key")
        if "api_key_env" in entry:
            key = os.environ.get(entry["api_key_env"], "").strip()
            if not key:
                raise ValueError(f"{path}: channel {name!r}: environment variable {entry['api_key_env']} is empty")
        if key is not None:
            if not BARE_NAME.fullmatch(provider):
                raise ValueError(f"{path}: channel {name!r}: cannot inject a key into provider {provider!r}")
            # Deep-merged into the provider table: the key travels via the
            # environment and Codex skips its ChatGPT login for this channel.
            extra += ["-c", f"model_providers.{provider}.env_key=" + json.dumps(API_KEY_VARIABLE),
                      "-c", f"model_providers.{provider}.requires_openai_auth=false"]
            env[API_KEY_VARIABLE] = key
        channels.append(Channel(name, [*command, *extra], env))
    return channels


@contextmanager
def repo_lock(path: Path):
    with path.open("a+b") as handle:
        handle.seek(0)
        try:
            if os.name == "nt":
                import msvcrt
                if not handle.read(1):
                    handle.write(b"0")
                    handle.flush()
                handle.seek(0)
                msvcrt.locking(handle.fileno(), msvcrt.LK_NBLCK, 1)
            else:
                import fcntl
                fcntl.flock(handle, fcntl.LOCK_EX | fcntl.LOCK_NB)
        except OSError as exc:
            raise OSError(f"another runner is active for this repo (lock: {path})") from exc
        try:
            yield
        finally:
            if os.name == "nt":
                handle.seek(0)
                msvcrt.locking(handle.fileno(), msvcrt.LK_UNLCK, 1)
            else:
                fcntl.flock(handle, fcntl.LOCK_UN)


def stop_process(process):
    if process.poll() is not None:
        return
    try:
        if os.name == "nt":
            subprocess.run(["taskkill", "/PID", str(process.pid), "/T", "/F"],
                           stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL, check=False)
        else:
            os.killpg(process.pid, signal.SIGTERM)
    except ProcessLookupError:
        pass
    try:
        process.wait(timeout=5)
    except subprocess.TimeoutExpired:
        if os.name != "nt":
            os.killpg(process.pid, signal.SIGKILL)
        else:
            process.kill()
        process.wait(timeout=5)


def emit(message):
    print(f"[{datetime.now().astimezone().isoformat(timespec='seconds')}] {message}", flush=True)


def write_status(run: Path, state: str, attempt: int, *, announce=True, **fields):
    data = dict(state=state, attempt=attempt, runner_pid=os.getpid(),
                updated_at=datetime.now(timezone.utc).isoformat(), **fields)
    temp = run / "status.tmp"
    temp.write_text(json.dumps(data, ensure_ascii=False, indent=2) + "\n", encoding="utf-8")
    for remaining in range(19, -1, -1):
        try:
            temp.replace(run / "status.json")
            break
        except PermissionError:
            # Windows refuses to replace a file the GUI is reading right now.
            if not remaining:
                raise
            time.sleep(0.05)
    channel = fields.get("channel")
    if announce:
        emit(f"{state}: attempt {attempt}" + (f" ({channel})" if channel else ""))


@contextmanager
def keep_awake(enabled: bool):
    if not enabled:
        yield
        return
    import ctypes
    set_state = ctypes.WinDLL("kernel32", use_last_error=True).SetThreadExecutionState
    set_state.argtypes = [ctypes.c_uint32]
    set_state.restype = ctypes.c_uint32
    previous = set_state(0x80000001)  # 只阻止空闲睡眠，不强制点亮屏幕或改变系统电源计划。
    if not previous:
        raise OSError("Windows did not accept the idle-sleep request")
    try:
        emit("Windows idle sleep inhibited for this run; the display may still turn off.")
        yield
    finally:
        if not set_state(previous):
            emit("Windows idle-sleep state restoration was not acknowledged.")


def send_prompt(process, prompt: str):
    try:
        process.stdin.write(prompt.encode("utf-8"))
        process.stdin.close()
    except BrokenPipeError:
        pass
    except OSError as exc:
        # Windows reports a pipe closed by a fast-exiting child as EINVAL.
        if exc.errno != errno.EINVAL:
            raise


def run_attempt(command, prompt: str, run: Path, attempt: int, timeout: float,
                env: dict[str, str] | None = None, channel: str = "default", *,
                resume_id: str | None = None, on_progress=None, secret_env=()):
    if (run / "stop.request").exists():
        raise KeyboardInterrupt
    stem = f"attempt-{attempt:05d}"
    events_path = run / f"{stem}.jsonl"
    report_path = run / f"{stem}.md"
    state = Events()
    if resume_id:
        # 明确指定本渠道的 UUID，避免 --last 误接其他窗口或另一个账号的会话。
        command = [*command, "resume", "--output-last-message", str(report_path), resume_id, "-"]
    else:
        command = [*command, "--output-last-message", str(report_path), "-"]
    options = {"creationflags": subprocess.CREATE_NEW_PROCESS_GROUP} if os.name == "nt" else {
        "start_new_session": True,
    }
    # 邮箱和通知凭据不属于审查上下文，不向 Codex 及其工具子进程继承。
    environment = {key: value for key, value in os.environ.items() if key not in secret_env}
    environment.update(env or {})
    # Codex only writes its request telemetry (the HTTP status behind every
    # failure) to stderr when RUST_LOG is set; keep the user's level if any.
    # The otel target alone is ~5 KB per attempt versus ~18 KB for plain info.
    environment.setdefault("RUST_LOG", "codex_otel=info")
    options["env"] = environment
    with events_path.open("wb") as stdout, (run / f"{stem}.stderr.log").open("wb") as stderr:
        process = subprocess.Popen(command, stdin=subprocess.PIPE, stdout=stdout, stderr=stderr, **options)
        try:
            write_status(run, "running", attempt, channel=channel, codex_pid=process.pid)
            send_prompt(process, prompt)
            started = last_event = time.monotonic()
            deadline = started + timeout
            next_heartbeat = started + HEARTBEAT_SECONDS
            announced_progress = False

            def heartbeat():
                now = time.monotonic()
                write_status(run, "running", attempt, announce=False, channel=channel, codex_pid=process.pid,
                             thread_id=state.thread_id, progressed=state.progressed,
                             elapsed_seconds=round(now - started, 1), idle_seconds=round(now - last_event, 1))

            with events_path.open(encoding="utf-8", errors="replace") as reader:
                while True:
                    finished = process.poll() is not None
                    while True:
                        position = reader.tell()
                        line = reader.readline()
                        if not line:
                            break
                        if not line.endswith("\n") and not finished:
                            reader.seek(position)
                            break
                        message = state.accept(line)
                        last_event = time.monotonic()
                        if message:
                            emit(message)
                        if state.progressed and not announced_progress:
                            announced_progress = True
                            heartbeat()
                            if on_progress:
                                on_progress()
                    if finished:
                        break
                    if (run / "stop.request").exists():
                        raise KeyboardInterrupt
                    if time.monotonic() >= deadline:
                        raise TimeoutError("Codex attempt timed out; automatic retry stopped")
                    if time.monotonic() >= next_heartbeat:
                        heartbeat()
                        next_heartbeat = time.monotonic() + HEARTBEAT_SECONDS
                    time.sleep(0.2)
        finally:
            stop_process(process)
            if process.stdin and not process.stdin.closed:
                process.stdin.close()
    report = report_path.read_text(encoding="utf-8") if report_path.exists() else ""
    return AttemptResult(state.outcome(process.returncode, report), report, state.thread_id, state.progressed)


def wait_for_retry(run: Path, delay: float):
    deadline = time.monotonic() + delay
    while True:
        if (run / "stop.request").exists():
            raise KeyboardInterrupt
        remaining = deadline - time.monotonic()
        if remaining <= 0:
            return
        time.sleep(min(0.1, remaining))


def retry_review(args, channels: list[Channel], run: Path, attempt_fn=run_attempt,
                 sleep=None, clock=time.monotonic, notifier=None, secret_env=()):
    """Serial attempts; every channel keeps its own place in the backoff cycle."""
    attempt = 0
    last_outcome = "failed"

    def status(state, **fields):
        now = clock()
        write_status(run, state, attempt, channels=[c.summary(now) for c in channels], **fields)
        if notifier and state not in {"running", "retry_wait"}:
            notifier.publish("completed" if state == "completed" else "stopped", attempt,
                             state=state, channel=fields.get("channel"))

    try:
        while args.max_attempts == 0 or attempt < args.max_attempts:
            if (run / "stop.request").exists():
                raise KeyboardInterrupt
            live = [c for c in channels if not c.disabled]
            if not live:
                status(last_outcome)
                emit("Stopped: every channel failed for a non-transient reason. Inspect the JSONL and stderr.log files.")
                return 1
            now = clock()
            ready = [c for c in live if c.ready_at <= now]
            if not ready:
                soonest = min(live, key=lambda c: c.ready_at)
                delay = max(0.0, soonest.ready_at - now)
                status("retry_wait", channel=soonest.name, next_delay_seconds=round(delay, 3))
                emit(f"Waiting; retry on {soonest.name} in {delay:.2f}s. Ctrl+C to stop.")
                if sleep is None:
                    wait_for_retry(run, delay)
                else:
                    sleep(delay)
                soonest.ready_at = 0.0
                continue
            channel = min(ready, key=lambda c: c.last_used)
            attempt += 1
            channel.last_used = attempt
            def progress():
                if notifier:
                    notifier.publish("active", attempt, state="running", channel=channel.name)

            resume_id = None if args.fresh_attempts else channel.resume_id
            if resume_id:
                emit(f"Resuming the partial review on {channel.name}: {resume_id}")
            result = attempt_fn(channel.command, RESUME_PROMPT if resume_id else REVIEW_PROMPT, run, attempt,
                                args.attempt_timeout, channel.env, channel.name,
                                resume_id=resume_id, on_progress=progress, secret_env=secret_env)
            outcome, report = result.outcome, result.report
            if result.progressed and result.thread_id and not args.fresh_attempts:
                channel.resume_id = result.thread_id
            if outcome == "success":
                (run / "review.md").write_text(report, encoding="utf-8")
                status("completed", channel=channel.name, report=str(run / "review.md"))
                emit("Review complete.\a " + str(run / "review.md"))
                return 0
            if outcome != "high_demand":
                last_outcome = outcome
                channel.disabled = outcome
                emit(f"Channel {channel.name} disabled ({outcome}); see attempt-{attempt:05d}.jsonl and .stderr.log.")
                continue
            channel.failures += 1
            delay = args.intervals[(channel.failures - 1) % len(args.intervals)]
            channel.ready_at = clock() + delay
            emit(f"Transient failure on {channel.name}; it backs off {delay:g}s.")
        status("attempt_limit")
        return 1
    except KeyboardInterrupt:
        status("cancelled")
        return 130
    except (OSError, ValueError, TimeoutError) as exc:
        status("stopped", reason=str(exc))
        emit(str(exc))
        return 1


def main(argv=None):
    args = parse_args(argv)
    try:
        config, provider = provider_config()
        command = [*codex_command(args.codex), "exec", "--json", "--color", "never",
                   "--sandbox", "read-only", "--cd", str(args.repo)]
        channels = load_channels(args.channels, command)
        automation = args.automation or args.channels
        notification_config = load_notifications(automation)
        mailbox_config = load_mailbox(automation, [c.name for c in channels]) if args.wait_mail else None
        secret_env = tuple(value for section in (mailbox_config or {}, notification_config.get("smtp", {}),
                                                 notification_config.get("webhook", {}))
                           for name, value in section.items() if name.endswith("_env"))
        emit(f"OS: {os.name}; config: {config}; provider: {provider}; repo: {args.repo}")
        for channel in channels:
            emit(f"Channel {channel.name}: " + json.dumps(channel.command, ensure_ascii=False)
                 + (f" (env: {', '.join(sorted(channel.env))})" if channel.env else ""))
            if not any(part.endswith("stream_max_retries=0") for part in channel.command):
                emit(f"Channel {channel.name}: provider name is not a bare key; Codex keeps its own retries")
        emit(f"Retry delays: {args.intervals}; max attempts: {args.max_attempts} (0 = unlimited)")
        emit("Partial review recovery: " + ("fresh attempts" if args.fresh_attempts else "resume the same channel's session"))
        transports = [name for name in ("smtp", "webhook") if name in notification_config]
        emit("Notifications: " + (", ".join(transports) if transports else "local journal only"))
        if mailbox_config:
            emit(f"Email gate: new matching mail for channel {mailbox_config['channel']}; poll {mailbox_config['poll_seconds']:g}s")
        if not args.apply:
            emit("Preview only. Add --apply to start the read-only review.")
            return 0
        logs = args.repo / "tmp" / "codex-retry"
        logs.mkdir(parents=True, exist_ok=True)
        with repo_lock(logs / "runner.lock"):
            run = Path(tempfile.mkdtemp(prefix=datetime.now().strftime("%Y%m%d-%H%M%S-"), dir=logs))
            emit(f"Logs: {run}")
            # 通知收尾也属于本次运行，先关闭投递线程再撤销防空闲睡眠请求。
            with keep_awake(args.keep_awake), Notifier(notification_config, run, emit) as notifier:
                try:
                    if mailbox_config:
                        def mail_status(state, **fields):
                            write_status(run, state, 0, **fields)

                        preferred = wait_for_mail(mailbox_config, run, mail_status, wait_for_retry, emit)
                        channels.sort(key=lambda channel: channel.name != preferred)
                    return retry_review(args, channels, run, notifier=notifier, secret_env=secret_env)
                except (KeyboardInterrupt, OSError, ValueError, TimeoutError) as exc:
                    state = "cancelled" if isinstance(exc, KeyboardInterrupt) else "stopped"
                    write_status(run, state, 0, reason=str(exc))
                    notifier.publish("stopped", 0, state=state)
                    emit(f"Runner {state}: {exc}")
                    return 130 if state == "cancelled" else 1
    except (OSError, ValueError) as exc:
        emit(f"Cannot start: {exc}")
        return 1


if __name__ == "__main__":
    def interrupted(signum, frame):
        raise KeyboardInterrupt

    signal.signal(signal.SIGTERM, interrupted)
    if os.name == "nt":
        signal.signal(signal.SIGBREAK, interrupted)
    raise SystemExit(main())
