//! pebrel-hook — the bridge between AI-CLI lifecycle hooks and Pebrel.
//!
//! Claude Code (`Stop` / `Notification` / `UserPromptSubmit` hooks), Kimi Code
//! (`[[hooks]]` commands in `config.toml`, event JSON streamed on stdin like
//! claude), Codex (`notify` program), Pi and opencode (bundled extensions/
//! plugins, shelling out on `session.idle` / `permission.updated` / user-prompt)
//! invoke this for every turn event. It forwards the raw payload to the hosting
//! Nebula instance over a named pipe and exits.
//! Design constraints, in order:
//!
//! 1. INVISIBLE: a Stop hook's exit code is meaningful to claude (non-zero
//!    surfaces an error banner, 2 even blocks the turn), and kimi's `Stop` is
//!    likewise a blockable event. Every path — including panic — must exit 0,
//!    fast. Claude and kimi also write the payload to our stdin, so those modes
//!    drain stdin within a bounded invocation even when the message goes nowhere.
//!    A caller retaining stdin or a stalled receiver must not leave this helper
//!    running indefinitely and holding the installed executable open.
//! 2. SCOPED: the hook config is global (settings.json / kimi's config.toml),
//!    but the effect must be Nebula-only. The scope guard is the environment:
//!    NEBULA_NOTIFY_PIPE only exists for processes spawned inside Nebula.
//!    Anywhere else it forwards nothing and exits without affecting the caller.
//! 3. BOUNDED: pure std, no JSON handling (Pebrel parses), one pipe write.
//!    Forwarding has a deadline; startup and notification latency depend on the host.
//!
//! Usage (installed by `nebula setup-ai` / Nebula's boot self-heal):
//! ```text
//! nebula-hook claude                              # payload on stdin
//! nebula-hook kimi                                # payload on stdin
//! nebula-hook qoder|codebuddy|qwen|droid          # payload on stdin, claude-style
//! nebula-hook antigravity --event <event>         # payload on stdin, event in argv
//! nebula-hook codex <json>                        # payload as last arg
//! nebula-hook codex --hooks=full                  # native hooks, stdin
//! nebula-hook codex --chain <exe> <fixed…> <json> # + exec previous notifier
//! nebula-hook opencode <json>                     # payload as last arg
//! nebula-hook pi <json>                           # payload as last arg
//! ```
//! `--chain` exists because codex has a single `notify` slot which may
//! already be taken (e.g. OpenAI's own computer-use notifier): we forward to
//! Nebula and then invoke the original program with the same payload.
//!
//! `opencode` is fed by a Nebula-authored plugin (dropped into the user's
//! opencode plugin dir) that subscribes to opencode's event bus and shells out
//! here with a normalized `{"kind":...}` payload — same wire shape as codex.

use std::io::{Read, Write};

const MAX_PAYLOAD_BYTES: usize = 1 << 20;
const FORWARD_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(2);
const LOCAL_UNAVAILABLE_RETRY_BUDGET: std::time::Duration = std::time::Duration::from_millis(100);
const LOCAL_BUSY_RETRY_BUDGET: std::time::Duration = std::time::Duration::from_millis(1000);
const LOCAL_RETRY_INITIAL_DELAY: std::time::Duration = std::time::Duration::from_millis(5);
const LOCAL_RETRY_MAX_DELAY: std::time::Duration = std::time::Duration::from_millis(20);
#[cfg(windows)]
const ERROR_PIPE_BUSY: i32 = 231;

