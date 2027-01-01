//! Local/SSH wire envelope parsing and provider normalization.

use serde_json::Value;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

use super::payload::*;
use super::{
    AiHookEvent, AiHookKind, AiPermissionMode, AiTurnOutcome, AttentionContext, CodexHookMode,
};

const ID_MAX_CHARS: usize = 512;

/// Claude-style payloads, including the explicitly installed external DSH bridge.
pub(super) fn claude_style(source: &str) -> bool {
    matches!(source, "claude" | "qoder" | "codebuddy" | "qwen" | "droid" | "dsh")
}
const TURN_RESULT_MAX_CHARS: usize = 4_000;
static RECEIVE_SEQUENCE: AtomicU64 = AtomicU64::new(1);

/// First sequence a freshly received hook can have at this point.
pub(crate) fn next_receive_sequence() -> u64 {
    RECEIVE_SEQUENCE.load(Ordering::Relaxed)
}

pub(super) fn allocate_receive_sequence() -> u64 {
    RECEIVE_SEQUENCE.fetch_add(1, Ordering::Relaxed)
}

/// Parse one pipe message: a `nebula-hook/1 source=<s> pane=<n>` header line
/// (`pebrel-hook/1` is accepted too; emitters keep the original name so hook
/// helpers from another installed version still reach this one),
/// then the hook's raw JSON payload verbatim (the helper never re-encodes;
/// all JSON work happens here, off the turn's hot path).
pub(super) fn parse_envelope(bytes: &[u8]) -> Option<AiHookEvent> {
    parse_envelope_with_transport(bytes, true)
}

