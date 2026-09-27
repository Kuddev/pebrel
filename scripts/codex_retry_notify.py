"""Local notification journal with optional outbound SMTP / hosted webhooks."""

from __future__ import annotations

from datetime import datetime, timezone
from email.message import EmailMessage
import json
import math
import os
from pathlib import Path
import queue
import smtplib
import ssl
import threading
import time
import tomllib
import urllib.error
import urllib.parse
import urllib.request


LABELS = {"active": "任务已有实际进展", "completed": "审查完成", "stopped": "审查已停止"}


def load_notifications(path: Path | None) -> dict:
    if path is None:
        return {}
    data = tomllib.loads(path.read_text(encoding="utf-8-sig")).get("notifications", {})
    if not isinstance(data, dict) or set(data) - {"events", "timeout", "smtp", "webhook"}:
        raise ValueError("notifications must contain only events, timeout, smtp and webhook")
    if not data:
        return {}
    events = data.get("events", list(LABELS))
    if not isinstance(events, list) or any(not isinstance(e, str) or e not in LABELS for e in events):
        raise ValueError("notifications.events must be a list of active/completed/stopped")
    timeout = data.get("timeout", 8)
    if isinstance(timeout, bool) or not isinstance(timeout, (int, float)) or not math.isfinite(timeout) or not 0 < timeout <= 30:
        raise ValueError("notifications.timeout must be finite and in (0, 30] seconds")
    config = {"events": events, "timeout": timeout}
    for kind, allowed, required in (
        ("smtp", {"host", "port", "security", "sender", "recipients", "username_env", "password_env"},
         {"host", "sender", "recipients", "username_env", "password_env"}),
        ("webhook", {"url_env", "format"}, {"url_env"}),
    ):
        if kind not in data:
            continue
        values = data[kind]
        if not isinstance(values, dict) or set(values) - allowed or required - set(values):
            raise ValueError(f"notifications.{kind}: check required/unknown fields")
        values = dict(values)
        for name, value in values.items():
            if name not in {"port", "recipients"} and (
                not isinstance(value, str) or not value.strip() or any(c in value for c in "\r\n\0")
            ):
                raise ValueError(f"notifications.{kind}.{name} must be a non-empty single-line string")
        for name in ("username", "password") if kind == "smtp" else ("url",):
            value = os.environ.get(values[name + "_env"], "")
            if not value or any(c in value for c in "\r\n\0"):
                raise ValueError(f"notifications.{kind}.{name}_env must name a populated environment variable")
            values[name] = value
        if kind == "smtp":
            security = values.setdefault("security", "ssl")
            if security not in {"ssl", "starttls"}:
                raise ValueError("notifications.smtp.security must be ssl or starttls")
            port = values.setdefault("port", 465 if security == "ssl" else 587)
            if isinstance(port, bool) or not isinstance(port, int) or not 1 <= port <= 65535:
                raise ValueError("notifications.smtp.port must be in 1..65535")
            addresses = values["recipients"]
            if not isinstance(addresses, list) or not addresses:
                raise ValueError("notifications.smtp.recipients must be a non-empty list")
            for address in [values["sender"], *addresses]:
                if not isinstance(address, str) or address.count("@") != 1 or any(c.isspace() or c in ",;<>\0" for c in address):
                    raise ValueError("notifications.smtp: use plain email addresses")
        else:
            url = urllib.parse.urlsplit(values["url"])
            local = url.hostname in {"localhost", "127.0.0.1", "::1"}
            if not url.hostname or url.username or url.password or url.fragment or (
                url.scheme != "https" and not (local and url.scheme == "http")
            ):
                raise ValueError("notifications.webhook: use HTTPS (HTTP is supported only on loopback)")
            if values.setdefault("format", "generic") not in {"generic", "feishu", "dingtalk", "wecom"}:
                raise ValueError("notifications.webhook.format must be generic/feishu/dingtalk/wecom")
        config[kind] = values
    return config


def notification_text(event: dict) -> str:
    # 只发送状态摘要；报告、提示词、凭据和本机绝对路径留在本地。
    lines = [LABELS[event["event"]], f"运行：{event['run']}", f"尝试：{event['attempt']}"]
    if event.get("channel"):
        lines.append(f"渠道：{event['channel']}")
    if event["event"] == "completed":
        lines.append("完整报告已保存到本机 review.md。")
    elif event["event"] == "active":
        lines.append("Codex 已产生实际工作事件，正在继续任务；这不是最终完成通知。")
    else:
        lines.append(f"结束状态：{event['state']}；请查看本机 status.json 和日志。")
    return "\n".join(lines)


class NoRedirect(urllib.request.HTTPRedirectHandler):
    def redirect_request(self, req, fp, code, msg, headers, newurl):
        # 通知地址就是用户指定的接收方，不随重定向转发状态摘要。
        return None