/// 其他 agent 的 hook runner 独有的环境变量。
///
/// 这些 CLI 会主动读取并信任 `~/.claude/settings.json`，于是我们装在那里的
/// claude hook 也会在**它们的**事件上被触发。把那些事件当 claude 上报有两个
/// 后果：pane 贴错 provider 身份，以及把别家的 session id 交给
/// `claude --resume` —— 一个根本不存在的会话。每个 runner 都会向 hook 进程
/// 导出自己独有的变量，这是唯一可靠的判据。
///
/// 这道门是承重的，不是保险。它也是会**静默失效**的那一类：变量一旦被上游
/// 改名或停止导出，门就永远不再命中，而且没有任何报错。Nebula 因此不把它当
/// 唯一防线——载荷形状校验在 `ai_hook::parse_envelope` 里独立拦一次，
/// `foreign_runner_payload_is_rejected_even_if_the_env_gate_fails` 就是钉住这
/// 个前提的测试。新增 provider 时在这里加一行。
const FOREIGN_HOOK_RUNNERS: &[&str] = &[
    // Grok Build 的 hook runner 注入（形如 "user:stop[0].hooks[0]"）。它替代
    // 了早期的 GROK_SESSION_ID：后者已不再导出，只在被插值进 hook 命令时才
    // 解析得到——如果当初的门写在那个变量上，今天就是一扇不会响的门。
    "GROK_HOOK_NAME",
    "GROK_HOOK_EVENT",
];

/// 当前进程是否由别家 agent 的 hook runner 启动。
fn foreign_hook_runner() -> Option<&'static str> {
    FOREIGN_HOOK_RUNNERS
        .iter()
        .copied()
        .find(|name| std::env::var_os(name).is_some_and(|value| !value.is_empty()))
}

fn hook_env(name: &str) -> Option<std::ffi::OsString> {
    aliased_env(name, |name| std::env::var_os(name))
}

fn aliased_env(
    suffix: &str,
    mut read: impl FnMut(&str) -> Option<std::ffi::OsString>,
) -> Option<std::ffi::OsString> {
    read(&format!("PEBREL_{suffix}")).or_else(|| read(&format!("NEBULA_{suffix}")))
}

/// 一次调用的去向。写进侧信道日志，用来回答「通知为什么没出现」。
enum Outcome {
    PayloadTooLarge,
    /// 写进了本地命名管道。
    Sent,
    /// 写进了远端 OSC 通道（SSH pane）。
    RemoteOsc,
    /// 不在 Nebula 里运行：既没有管道也没有远端令牌。这是最常见的一种，
    /// 也是设计如此（约束 2）。
    NotHosted,
    /// 管道存在但连不上（服务端正在换实例，或宿主已退出）。
    PipeUnavailable,
    /// 调用方是别家 agent 的 hook runner，串台门闭合。
    ForeignRunner,
}

impl Outcome {
    fn as_str(&self) -> &'static str {
        match self {
            Self::PayloadTooLarge => "payload-too-large",
            Self::Sent => "sent",
            Self::RemoteOsc => "remote-osc",
            Self::NotHosted => "not-hosted",
            Self::PipeUnavailable => "pipe-unavailable",
            Self::ForeignRunner => "foreign-runner",
        }
    }
}

/// JSON 字符串转义。`pane` 来自环境变量，任何进程都能把它设成带引号或控制字符
/// 的内容；不转义就会写出一行坏掉的 NDJSON。
fn escape_json(raw: &str, out: &mut String) {
    for ch in raw.chars() {
        match ch {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 => out.push_str(&format!("\\u{:04x}", c as u32)),
            c => out.push(c),
        }
    }
}

fn outcome_line(source: &str, pane: &str, bytes: usize, outcome: &Outcome, at_ms: u128) -> String {
    let mut line = String::with_capacity(160);
    line.push_str("{\"at_ms\":");
    line.push_str(&at_ms.to_string());
    line.push_str(",\"source\":\"");
    escape_json(source, &mut line);
    line.push_str("\",\"pane\":\"");
    escape_json(pane, &mut line);
    line.push_str("\",\"payload_bytes\":");
    line.push_str(&bytes.to_string());
    line.push_str(",\"outcome\":\"");
    line.push_str(outcome.as_str());
    line.push_str("\"}\n");
    line
}

/// 结构化侧信道。默认完全关闭：只有 `NEBULA_HOOK_LOG` 指向一个可追加的文件时
/// 才写，每次一行 NDJSON。
///
/// 为什么需要它：这个进程的所有失败都被有意吞掉（约束 1——退出码对调用方的
/// CLI 有意义），于是「完成通知没出现」这类问题事后完全无从取证。只记路由事实
/// 和去向，**绝不记载荷内容**：payload 里有 cwd、工具参数，甚至选区正文。
fn log_outcome(source: &str, pane: &str, bytes: usize, outcome: &Outcome) {
    let Some(path) = hook_env("HOOK_LOG").filter(|value| !value.is_empty()) else {
        return;
    };
    let at_ms = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_millis());
    let line = outcome_line(source, pane, bytes, outcome, at_ms);
    // 追加打开 + 一次写入。失败一律忽略：日志绝不能影响 agent。
    if let Ok(mut file) = std::fs::OpenOptions::new().create(true).append(true).open(&path) {
        let _ = file.write_all(line.as_bytes());
    }
}

