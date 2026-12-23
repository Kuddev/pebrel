"""Bounded, fail-open provider hook delivery to the owning SSH terminal."""
import base64
import errno
from contextlib import contextmanager
import fcntl
import hashlib
import json
import os
from pathlib import Path
import re
import select
import shlex
import signal
import stat
import subprocess
import sys
import time

MAX_PAYLOAD = 1024 * 1024
MAX_ENVELOPE = 64 * 1024
MAX_STREAM_FILES = 4096


def provider_argv_matches(source, argv):
    arguments = argv[:3]
    provider_paths = {"claude": "@anthropic-ai/claude-code/", "pi": "/pi-coding-agent/"}
    path_match = source in provider_paths and any(provider_paths[source] in arg for arg in arguments)
    return path_match or any(os.path.basename(arg) in (source, source + ".js", source + ".exe") for arg in arguments)


def process_identity(source):
    """Resolve ancestry here, never accept a PID claimed by provider JSON."""
    pid = os.getppid()
    for _ in range(48):
        try:
            stat = Path(f"/proc/{pid}/stat").read_text()
            fields = stat[stat.rfind(")") + 2:].split()
            argv = [arg.decode("utf-8", "replace") for arg in Path(f"/proc/{pid}/cmdline").read_bytes().split(b"\0")[:3]]
            if provider_argv_matches(source, argv):
                return f"{pid}:{fields[19]}"
            parent = int(fields[1])
            if parent <= 1 or parent == pid:
                break
            pid = parent
        except (OSError, ValueError, IndexError):
            break
    # macOS/BSD: ps supplies the process epoch. No local-host PID is fabricated.
    pid = os.getppid()
    for _ in range(24):
        try:
            row = subprocess.check_output(
                ["ps", "-ww", "-p", str(pid), "-o", "ppid=", "-o", "lstart=", "-o", "args="],
                stderr=subprocess.DEVNULL, timeout=0.15,
            ).decode().strip().split(None, 6)
            if len(row) != 7:
                break
            # Interpreted providers report the interpreter as comm. Apply the
            # same bounded argument-position rules as the native process table.
            if provider_argv_matches(source, shlex.split(row[6])):
                epoch = hashlib.sha256(" ".join(row[1:6]).encode()).hexdigest()[:16]
                return f"{pid}:{epoch}"
            parent = int(row[0])
            if parent <= 1 or parent == pid:
                break
            pid = parent
        except (OSError, ValueError, subprocess.SubprocessError):
            break
    return None


def bounded_payload(args):
    native = args[0] == "codex" and len(args) > 1 and args[1] in ("--hooks=turns", "--hooks=full")
    if args[0] == "claude" or native:
        raw = sys.stdin.buffer.read(MAX_PAYLOAD + 1)
        if len(raw) > MAX_PAYLOAD:
            while sys.stdin.buffer.read(65536):
                pass
            return None, native
    else:
        raw = args[-1].encode("utf-8") if len(args) > 1 else b""
    if len(raw) > MAX_PAYLOAD:
        return None, native
    payload = json.loads(raw)
    return payload if isinstance(payload, dict) else None, native


@contextmanager
def stream_state(token, identity):
    root = Path(os.environ.get("XDG_CACHE_HOME", Path.home() / ".cache")) / "pebrel/hooks"
    root.mkdir(parents=True, exist_ok=True, mode=0o700)
    if any(parent.is_symlink() for parent in [root, *root.parents]):
        raise ValueError("hook cache contains a symbolic link")
    stream = hashlib.sha256((token + ":" + identity).encode()).hexdigest()
    path = root / stream
    if not path.exists():
        count = 0
        for scanned, old in enumerate(root.iterdir()):
            if scanned >= MAX_STREAM_FILES:
                raise ValueError("hook cache cleanup reached its scan budget")
            count += 1
            if re.fullmatch(r"[a-f0-9]{64}", old.name) and not old.is_symlink():
                try:
                    if time.time() - old.stat().st_mtime > 7 * 86400:
                        old.unlink()
                        count -= 1
                except OSError:
                    pass
            if count >= MAX_STREAM_FILES - 2:
                raise ValueError("hook cache is full")
    # Serialize every writer to this terminal, including child Agent processes.
    # Sequence identity remains per process; two OSC frames must never interleave.
    lock_name = hashlib.sha256((token + ":channel").encode()).hexdigest()
    lock_fd = os.open(root / lock_name, os.O_RDWR | os.O_CREAT | os.O_NOFOLLOW, 0o600)
    with os.fdopen(lock_fd, "a+b") as lock:
        deadline = time.monotonic() + 0.3
        while True:
            try:
                fcntl.flock(lock, fcntl.LOCK_EX | fcntl.LOCK_NB)
                break
            except BlockingIOError:
                if time.monotonic() >= deadline:
                    raise TimeoutError("hook channel is busy")
                time.sleep(0.005)
        os.utime(root / lock_name, None)
        state_fd = os.open(path, os.O_RDWR | os.O_CREAT | os.O_NOFOLLOW, 0o600)
        with os.fdopen(state_fd, "a+b") as state:
            yield state