def deliver(kind: str, config: dict, event: dict, timeout: float):
    text = notification_text(event)
    if kind == "smtp":
        message = EmailMessage()
        message["Subject"] = "[Codex Retry] " + LABELS[event["event"]]
        message["From"] = config["sender"]
        message["To"] = ", ".join(config["recipients"])
        message.set_content(text, charset="utf-8")
        context = ssl.create_default_context()
        if config["security"] == "ssl":
            client = smtplib.SMTP_SSL(config["host"], config["port"], timeout=timeout, context=context)
        else:
            client = smtplib.SMTP(config["host"], config["port"], timeout=timeout)
        try:
            if config["security"] == "starttls":
                client.starttls(context=context)
            client.login(config["username"], config["password"])
            rejected = client.send_message(message)
            if rejected:
                # 部分收件人已接收时不整封重发，避免向成功收件人重复投递。
                raise ValueError("partial_recipient_delivery")
        finally:
            # DATA 已获接收后，QUIT 断连不应把一次成功投递变成整封重发。
            try:
                client.quit()
            except (OSError, smtplib.SMTPException):
                try:
                    client.close()
                except OSError:
                    pass
        return
    form = config["format"]
    if form == "feishu":
        payload = {"msg_type": "text", "content": {"text": text}}
    elif form in {"dingtalk", "wecom"}:
        payload = {"msgtype": "text", "text": {"content": text}}
    else:
        payload = {**event, "text": text}
    request = urllib.request.Request(config["url"], json.dumps(payload, ensure_ascii=False).encode("utf-8"),
                                     {"Content-Type": "application/json; charset=utf-8"}, method="POST")
    with urllib.request.build_opener(NoRedirect()).open(request, timeout=timeout) as response:
        body = response.read(65537)
        if len(body) > 65536:
            raise ValueError("webhook_response_too_large")
        if form != "generic":
            reply = json.loads(body)
            key = "code" if form == "feishu" else "errcode"
            if not isinstance(reply, dict) or reply.get(key) != 0:
                raise ValueError("webhook_not_accepted")


def retryable(exc: Exception) -> bool:
    if isinstance(exc, urllib.error.HTTPError):
        return exc.code == 429 or 500 <= exc.code <= 599
    if isinstance(exc, smtplib.SMTPResponseException):
        return 400 <= exc.smtp_code <= 499
    return isinstance(exc, (OSError, urllib.error.URLError, smtplib.SMTPServerDisconnected))


class Notifier:
    """One worker per run; bounded deliveries never restart the model task."""

    def __init__(self, config: dict, run: Path, emit):
        self.config, self.run, self.emit = config, run, emit
        self.transports = [name for name in ("smtp", "webhook") if name in config]
        self.events = set()
        self.lock = threading.Lock()
        self.pending = queue.Queue()
        self.worker = None

    def __enter__(self):
        if self.transports:
            self.worker = threading.Thread(target=self._work, name="codex-retry-notifications")
            self.worker.start()
        return self

    def __exit__(self, *exc):
        if self.worker:
            self.pending.put(None)
            self.worker.join()

    def record(self, event: dict, **fields):
        row = {**event, **fields, "updated_at": datetime.now(timezone.utc).isoformat()}
        try:
            with self.lock, (self.run / "notifications.jsonl").open("a", encoding="utf-8") as handle:
                handle.write(json.dumps(row, ensure_ascii=False) + "\n")
        except OSError as exc:
            self.emit(f"Notification journal error: {type(exc).__name__}")

    def publish(self, event: str, attempt: int, *, state: str, channel: str | None = None):
        if event in self.events:
            return
        self.events.add(event)
        data = dict(event=event, run=self.run.name, attempt=attempt, state=state, channel=channel)
        enabled = bool(self.transports) and event in self.config.get("events", LABELS)
        self.record(data, delivery="queued" if enabled else "local")
        if enabled:
            self.pending.put(data)

    def _work(self):
        while (event := self.pending.get()) is not None:
            for kind in self.transports:
                for attempt in range(1, 4):
                    try:
                        deliver(kind, self.config[kind], event, self.config["timeout"])
                    except (OSError, ValueError, smtplib.SMTPException) as exc:
                        again = attempt < 3 and retryable(exc)
                        status = "retrying" if again else "failed"
                        # 异常正文可能含邮箱或带 token 的 URL，只记录类型与状态码。
                        self.record(event, transport=kind, delivery=status, delivery_attempt=attempt,
                                    error=type(exc).__name__, code=getattr(exc, "code", getattr(exc, "smtp_code", None)))
                        if again:
                            time.sleep(attempt)
                            continue
                    else:
                        status = "accepted"
                        self.record(event, transport=kind, delivery=status, delivery_attempt=attempt)
                    self.emit(f"Notification {event['event']} via {kind}: {status}")
                    break