fn main() {
    // Constraint 1: never leak a failure to the calling CLI.
    let args: Vec<String> = std::env::args().skip(1).collect();
    let forwarding_args = args.clone();
    let (done, finished) = std::sync::mpsc::sync_channel(1);
    // Bound the entire forwarding operation, including stdin drain and pipe
    // writes. A read-only timeout would still leave a blocked writer alive.
    // This one-shot process never joins a stuck worker: returning from main
    // retires all of its threads and handles. The provider sees exit code 0.
    if std::thread::Builder::new()
        .name("hook-forward".into())
        .spawn(move || {
            let _ = std::panic::catch_unwind(|| run(&forwarding_args));
            let _ = done.send(());
        })
        .is_ok()
    {
        let _ = finished.recv_timeout(FORWARD_TIMEOUT);
    }
    // A user-owned notifier is independent of our best-effort transport. Never
    // wait for it and do not suppress it when the Pebrel pipe is unavailable.
    chain_notifier(&args);
    // Cursor 的提交前 Hook 有响应合同；传输失败也不能阻止用户提交。
    if args.first().is_some_and(|source| source == "cursor")
        && native_event(&args) == Some("prompt")
    {
        let _ = std::io::stdout().lock().write_all(b"{\"continue\":true}\n");
    }
    // Stop requires a decision; observing completion must never restart the agent.
    if args.first().is_some_and(|source| source == "antigravity") {
        let response: &[u8] = if native_event(&args) == Some("done") {
            b"{\"decision\":\"stop\"}\n"
        } else {
            b"{}\n"
        };
        let _ = std::io::stdout().lock().write_all(response);
    }
}

fn read_payload(mut reader: impl Read) -> std::io::Result<Option<Vec<u8>>> {
    let mut bytes = Vec::with_capacity(4096);
    reader.by_ref().take((MAX_PAYLOAD_BYTES + 1) as u64).read_to_end(&mut bytes)?;
    if bytes.len() > MAX_PAYLOAD_BYTES {
        std::io::copy(&mut reader, &mut std::io::sink())?;
        Ok(None)
    } else {
        Ok(Some(bytes))
    }
}

/// 已知调用方白名单。不在名单里的第一参数视为误调用：约束 2 要求在 Nebula 之外
/// 也必须是无声 no-op。新增 provider 时同步在 `payload_on_stdin` 声明载荷通道。
fn known_source(source: &str) -> bool {
    matches!(
        source,
        "claude"
            | "codex"
            | "opencode"
            | "pi"
            | "kimi"
            | "omp"
            | "copilot"
            | "grok"
            | "cursor"
            | "qoder"
            | "codebuddy"
            | "qwen"
            | "droid"
            | "antigravity"
            | "dsh"
    )
}

/// 载荷通道。claude 与 kimi 都把事件 JSON 写到我们的 stdin（kimi 的 `[[hooks]]`
/// command 与 claude 的 hook 同形态，事件经 stdin 传入）；走 stdin 的 source 必须
/// 无论如何都抽干管道（约束 1：未读的管道会在 CLI 侧变成 hook write error）。
/// 其余 CLI 把载荷追加为末位参数。
fn payload_on_stdin(source: &str) -> bool {
    matches!(
        source,
        "claude"
            | "kimi"
            | "copilot"
            | "grok"
            | "cursor"
            | "qoder"
            | "codebuddy"
            | "qwen"
            | "droid"
            | "antigravity"
            | "dsh"
    )
}