fn parse_envelope_with_transport(bytes: &[u8], local_transport: bool) -> Option<AiHookEvent> {
    let received_at_ms = unix_time_ms();
    let received_sequence = allocate_receive_sequence();
    let nl = bytes.iter().position(|&b| b == b'\n')?;
    let header = std::str::from_utf8(&bytes[..nl]).ok()?.trim();
    let raw = &bytes[nl + 1..];

    let mut fields = header.split_whitespace();
    if !matches!(fields.next(), Some("nebula-hook/1" | "pebrel-hook/1")) {
        return None;
    }
    let (mut source, mut pane, mut codex_mode, mut native_event) = (None, None, None, None);
    for field in fields {
        match field.split_once('=') {
            Some(("source", v)) => source = Some(v.to_owned()),
            Some(("pane", v)) => pane = v.parse().ok(),
            Some(("codex_hooks", "full")) => codex_mode = Some(CodexHookMode::Full),
            Some(("codex_hooks", "turns")) => codex_mode = Some(CodexHookMode::Turns),
            Some(("event", event)) => native_event = Some(event),
            _ => (),
        }
    }
    let source = source?;
    if local_transport
        && source == "dsh"
        && !pebrel_settings::AgentHook::Dsh.enabled(&pebrel_settings::RawSettings::load())
    {
        return None;
    }

    let payload: Value = serde_json::from_slice(raw).unwrap_or(Value::Null);
    let native_codex = source == "codex" && payload.get("hook_event_name").is_some();
    // An event name alone cannot prove that a native lifecycle set is installed.
    let codex_hooks = if native_codex { Some(codex_mode?) } else { None };
    if let Some(mode) = codex_hooks
        && !mode.events().contains(&payload.get("hook_event_name")?.as_str()?)
    {
        return None;
    }
    if native_codex
        && payload.get("agent_id").and_then(Value::as_str).is_some_and(|id| !id.is_empty())
    {
        // Regular tool hooks can also run inside a thread-spawned subagent.
        // Codex labels that context explicitly, even in the same OS process.
        return None;
    }
    // 会话身份的候选字段名按 source 收紧。claude 每个 hook 载荷都带
    // `session_id`（snake_case）；codex notify 带 `thread-id`（kebab-case，即
    // rollout uuid）。**claude 分支绝不读 camelCase**：那是别家 hook runner 的
    // 写法，把它的 session id 当成 claude 的，就会把一个不存在的会话交给
    // `claude --resume`（见 pebrel_hook 的 FOREIGN_HOOK_RUNNERS 注释）。
    let session_id_keys: &[&str] = match source.as_str() {
        s if claude_style(s) || s == "kimi" => &["session_id"],
        "codex" if native_codex => &["session_id"],
        "codex" => &["thread-id"],
        "cursor" => &["conversation_id", "session_id"],
        "antigravity" => &["conversationId"],
        "copilot" | "grok" => &["sessionId"],
        // opencode/pi 由我们自己的 bridge 规范化成 snake_case；camelCase 是
        // provider SDK 原样透传时的兼容路径。
        _ => &["session_id", "sessionID", "sessionId"],
    };
    let reported_session_id = session_id_keys
        .iter()
        .find_map(|key| payload.get(*key))
        .and_then(Value::as_str)
        .filter(|id| !id.trim().is_empty())
        .map(|id| truncate(id, ID_MAX_CHARS));
    let native_transcript = matches!(source.as_str(), "claude" | "codex")
        .then(|| payload.get("transcript_path"))
        .flatten();
    // Resolve the path and the resume ID from the same field. Otherwise a
    // session_file event can publish a lifecycle group to the live pane and
    // index, while a later resume uses the rollout UUID from that very file.
    // An explicit null transcript must not fall through to another field.
    let file_field = native_transcript.or_else(|| payload.get("session_file"));
    let session_file = file_field
        .and_then(Value::as_str)
        .filter(|path| crate::session::valid_native_session_file(path))
        .map(str::to_owned);
    // Native hooks can name the running session/group rather than the thread
    // accepted by `codex resume`. The transcript belongs to the actual thread,
    // including when a conversation was forked or loaded into another session.
    // Only transcript_path promises a rollout filename. Older bridges also
    // send absolute session_file paths like /sessions/conversation.jsonl
    // with a separately supplied thread ID. Preserve that legacy pairing.
    let session_id = if native_codex && file_field.is_some() {
        match session_file.as_deref().and_then(crate::session::codex_rollout_id) {
            Some(id) => Some(id.to_owned()),
            None if native_transcript.is_none() && session_file.is_some() => reported_session_id,
            None => None,
        }
    } else {
        reported_session_id
    };
    if source == "antigravity"
        && super::native_events::classify_antigravity_envelope(
            &payload,
            session_id.as_deref(),
            local_transport,
        ) != super::native_events::AntigravityVerdict::Primary
    {
        return None;
    }
    let mut event_id =
        context_string(&payload, &["event_id", "eventId"]).map(|id| truncate(&id, ID_MAX_CHARS));
    let turn_id =
        context_string(&payload, &["turn_id", "turn-id"]).map(|id| truncate(&id, ID_MAX_CHARS));
    let prompt_id = payload
        .get("prompt_id")
        .and_then(Value::as_str)
        .filter(|id| {
            source == "claude"
                && (1..=128).contains(&id.len())
                && id.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_'))
        })
        .map(str::to_owned);
    // 旧字段名保留：用户机器上可能还装着上一版 bridge，它写的是
    // `provider_sequence`。字段来源始终是 bridge，不是 provider 原生顺序。
    let bridge_sequence = context_u64(
        &payload,
        &["bridge_sequence", "bridgeSequence", "provider_sequence", "providerSequence"],
    );
    let occurred_at_ms =
        context_u64(&payload, &["occurred_at_ms", "occurredAtMs", "occurred_at", "timestamp"]);
    let background_tasks = if source == "antigravity" {
        // fullyIdle is a presence signal, not an exact background-task count.
        payload.get("fullyIdle").and_then(Value::as_bool).map(|idle| super::AiBackgroundTasks {
            active: u32::from(!idle),
            total: u32::from(!idle),
        })
    } else {
        background_task_summary(&payload)
    };
    let permission_mode = context_string(&payload, &["permission_mode", "permissionMode"])
        .as_deref()
        .and_then(AiPermissionMode::parse);
    let mut native_attention = None;
    let (kind, message) = match source.as_str() {
        // 第二道串台门。第一道在 pebrel_hook 里靠环境变量判断调用方是不是别家
        // 的 hook runner；那种门会被上游改名静默失效，所以这里独立再拦一次：
        // 别家 runner 的载荷用 camelCase 字段名，claude 从不这样发。
        s if claude_style(s) && payload.get("hookEventName").is_some() => return None,
        s if claude_style(s) => match payload.get("hook_event_name").and_then(Value::as_str) {
            Some("SessionStart") => (AiHookKind::SessionStart, None),
            Some("UserPromptSubmit") => (AiHookKind::PromptSubmit, None),
            Some("PreToolUse")
                if payload.get("tool_name").and_then(Value::as_str) == Some("AskUserQuestion") =>
            {
                (AiHookKind::NeedsAttention, attention_message(&payload))
            },
            Some("PreToolUse" | "PostToolUse" | "PostToolUseFailure") => {
                (AiHookKind::ToolComplete, None)
            },
            Some("Stop") => (AiHookKind::TurnDone, None),
            Some("StopFailure") => (AiHookKind::TurnDone, context_string(&payload, &["error"])),
            Some("SessionEnd") => (AiHookKind::SessionEnd, None),
            // `Notification` 覆盖「权限询问」和「idle 提醒」两类，将来也可能
            // 用来传别的东西。缺少明确的可操作类型就不能作为等待信号。
            Some("Notification") if !attention_is_actionable(&payload) => return None,
            Some("Notification") | Some("PermissionRequest") => {
                (AiHookKind::NeedsAttention, attention_message(&payload))
            },
            // SubagentStop and friends would only produce noise.
            _ => return None,
        },
        "codex" if native_codex => match payload.get("hook_event_name").and_then(Value::as_str) {
            Some("SessionStart") => (AiHookKind::SessionStart, None),
            Some("UserPromptSubmit") => (AiHookKind::PromptSubmit, None),
            Some("PermissionRequest") => (AiHookKind::NeedsAttention, attention_message(&payload)),
            Some("PreToolUse")
                if matches!(
                    payload.get("tool_name").and_then(Value::as_str),
                    Some("request_user_input" | "request_user_input_async")
                ) =>
            {
                let field = if payload["tool_name"] == "request_user_input_async" {
                    "title"
                } else {
                    "question"
                };
                let question = payload
                    .get("tool_input")?
                    .get("questions")?
                    .as_array()?
                    .iter()
                    .find_map(|question| {
                        question
                            .get(field)
                            .and_then(Value::as_str)
                            .filter(|text| !text.trim().is_empty())
                    })?
                    .trim();
                if question.is_empty() {
                    return None;
                }
                (AiHookKind::NeedsAttention, Some(truncate(question, MESSAGE_MAX_CHARS)))
            },
            Some("PostToolUse") => (AiHookKind::ToolComplete, None),
            Some("Stop") => {
                (AiHookKind::TurnDone, context_string(&payload, &["last_assistant_message"]))
            },
            Some("Interrupt") => (AiHookKind::TurnDone, None),
            Some("SessionEnd") => (AiHookKind::SessionEnd, None),
            // Subagent events share the parent session_id. They cannot finish
            // or replace the main turn, even when the provider uses one PID.
            _ => return None,
        },
        "codex" => match payload.get("type").and_then(Value::as_str) {
            Some("agent-turn-complete") => (
                AiHookKind::TurnDone,
                payload
                    .get("last-assistant-message")
                    .and_then(Value::as_str)
                    .map(|m| truncate(m, TURN_RESULT_MAX_CHARS)),
            ),
            _ => return None,
        },
        // Kimi's explicit waiting and result events share the pane lifecycle.
        // Heartbeats and background notifications never request user input.
        "kimi" => match payload.get("hook_event_name").and_then(Value::as_str) {
            Some("SessionStart") => (AiHookKind::SessionStart, None),
            Some("UserPromptSubmit") => (AiHookKind::PromptSubmit, None),
            Some("Stop") | Some("Interrupt") => (AiHookKind::TurnDone, None),
            Some("StopFailure") => (AiHookKind::TurnDone, context_string(&payload, &["error"])),
            Some("PermissionRequest") => (AiHookKind::NeedsAttention, attention_message(&payload)),
            Some("PermissionResult") => (AiHookKind::ToolComplete, None),
            Some("SessionEnd") => (AiHookKind::SessionEnd, None),
            _ => return None,
        },
        // opencode's Bun plugin normalizes its event bus into a tiny
        // `{"kind":"prompt|done|attention","message":?}` payload (see the
        // embedded plugin in `ensure_opencode_plugin`), so this side stays
        // decoupled from opencode's evolving SDK event schema.
        "opencode" | "pi" | "omp" => match payload.get("kind").and_then(Value::as_str) {
            Some("session-start") => (AiHookKind::SessionStart, None),
            Some("prompt") => (AiHookKind::PromptSubmit, None),
            Some("tool-complete") => (AiHookKind::ToolComplete, None),
            Some("done") => (AiHookKind::TurnDone, context_string(&payload, &["message"])),
            Some("session-end") => (AiHookKind::SessionEnd, None),
            Some("attention") => (AiHookKind::NeedsAttention, attention_message(&payload)),
            _ => return None,
        },
        "cursor" if payload.get("hookEventName").is_some() => return None,
        "cursor" | "copilot" | "grok" | "antigravity" => {
            let event = super::native_events::parse(&source, native_event?, &payload)?;
            native_attention = event.attention_kind;
            (event.kind, event.message)
        },
        _ => return None,
    };
    if source == "codex" && kind == AiHookKind::TurnDone && event_id.is_none() {
        event_id = turn_id.as_ref().map(|id| format!("codex:turn:{id}:done"));
    }
    let turn_outcome = if (claude_style(&source) || source == "kimi")
        && kind == AiHookKind::TurnDone
    {
        match payload.get("hook_event_name").and_then(Value::as_str) {
            Some("Stop") => AiTurnOutcome::Succeeded,
            Some("Interrupt") => AiTurnOutcome::Cancelled,
            Some("StopFailure") => AiTurnOutcome::Failed,
            _ => AiTurnOutcome::Unknown,
        }
    } else if native_codex
        && payload.get("hook_event_name").and_then(Value::as_str) == Some("Interrupt")
    {
        AiTurnOutcome::Cancelled
    } else if matches!(source.as_str(), "cursor" | "copilot" | "grok" | "antigravity")
        && kind == AiHookKind::TurnDone
    {
        super::native_events::outcome(&source, native_event?, &payload)
    } else if source == "opencode" && kind == AiHookKind::TurnDone {
        match payload.get("outcome").and_then(Value::as_str) {
            Some("succeeded") => AiTurnOutcome::Succeeded,
            Some("failed") => AiTurnOutcome::Failed,
            Some("cancelled") => AiTurnOutcome::Cancelled,
            _ => AiTurnOutcome::Unknown,
        }
    } else if matches!(source.as_str(), "pi" | "omp") && kind == AiHookKind::TurnDone {
        match payload.get("stop_reason").and_then(Value::as_str) {
            Some("stop") => AiTurnOutcome::Succeeded,
            Some("error") => AiTurnOutcome::Failed,
            Some("aborted") => AiTurnOutcome::Cancelled,
            Some("length") => AiTurnOutcome::Incomplete,
            // pi ends a turn with `toolUse` when the host or an extension closes it
            // right after a tool result (the plan menu, a completed goal). That is a
            // finished turn, not a truncated one, so it must not raise a failure.
            Some("toolUse") => AiTurnOutcome::Succeeded,
            None if !payload.as_object()?.contains_key("stop_reason") => AiTurnOutcome::Unspecified,
            _ => AiTurnOutcome::Unknown,
        }
    } else {
        AiTurnOutcome::Unknown
    };
    let attention = (kind == AiHookKind::NeedsAttention).then(|| AttentionContext {
        kind: super::attention::from_payload(&source, &payload, permission_mode, native_attention),
        source: source.clone(),
        pane_id: pane,
        session_id: session_id.clone(),
        event_kind: kind,
        event_id: event_id.clone(),
        bridge_sequence,
        occurred_at_ms,
        received_at_ms,
        cwd: context_string(&payload, &["cwd", "directory"]),
        project: context_string(
            &payload,
            &["project", "project_path", "projectPath", "workspace_root", "workspaceRoot"],
        )
        .or_else(|| first_string_in_array(&payload, "workspace_roots")),
        git_branch: context_string(&payload, &["git_branch", "gitBranch", "branch"]),
        permission_or_tool: context_string(
            &payload,
            &[
                "permission_or_tool",
                "permissionOrTool",
                "permission_type",
                "permissionType",
                "tool_name",
                "toolName",
                "tool",
            ],
        )
        .or_else(|| {
            payload
                .get("hook_event_name")
                .and_then(Value::as_str)
                .filter(|name| *name == "PermissionRequest")
                .map(str::to_owned)
        }),
        permission_mode,
        message: message.clone(),
        selection: context_string(&payload, &["selection", "selected_text", "selectedText"]),
        raw_context: sanitized_raw_context(&payload),
    });
    let answer = crate::assistant_answer::AssistantAnswer::from_hook(&source, &payload);
    let truncated_output = if !local_transport
        && kind == AiHookKind::TurnDone
        && message.is_none()
        && match source.as_str() {
            "claude" | "codex" => {
                matches!(answer, Some(crate::assistant_answer::AssistantAnswer::Missing))
            },
            "opencode" | "pi" => payload.get("message").is_none(),
            _ => false,
        } {
        payload
            .get("pebrel_truncated_output")
            .and_then(Value::as_str)
            .filter(|text| !text.trim().is_empty() && text.chars().count() <= TURN_RESULT_MAX_CHARS)
            .map(str::to_owned)
    } else {
        None
    };
    let answer_cwd = payload
        .get("cwd")
        .and_then(Value::as_str)
        .filter(|path| path.len() <= 4096 && !path.chars().any(char::is_control))
        .map(std::path::PathBuf::from)
        .filter(|path| path.is_absolute());
    let task_title = (source == "antigravity")
        .then(|| {
            let annotation = if local_transport {
                session_id.as_deref().and_then(super::native_events::local_antigravity_title)
            } else {
                None
            };
            annotation.as_deref().and_then(super::payload::task_title).or_else(|| {
                payload
                    .get("lastUserInput")
                    .and_then(Value::as_str)
                    .and_then(super::payload::task_title)
            })
        })
        .flatten();
    Some(AiHookEvent {
        codex_hooks,
        remote_process: None,
        remote_context: None,
        turn_id,
        prompt_id,
        session_compacted: kind == AiHookKind::SessionStart
            && payload.get("source").and_then(Value::as_str) == Some("compact"),
        legacy_attention: claude_style(&source)
            && payload.get("hook_event_name").and_then(Value::as_str) == Some("Notification")
            && context_string(&payload, &["notificationType", "notification_type"]).is_none(),
        answer,
        truncated_output,
        answer_cwd,
        pane,
        source,
        kind,
        turn_outcome,
        message,
        task_title,
        session_id,
        session_file,
        bridge_instance: payload
            .get("bridge_instance")
            .and_then(Value::as_str)
            .filter(|id| {
                id.len() <= 128 && id.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
            })
            .map(str::to_owned),
        event_id,
        bridge_sequence,
        occurred_at_ms,
        received_at_ms,
        received_sequence,
        // 只有命名管道的服务端能从内核问出来；解析阶段一律留空。
        client_pid: None,
        agent_pid: None,
        permission_mode,
        background_tasks,
        attention,
    })
}