def completion_field(source, native, payload):
    if (source == "claude" or native) and payload.get("hook_event_name") == "Stop":
        return "last_assistant_message"
    if source == "codex" and not native and payload.get("type") == "agent-turn-complete":
        return "last-assistant-message"
    if source in ("opencode", "pi") and payload.get("kind") == "done":
        return "message"
    return None


def encode_envelope(header, payload):
    return header.encode() + b"\n" + json.dumps(
        payload, separators=(",", ":"), ensure_ascii=False
    ).encode("utf-8")


def send(source, native, mode, payload, token, owner=None, route=None, deadline=None):
    payload.pop("pebrel_truncated_output", None)
    owner = owner or process_identity(source)
    with stream_state(token, owner or source) as state:
        state.seek(0)
        previous = state.read(32)
        sequence = int(previous or b"0") + 1
        if sequence > 2**64 - 1:
            return
        state.seek(0)
        state.truncate()
        state.write(str(sequence).encode())
        state.flush()
        payload["bridge_sequence"] = sequence
        header = f"nebula-hook/1 source={source}"
        if owner:
            header += " process=" + owner
        if route:
            header += " tmux=" + route["context"]
        if native:
            header += " codex_hooks=" + mode.split("=", 1)[1]
        envelope = encode_envelope(header, payload)
        if len(envelope) > MAX_ENVELOPE:
            keep = ("hook_event_name", "type", "kind", "session_id", "session_file", "transcript_path", "thread-id", "turn_id", "turn-id", "source", "bridge_instance", "bridge_sequence", "event_id", "notification_type", "permission_mode", "stop_reason", "error", "background_tasks", "agent_id", "agent_type")
            compact = {key: payload[key] for key in keep if key in payload}
            prompt_id = payload.get("prompt_id")
            if source == "claude" and isinstance(prompt_id, str) and re.fullmatch(r"[a-zA-Z0-9_-]{1,128}", prompt_id):
                compact["prompt_id"] = prompt_id
            if payload.get("tool_name") in ("request_user_input", "request_user_input_async", "AskUserQuestion") and payload.get("tool_input") is not None:
                compact.update(tool_name=payload["tool_name"], tool_input=payload["tool_input"])
            if source == "opencode" and payload.get("outcome") in ("succeeded", "failed", "cancelled"):
                compact["outcome"] = payload["outcome"]
            envelope = encode_envelope(header, compact)
            if len(envelope) > MAX_ENVELOPE and compact.get("hook_event_name") == "StopFailure":
                # StopFailure alone signals failure. Never lose the turn boundary
                # because the optional provider diagnostic filled the frame.
                error = compact.pop("error", None)
                envelope = encode_envelope(header, compact)
                if isinstance(error, str) and len(error) > 512:
                    preview = encode_envelope(header, {**compact, "error": error[:512] + " [truncated]"})
                    if len(preview) <= MAX_ENVELOPE:
                        envelope = preview
            field = completion_field(source, native, payload)
            answer = payload.get(field)
            if field and isinstance(answer, str):
                with_answer = None
                if len(answer) <= MAX_ENVELOPE - len(envelope):
                    with_answer = encode_envelope(header, {**compact, field: answer})
                if with_answer and len(with_answer) <= MAX_ENVELOPE:
                    envelope = with_answer
                elif len(answer) > 4000:
                    # Never put a prefix in a field consumed as the complete answer.
                    preview = encode_envelope(header, {**compact, "pebrel_truncated_output": answer[:4000]})
                    if len(preview) <= MAX_ENVELOPE:
                        envelope = preview
        if len(envelope) > MAX_ENVELOPE:
            return
        osc = b"\x1b]777;nebula-hook;" + token.encode() + b";" + base64.b64encode(envelope) + b"\x07"
        recover = source == "codex" or (source == "claude" and payload.get("hook_event_name") == "SessionEnd")
        write_terminal(osc, source, route, deadline, terminal_owner=owner if recover else None)