fn native_event(args: &[String]) -> Option<&str> {
    if args.len() != 3
        || !matches!(args[0].as_str(), "copilot" | "grok" | "cursor" | "antigravity")
        || args[1] != "--event"
    {
        return None;
    }
    let event = args[2].as_str();
    matches!(
        event,
        "session-start"
            | "session-end"
            | "prompt"
            | "tool-complete"
            | "done"
            | "failed"
            | "error"
            | "notification"
    )
    .then_some(event)
}

/// 侧信道信封：一行 `nebula-hook/1 source=<s> pane=<p>` 头加原始载荷。helper 不重
/// 编码，Nebula 侧按 source 路由到对应 provider 的解析分支。
fn envelope(source: &str, pane: &str, contract: &str, payload: &[u8]) -> Vec<u8> {
    let mut message = format!("nebula-hook/1 source={source} pane={pane}{contract}\n").into_bytes();
    message.extend_from_slice(payload);
    message
}

fn run(args: &[String]) {
    let Some(source) = args.first().filter(|s| known_source(s)) else {
        return;
    };

    // Native hooks stream stdin; legacy notify bridges append JSON as argv.
    let native_codex = source == "codex"
        && args.get(1).is_some_and(|arg| matches!(arg.as_str(), "--hooks=turns" | "--hooks=full"));
    let payload = if payload_on_stdin(source) || native_codex {
        match read_payload(std::io::stdin().lock()) {
            Ok(Some(bytes)) => bytes,
            Ok(None) => {
                log_outcome(source, "", MAX_PAYLOAD_BYTES + 1, &Outcome::PayloadTooLarge);
                return;
            },
            Err(_) => return,
        }
    } else {
        args.last().cloned().unwrap_or_default().into_bytes()
    };

    // 串台门。放在读完 stdin 之后：约束 1 要求 stdin 模式的 source 无论如何都把
    // stdin 抽干（未读的管道会在 CLI 侧变成 hook write error），所以先读再退。
    // Grok 同时读取 Claude 与 Cursor 配置；这些借用的入口不能认领 Grok 会话。
    if matches!(source.as_str(), "claude" | "cursor") && foreign_hook_runner().is_some() {
        log_outcome(source, "", payload.len(), &Outcome::ForeignRunner);
        return;
    }

    let pane = hook_env("PANE_ID").and_then(|value| value.into_string().ok()).unwrap_or_default();
    let contract = if native_codex {
        format!(" codex_hooks={}", args[1].strip_prefix("--hooks=").unwrap())
    } else if matches!(source.as_str(), "copilot" | "grok" | "cursor" | "antigravity") {
        let Some(event) = native_event(args) else { return };
        format!(" event={event}")
    } else {
        String::new()
    };
    let message = envelope(source, &pane, &contract, &payload);

    // 本地 Pane 使用命名管道；远端 Pane 没有本地管道时，把同一信封写入控制终端的私有 OSC。
    let mut outcome = Outcome::NotHosted;
    if let Some(pipe) = hook_env("NOTIFY_PIPE") {
        // Under multi-session startup bursts, a busy pipe (`ERROR_PIPE_BUSY` /
        // `WouldBlock`) is transient and gets a longer bounded budget than a
        // missing endpoint from an already-exited host.
        outcome = forward_local_with_retry(
            || send_local(&pipe, &message),
            std::thread::sleep,
            LOCAL_UNAVAILABLE_RETRY_BUDGET,
            LOCAL_BUSY_RETRY_BUDGET,
        );
    } else if let Some(token) =
        hook_env("REMOTE_HOOK_TOKEN").and_then(|value| value.into_string().ok())
    {
        if token.len() == 32
            && token.bytes().all(|byte| byte.is_ascii_hexdigit())
            && message.len() <= 64 * 1024
        {
            let osc = format!("\x1b]777;nebula-hook;{};{}\x07", token, base64_encode(&message));
            if let Ok(mut tty) = std::fs::OpenOptions::new().write(true).open("/dev/tty") {
                let _ = tty.write_all(osc.as_bytes());
                let _ = tty.flush();
                outcome = Outcome::RemoteOsc;
            }
        }
    }
    log_outcome(source, &pane, payload.len(), &outcome);
}