fn unix_time_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |duration| duration.as_millis().min(u128::from(u64::MAX)) as u64)
}

/// 远端会话只能提交事件语义，Pane 身份始终由本地 PTY 通道覆盖，
/// 防止远端载荷把通知路由到同一窗口中的其他标签页。
pub(crate) fn parse_remote_envelope(bytes: &[u8], pane: Option<u64>) -> Option<AiHookEvent> {
    let mut event = parse_envelope_with_transport(bytes, false)?;
    // Only this entrypoint is reached after SSH/WSL token verification. Ignore
    // claimed process metadata on the local named-pipe path.
    let header = std::str::from_utf8(bytes.split(|byte| *byte == b'\n').next()?).ok()?;
    event.remote_process = header.split_whitespace().find_map(|field| {
        let key = field.strip_prefix("process=")?;
        (key.len() <= 128
            && !key.is_empty()
            && key.bytes().all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b':')))
        .then(|| key.to_owned())
    });
    event.remote_context = header.split_whitespace().find_map(|field| {
        let context = field.strip_prefix("tmux=")?;
        (context.len() == 64 && context.bytes().all(|byte| byte.is_ascii_hexdigit()))
            .then(|| context.to_owned())
    });
    event.pane = pane;
    if let Some(attention) = event.attention.as_mut() {
        attention.pane_id = pane;
    }
    Some(event)
}