def open_foreground_terminal(source, owner, flags):
    """Recover a detached hook's foreground Linux PTY, never a payload-supplied PID."""
    if sys.platform != "linux" or source not in ("claude", "codex") or not owner:
        return None
    pid, _, epoch = owner.partition(":")
    if not pid.isdecimal() or not epoch.isdecimal():
        return None
    proc = Path("/proc") / pid
    stdin = proc / "fd/0"
    try:
        if source == "codex":
            # Only the installed native binary can use this fallback. An argv
            # match alone also finds wrappers and unrelated commands.
            installed = (Path.home() / ".local/bin/codex").stat()
            if proc.stat().st_uid != os.geteuid() or not os.path.samestat(installed, (proc / "exe").stat()):
                return None
        tty = os.readlink(stdin)
        if not re.fullmatch(r"/dev/pts/[0-9]+", tty):
            return None
        fd = os.open(tty, flags | os.O_NOCTTY)
    except OSError:
        return None
    try:
        info = os.fstat(fd)
        owner_stable = source != "codex" or (
            process_identity(source) == owner and os.path.samestat(installed, (proc / "exe").stat())
        )
        raw = (proc / "stat").read_text(encoding="utf-8")
        fields = raw[raw.rfind(")") + 2:].split()
        if (owner_stable and stat.S_ISCHR(info.st_mode) and info.st_uid == os.geteuid() and os.isatty(fd)
                and fields[19] == epoch and int(fields[2]) > 0 and fields[2] == fields[5]
                and info.st_rdev == (int(fields[4]) & 0xffffffff)
                and os.path.samestat(info, stdin.stat())):
            return fd
    except (OSError, ValueError, IndexError):
        pass
    os.close(fd)
    return None


def write_terminal(osc, source=None, route=None, deadline=None, *, terminal_owner=None):
    flags = os.O_WRONLY | os.O_NONBLOCK | os.O_NOFOLLOW
    try:
        fd = os.open(route["tty"] if route else "/dev/tty", flags)
    except OSError as error:
        if route or source not in ("claude", "codex") or error.errno != errno.ENXIO:
            raise
        fd = open_foreground_terminal(source, terminal_owner, flags)
        if fd is None:
            if source != "claude":
                raise
            # Interactive Claude consumes terminalSequence for other hooks but
            # does not relay it during SessionEnd.
            print(json.dumps({"terminalSequence": osc.decode("ascii")}), flush=True)
            return
    offset = 0
    deadline = min(deadline or float("inf"), time.monotonic() + 0.5)
    previous_alarm = None
    try:
        if route:
            info = os.fstat(fd)
            if not stat.S_ISCHR(info.st_mode) or info.st_rdev != route["device"]:
                raise ValueError("SSH terminal identity changed")
            # tmux writes to this PTY too. Linux holds the TTY write lock for a
            # whole blocking write, so repaints cannot split the frame. The timer
            # keeps the deadline by turning the descriptor non-blocking again.
            previous_alarm = signal.signal(signal.SIGALRM, lambda *_: os.set_blocking(fd, False))
            os.set_blocking(fd, True)
            signal.setitimer(signal.ITIMER_REAL, max(deadline - time.monotonic(), 0.001), 0.05)
        while offset < len(osc):
            remaining = deadline - time.monotonic()
            if remaining <= 0 or not select.select([], [fd], [], remaining)[1]:
                raise TimeoutError("terminal output is full")
            try:
                offset += os.write(fd, osc[offset:])
            except BlockingIOError:
                continue
    finally:
        if previous_alarm is not None:
            signal.setitimer(signal.ITIMER_REAL, 0)
            signal.signal(signal.SIGALRM, previous_alarm)
            os.set_blocking(fd, False)
        if 0 < offset < len(osc):
            # Cancel a partial OSC so a failed hook cannot swallow future output.
            try:
                if select.select([], [fd], [], 0.1)[1]:
                    os.write(fd, b"\x18")
            except OSError:
                pass
        os.close(fd)


def run(args):
    if not args or args[0] not in ("claude", "codex", "opencode", "pi"):
        return
    try:
        payload, native = bounded_payload(args)
        token = os.environ.get("PEBREL_REMOTE_HOOK_TOKEN", os.environ.get("NEBULA_REMOTE_HOOK_TOKEN", ""))
        if payload is not None and (args[0] != "claude" or not os.environ.get("GROK_HOOK_NAME")):
            mode = args[1] if native else ""
            if os.environ.get("TMUX"):
                from remote_tmux import destinations
                deadline = time.monotonic() + 2
                owner = process_identity(args[0])
                for route in destinations(owner, deadline):
                    if time.monotonic() >= deadline:
                        break
                    try:
                        send(args[0], native, mode, payload, route["token"], owner, route, deadline)
                    except (OSError, ValueError, TimeoutError):
                        continue
            elif re.fullmatch(r"[a-fA-F0-9]{32}", token):
                send(args[0], native, mode, payload, token)
    finally:
        # A malformed payload, unavailable TTY or delivery failure must never
        # suppress the user's original notifier (also outside Pebrel).
        if args[:2] == ["codex", "--chain"] and len(args) >= 4:
            subprocess.Popen(args[2:], stdin=subprocess.DEVNULL, stdout=subprocess.DEVNULL,
                             stderr=subprocess.DEVNULL, start_new_session=True)


if __name__ == "__main__":
    try:
        run(sys.argv[1:])
    except Exception:
        pass