fn is_transient_pipe_busy(err: &std::io::Error) -> bool {
    if matches!(err.kind(), std::io::ErrorKind::WouldBlock | std::io::ErrorKind::Interrupted) {
        return true;
    }
    #[cfg(windows)]
    if err.raw_os_error() == Some(ERROR_PIPE_BUSY) {
        return true;
    }
    false
}

fn forward_local_with_retry(
    mut send: impl FnMut() -> std::io::Result<()>,
    mut sleep: impl FnMut(std::time::Duration),
    unavailable_budget: std::time::Duration,
    busy_budget: std::time::Duration,
) -> Outcome {
    let mut waited = std::time::Duration::ZERO;
    let mut delay = LOCAL_RETRY_INITIAL_DELAY;
    loop {
        match send() {
            Ok(()) => return Outcome::Sent,
            Err(err) => {
                let budget =
                    if is_transient_pipe_busy(&err) { busy_budget } else { unavailable_budget };
                let remaining = budget.saturating_sub(waited);
                if remaining.is_zero() {
                    return Outcome::PipeUnavailable;
                }
                let step = delay.min(remaining);
                sleep(step);
                waited += step;
                delay = (delay * 2).min(LOCAL_RETRY_MAX_DELAY);
            },
        }
    }
}

fn send_local(endpoint: &std::ffi::OsStr, message: &[u8]) -> std::io::Result<()> {
    #[cfg(unix)]
    {
        use std::os::unix::net::UnixStream;
        let mut stream = UnixStream::connect(endpoint)?;
        stream.set_write_timeout(Some(FORWARD_TIMEOUT))?;
        stream.set_read_timeout(Some(FORWARD_TIMEOUT))?;
        stream.write_all(message)?;
        stream.shutdown(std::net::Shutdown::Write)?;
        let mut acknowledgement = [0];
        stream.read_exact(&mut acknowledgement)
    }
    #[cfg(not(unix))]
    {
        std::fs::OpenOptions::new().write(true).open(endpoint)?.write_all(message)
    }
}

fn chain_notifier(args: &[String]) {
    // Chain mode: keep a pre-existing codex notifier working. Runs even
    // outside Nebula — the original program must keep firing everywhere.
    let strs: Vec<&str> = args.iter().map(String::as_str).collect();
    if let ["codex", "--chain", prog, rest @ ..] = &strs[..] {
        if !rest.is_empty() {
            let (fixed, json) = rest.split_at(rest.len() - 1);
            let _ = std::process::Command::new(prog).args(fixed).args(json).spawn();
        }
    }
}

fn base64_encode(input: &[u8]) -> String {
    const TABLE: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut output = String::with_capacity(input.len().div_ceil(3) * 4);
    for chunk in input.chunks(3) {
        let a = chunk[0];
        let b = chunk.get(1).copied().unwrap_or(0);
        let c = chunk.get(2).copied().unwrap_or(0);
        output.push(TABLE[(a >> 2) as usize] as char);
        output.push(TABLE[(((a & 0x03) << 4) | (b >> 4)) as usize] as char);
        output.push(if chunk.len() > 1 {
            TABLE[(((b & 0x0f) << 2) | (c >> 6)) as usize] as char
        } else {
            '='
        });
        output.push(if chunk.len() > 2 { TABLE[(c & 0x3f) as usize] as char } else { '=' });
    }
    output
}

#[cfg(test)]
mod tests {
    use super::{FOREIGN_HOOK_RUNNERS, Outcome, base64_encode, foreign_hook_runner, outcome_line};

    #[test]
    fn environment_migration_retains_scope_and_prefers_current_names() {
        use std::collections::HashMap;
        use std::ffi::OsString;

        let mut values = HashMap::<&str, OsString>::from([
            ("NEBULA_NOTIFY_PIPE", "legacy-pipe".into()),
            ("NEBULA_PANE_ID", "7".into()),
        ]);
        let read = |name: &str| values.get(name).cloned();
        assert_eq!(super::aliased_env("NOTIFY_PIPE", read), Some("legacy-pipe".into()));
        assert_eq!(super::aliased_env("PANE_ID", read), Some("7".into()));
        assert_eq!(super::aliased_env("REMOTE_HOOK_TOKEN", read), None);
        values.insert("PEBREL_NOTIFY_PIPE", "new-pipe".into());
        assert_eq!(
            super::aliased_env("NOTIFY_PIPE", |name| values.get(name).cloned()),
            Some("new-pipe".into())
        );
        values.insert("PEBREL_NOTIFY_PIPE", "".into());
        assert_eq!(
            super::aliased_env("NOTIFY_PIPE", |name| values.get(name).cloned()),
            Some("".into()),
            "an explicit empty scope must not fall through to a legacy host"
        );
    }

