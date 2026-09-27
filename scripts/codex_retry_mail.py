"""Read-only IMAP gate: a matching new email starts a fixed local review."""

from __future__ import annotations

from email import policy
from email.parser import BytesParser
from email.utils import parseaddr
import imaplib
import math
import os
from pathlib import Path
import ssl
import time
import tomllib


def load_mailbox(path: Path | None, channels: list[str]) -> dict:
    if path is None:
        raise ValueError("--wait-mail requires [mailbox] in --automation or --channels")
    values = tomllib.loads(path.read_text(encoding="utf-8-sig")).get("mailbox")
    required = {"host", "username_env", "password_env", "sender", "subject_contains", "channel"}
    allowed = required | {"port", "folder", "body_contains", "poll_seconds", "timeout", "wait_timeout"}
    if not isinstance(values, dict) or required - set(values) or set(values) - allowed:
        raise ValueError("mailbox: check required/unknown fields")
    values = dict(values)
    for name in required | ({"folder", "body_contains"} & set(values)):
        value = values[name]
        if not isinstance(value, str) or not value.strip() or any(c in value for c in "\r\n\0"):
            raise ValueError(f"mailbox.{name} must be a non-empty single-line string")
    if values["channel"] not in channels:
        raise ValueError("mailbox.channel must name a configured channel")
    if parseaddr(values["sender"])[1] != values["sender"] or "@" not in values["sender"]:
        raise ValueError("mailbox.sender must be a plain email address")
    for name in ("username", "password"):
        value = os.environ.get(values[name + "_env"], "")
        if not value or any(c in value for c in "\r\n\0"):
            raise ValueError(f"mailbox.{name}_env must name a populated environment variable")
        values[name] = value
    for name, default, minimum, maximum in (
        ("poll_seconds", 15, 5, 300), ("timeout", 10, 1, 30), ("wait_timeout", 86400, 1, 604800),
    ):
        value = values.setdefault(name, default)
        if isinstance(value, bool) or not isinstance(value, (int, float)) or not math.isfinite(value) or not minimum <= value <= maximum:
            raise ValueError(f"mailbox.{name} must be finite and in [{minimum}, {maximum}]")
    port = values.setdefault("port", 993)
    if isinstance(port, bool) or not isinstance(port, int) or not 1 <= port <= 65535:
        raise ValueError("mailbox.port must be in 1..65535")
    values.setdefault("folder", "INBOX")
    return values


def matches_mail(raw: bytes, config: dict, *, headers_only=False) -> bool:
    message = BytesParser(policy=policy.default).parsebytes(raw)
    sender = parseaddr(str(message.get("From", "")))[1]
    if sender.casefold() != config["sender"].casefold():
        return False
    if config["subject_contains"].casefold() not in str(message.get("Subject", "")).casefold():
        return False
    if headers_only or "body_contains" not in config:
        return True
    for part in message.walk():
        if part.get_content_type() not in {"text/plain", "text/html"} or part.get_content_disposition() == "attachment":
            continue
        try:
            body = part.get_content()
        except (LookupError, UnicodeError, ValueError):
            continue
        if isinstance(body, str) and config["body_contains"].casefold() in body.casefold():
            return True
    return False


def _number(client, name: str) -> int:
    _, values = client.response(name)
    if not values or not isinstance(values[0], bytes) or not values[0].isdigit() or int(values[0]) < 1:
        raise ValueError(f"Mailbox did not supply a valid {name}")
    return int(values[0])


def _close(client):
    if client is not None:
        try:
            client.logout()
        except (OSError, imaplib.IMAP4.error):
            try:
                client.shutdown()
            except OSError:
                pass


def wait_for_mail(config: dict, run: Path, status, wait, emit, *, clock=time.monotonic, factory=None) -> str:
    """Keep the UID watermark across reconnects; never read mail into a prompt."""
    factory = factory or imaplib.IMAP4_SSL
    client = None
    validity = cursor = None
    deadline = clock() + config["wait_timeout"]
    try:
        while True:
            if (run / "stop.request").exists():
                raise KeyboardInterrupt
            if clock() >= deadline:
                raise TimeoutError("Mailbox wait timed out before a matching new email arrived")
            try:
                if client is None:
                    client = factory(config["host"], config["port"], ssl_context=ssl.create_default_context(),
                                     timeout=config["timeout"])
                    if client.login(config["username"], config["password"])[0] != "OK":
                        raise ValueError("Mailbox login was not accepted")
                    folder = '"' + config["folder"].replace("\\", "\\\\").replace('"', '\\"') + '"'
                    if client.select(folder, readonly=True)[0] != "OK":
                        raise ValueError("Mailbox folder could not be selected read-only")
                    current_validity = _number(client, "UIDVALIDITY")
                    if validity is None:
                        validity, cursor = current_validity, _number(client, "UIDNEXT") - 1
                        emit("Mailbox listener ready; only newly arriving mail can start the review.")
                    elif current_validity != validity:
                        raise ValueError("Mailbox UIDVALIDITY changed; restart the listener to establish a new baseline")
                result, data = client.uid("search", None, f"UID {cursor + 1}:*")
                if result != "OK" or not data or not isinstance(data[0], bytes):
                    raise ValueError("Mailbox UID search returned an incomplete result")
                # IMAP 的 n:* 在 n 大于当前最大 UID 时也可能返回旧邮件，必须再按水位过滤。
                uids = sorted({int(value) for value in data[0].split() if int(value) > cursor})
                for uid in uids[:50]:
                    if (run / "stop.request").exists():
                        raise KeyboardInterrupt
                    if clock() >= deadline:
                        raise TimeoutError("Mailbox wait timed out before a matching new email arrived")
                    result, parts = client.uid("fetch", str(uid), "(BODY.PEEK[]<0.65537>)")
                    if result != "OK" or not isinstance(parts, list):
                        raise ValueError("Mailbox message fetch returned an incomplete result")
                    bodies = [part[1] for part in parts if isinstance(part, tuple) and isinstance(part[1], bytes)]
                    if len(bodies) != 1:
                        raise ValueError("Mailbox message body was missing or ambiguous")
                    matched = matches_mail(bodies[0], config)
                    if not matched and len(bodies[0]) > 65536 and matches_mail(bodies[0], config, headers_only=True):
                        # 多取一字节识别截断；相关邮件过长时显式停止，不静默越过可能的成功信号。
                        raise ValueError("Matching notification exceeds 64 KiB before its body marker; use a unique subject marker")
                    cursor = uid
                    if matched:
                        status("mail_ready", channel=config["channel"], mail_uid=uid, mail_uidvalidity=validity)
                        emit(f"New success email matched channel {config['channel']}; starting the local review.")
                        return config["channel"]
                status("mail_wait", channel=config["channel"], mail_uid=cursor, mail_uidvalidity=validity,
                       next_delay_seconds=config["poll_seconds"])
            except (OSError, imaplib.IMAP4.abort) as exc:
                _close(client)
                client = None
                status("mail_wait", channel=config["channel"], mail_uid=cursor, mail_uidvalidity=validity,
                       mail_error=type(exc).__name__, next_delay_seconds=config["poll_seconds"])
                emit(f"Mailbox connection interrupted ({type(exc).__name__}); reconnecting after the poll interval.")
            except imaplib.IMAP4.error as exc:
                raise ValueError("Mailbox protocol/login failed; check the IMAP settings and app password") from exc
            wait(run, min(config["poll_seconds"], max(0, deadline - clock())))
    finally:
        _close(client)