    #[test]
    fn oversized_stdin_is_drained_but_never_forwarded_as_truncated_json() {
        let bytes = vec![b'x'; super::MAX_PAYLOAD_BYTES * 2];
        let mut input = std::io::Cursor::new(&bytes);
        assert!(super::read_payload(&mut input).unwrap().is_none());
        assert_eq!(input.position(), bytes.len() as u64);
        assert_eq!(
            super::read_payload(&b"{\"answer\":\"ok\"}"[..]).unwrap().unwrap(),
            b"{\"answer\":\"ok\"}"
        );
    }

    /// kimi 与 claude 共用 stdin 载荷通道，但信封头签自己的 source——Nebula 侧
    /// 靠这个字段把载荷路由给 kimi 的解析分支，签错名字会被静默丢弃。
    #[test]
    fn kimi_reads_stdin_and_signs_its_own_envelope() {
        for source in ["claude", "codex", "opencode", "pi", "kimi"] {
            assert!(super::known_source(source), "{source} 必须仍在白名单里");
        }
        assert!(!super::known_source("kimi-code"), "白名单只认精确的 source 名");
        assert!(super::payload_on_stdin("claude"));
        assert!(super::payload_on_stdin("kimi"));
        for source in ["codex", "opencode", "pi"] {
            assert!(!super::payload_on_stdin(source), "{source} 的载荷在末位参数");
        }

        let stdin_json: &[u8] =
            br#"{"hook_event_name":"Stop","session_id":"s1","client_type":"kimi_code_cli"}"#;
        let payload = super::read_payload(stdin_json).unwrap().unwrap();
        assert_eq!(payload, stdin_json);

        let message = super::envelope("kimi", "11", "", &payload);
        let header: &[u8] = b"nebula-hook/1 source=kimi pane=11\n";
        assert!(message.starts_with(header));
        assert_eq!(&message[header.len()..], stdin_json);
    }

    #[test]
    fn claude_style_sources_are_known_and_drain_stdin_without_an_event_contract() {
        for source in ["qoder", "codebuddy", "qwen", "droid", "dsh"] {
            assert!(super::known_source(source) && super::payload_on_stdin(source), "{source}");
            let args = [source.to_owned(), "--event".to_owned(), "done".to_owned()];
            assert_eq!(super::native_event(&args), None);
        }
    }

    #[test]
    fn encodes_remote_hook_payload() {
        assert_eq!(base64_encode(b"abc"), "YWJj");
        assert_eq!(base64_encode(b"ab"), "YWI=");
        assert_eq!(base64_encode(b"a"), "YQ==");
    }

    #[test]
    fn native_event_contract_accepts_only_known_sources_and_single_header_fields() {
        let args = |source: &str, event: &str| vec![source.into(), "--event".into(), event.into()];
        for source in ["copilot", "grok", "cursor", "antigravity"] {
            assert!(super::known_source(source) && super::payload_on_stdin(source));
            assert_eq!(super::native_event(&args(source, "prompt")), Some("prompt"));
            assert_eq!(super::native_event(&args(source, "done\npane=9")), None);
            assert_eq!(super::native_event(&args(source, "unknown")), None);
        }
        assert_eq!(super::native_event(&args("kimi", "done")), None);
        assert!(super::known_source("omp") && !super::payload_on_stdin("omp"));
    }

    /// 这道门是承重的：命中任一别家 runner 的变量就必须闭合。空值不算命中——
    /// 有些 runner 会把变量导出成空串。
    ///
    /// 环境变量是进程全局状态，所以这里串行地设置和清理，不与其他测试共用变量。
    #[test]
    fn foreign_runner_gate_closes_on_a_non_empty_marker() {
        let marker = FOREIGN_HOOK_RUNNERS[0];
        assert!(!FOREIGN_HOOK_RUNNERS.is_empty(), "至少要保留一个已知 runner 判据");
        // SAFETY: 单线程测试内自设自清，没有并发读者。
        unsafe {
            std::env::remove_var(marker);
        }
        assert_eq!(foreign_hook_runner(), None);
        unsafe {
            std::env::set_var(marker, "");
        }
        assert_eq!(foreign_hook_runner(), None, "空值不足以证明调用方是别家 runner");
        unsafe {
            std::env::set_var(marker, "user:stop[0].hooks[0]");
        }
        assert_eq!(foreign_hook_runner(), Some(marker));
        unsafe {
            std::env::remove_var(marker);
        }
    }

    /// 侧信道每行必须是合法 NDJSON，而且不能夹带载荷内容。`pane` 来自环境
    /// 变量，是这行里唯一可被外部塞进引号和控制字符的字段。
    #[test]
    fn outcome_line_is_valid_ndjson_and_carries_no_payload() {
        let line = outcome_line("claude", "7", 1234, &Outcome::Sent, 1_700_000_000_123);
        assert_eq!(
            line,
            "{\"at_ms\":1700000000123,\"source\":\"claude\",\"pane\":\"7\",\"payload_bytes\":1234,\"outcome\":\"sent\"}\n"
        );

        let hostile = outcome_line("claude", "7\",\"outcome\":\"sent\n", 0, &Outcome::NotHosted, 1);
        assert!(hostile.ends_with("\"outcome\":\"not-hosted\"}\n"), "结论字段必须是最后一个");
        // 注入的引号和换行都被转义，整行仍然只有一行。
        assert_eq!(hostile.matches('\n').count(), 1);
        assert!(hostile.contains("\\\"") && hostile.contains("\\n"));
    }

    #[test]
    fn busy_pipe_retries_longer_than_missing_endpoint() {
        use std::io::{Error, ErrorKind};
        use std::time::Duration;

        let mut missing_waited = Duration::ZERO;
        let missing = super::forward_local_with_retry(
            || Err(Error::from(ErrorKind::NotFound)),
            |step| missing_waited += step,
            super::LOCAL_UNAVAILABLE_RETRY_BUDGET,
            super::LOCAL_BUSY_RETRY_BUDGET,
        );
        assert_eq!(missing.as_str(), Outcome::PipeUnavailable.as_str());
        assert_eq!(missing_waited, super::LOCAL_UNAVAILABLE_RETRY_BUDGET);

        let mut busy_attempts = 0usize;
        let busy_waited = std::cell::Cell::new(Duration::ZERO);
        let busy_recovered = super::forward_local_with_retry(
            || {
                busy_attempts += 1;
                if busy_waited.get() < Duration::from_millis(250) {
                    #[cfg(windows)]
                    return Err(Error::from_raw_os_error(super::ERROR_PIPE_BUSY));
                    #[cfg(not(windows))]
                    return Err(Error::from(ErrorKind::WouldBlock));
                }
                Ok(())
            },
            |step| busy_waited.set(busy_waited.get() + step),
            super::LOCAL_UNAVAILABLE_RETRY_BUDGET,
            super::LOCAL_BUSY_RETRY_BUDGET,
        );
        assert_eq!(busy_recovered.as_str(), Outcome::Sent.as_str());
        assert!(busy_attempts > 10);
        assert!(busy_waited.get() >= Duration::from_millis(250));
        assert!(busy_waited.get() < super::LOCAL_BUSY_RETRY_BUDGET);

        let mut exhausted_waited = Duration::ZERO;
        let busy_exhausted = super::forward_local_with_retry(
            || Err(Error::from(ErrorKind::WouldBlock)),
            |step| exhausted_waited += step,
            super::LOCAL_UNAVAILABLE_RETRY_BUDGET,
            super::LOCAL_BUSY_RETRY_BUDGET,
        );
        assert_eq!(busy_exhausted.as_str(), Outcome::PipeUnavailable.as_str());
        assert_eq!(exhausted_waited, super::LOCAL_BUSY_RETRY_BUDGET);
    }
}
