//! 发现本机的 AI CLI 历史会话（claude / codex），给命令面板的
//! 「恢复 AI 会话」列表供数据。
//!
//! # 为什么只读文件头部
//!
//! 会话 jsonl 动辄几十 MB，整读会把面板打开卡成秒级。而标题几乎总在最前：
//! claude 压缩过的会话第一行就是 `{"type":"summary",...}`，新会话则是首条
//! user 消息；codex 的 rollout 第一行是 session_meta（带 cwd）。所以这里
//! 每个文件最多读 [`HEAD_BYTES`]，而且只为**真正要显示**的前 N 条读。

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};

/// 每个会话文件最多读多少字节找标题。
const HEAD_BYTES: usize = 64 * 1024;
/// 防止 hook registry 被异常长标题撑大；这不是 UI 的视觉截断阈值。
/// Palette 会按标题真实可用宽度做 ellipsis，正常会话名不会在数据层提前丢失。
const TITLE_STORAGE_CHARS: usize = 512;

pub type AiSessionSource = crate::ai_agents::AgentKind;

#[derive(Debug, Clone)]
pub struct AiSession {
    pub source: AiSessionSource,
    /// resume 用的会话 id（claude：jsonl 文件名主干；codex：rollout 文件名
    /// 末尾的 uuid）。
    pub id: String,
    /// 列表主行。扫描阶段为空，[`scan`] 只为最终显示的那批读文件补齐。
    pub title: String,
    /// 副信息：claude 是项目目录，codex 是会话的 cwd。
    pub project: String,
    pub modified: SystemTime,
    path: Option<PathBuf>,
}

impl AiSession {
    #[cfg(test)]
    pub(crate) fn test_session(source: AiSessionSource, id: &str, title: &str) -> Self {
        Self {
            source,
            id: id.to_owned(),
            title: title.to_owned(),
            project: String::new(),
            modified: SystemTime::UNIX_EPOCH,
            path: None,
        }
    }

    /// 在终端里敲下去就能恢复这个会话的命令行。
    pub fn resume_command(&self) -> Option<String> {
        self.source.resume_command(&self.id)
    }

    /// 从这条历史会话创建独立分叉，不改变原会话。
    pub fn fork_command(&self) -> Option<String> {
        self.source.fork_command(&self.id)
    }

    /// hint 里的位置词。codex 有真实 cwd，取末段目录名；claude 只有编码过的
    /// 项目目录名（`D--temp-build-nebula`，分隔符和 `_` 都压成了 `-`，不可逆），
    /// 取最后一个 `-` 后的尾段——不完整但足够认出"是哪个项目"。
    pub fn place_label(&self) -> String {
        match self.source {
            crate::ai_agents::AgentKind::Codex => Path::new(&self.project)
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_default(),
            crate::ai_agents::AgentKind::Claude => {
                self.project.rsplit('-').next().unwrap_or("").to_owned()
            },
            _ => Path::new(&self.project)
                .file_name()
                .map(|name| name.to_string_lossy().into_owned())
                .unwrap_or_else(|| self.project.clone()),
        }
    }

    /// False means the native header explicitly contradicts the resume target.
    fn fill_details(&mut self) -> bool {
        let Some(path) = self.path.as_deref() else {
            self.ensure_title();
            return true;
        };
        let Ok(head) = read_head(path, HEAD_BYTES) else {
            self.ensure_title();
            return true;
        };
        match self.source {
            crate::ai_agents::AgentKind::Claude => {
                if let Some(title) = claude_title(&head) {
                    self.title = title;
                }
            },
            crate::ai_agents::AgentKind::Codex => {
                let Some((title, cwd)) = path.to_str().and_then(|file| codex_details(&head, file))
                else {
                    return false;
                };
                if let Some(title) = title {
                    self.title = title;
                }
                if let Some(cwd) = cwd {
                    self.project = cwd;
                }
            },
            _ => {},
        }
        self.ensure_title();
        true
    }

    fn ensure_title(&mut self) {
        if self.title.is_empty() {
            let short = self.id.chars().take(8).collect::<String>();
            self.title = format!("{} 会话 {short}", self.source.display_name());
        }
    }
}

const REGISTRY_VERSION: u32 = 1;
const REGISTRY_LIMIT: usize = 256;
/// AI clients emit a hook event per tool call, and most only refresh
/// `last_seen`. Rewriting and fsyncing the index is the expensive part, so a
/// row that changed nothing else is rewritten at most this often; the resume
/// list stays minute-accurate.
const REGISTRY_WRITE_INTERVAL_SECS: u64 = 60;

/// Whether updating `session` would change nothing but `last_seen`, and it was
/// persisted less than [`REGISTRY_WRITE_INTERVAL_SECS`] ago. Empty incoming
/// fields keep the stored value, so they never count as a change.
fn unchanged_within_interval(session: &RegistrySession, cwd: &str, title: &str, now: u64) -> bool {
    let cwd_unchanged = cwd.is_empty() || cwd == session.cwd;
    let title_unchanged = title.is_empty() || title == session.title;
    cwd_unchanged
        && title_unchanged
        && now.saturating_sub(session.last_seen) < REGISTRY_WRITE_INTERVAL_SECS
}

#[derive(Debug, Default, Serialize, Deserialize)]
struct SessionRegistry {
    #[serde(default)]
    version: u32,
    #[serde(default)]
    sessions: Vec<RegistrySession>,
}

/// Nebula 只记“如何重新找到会话”，不复制 AI 对话正文。
#[derive(Debug, Clone, Serialize, Deserialize)]
struct RegistrySession {
    source: String,
    id: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    title: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    cwd: String,
    last_seen: u64,
}

#[cfg(test)]
thread_local! {
    static QA_REGISTRY: std::cell::RefCell<Option<PathBuf>> = const {std::cell::RefCell::new(None)};
}

#[cfg(test)]
pub(crate) fn with_qa_registry(path: PathBuf, f: impl FnOnce()) {
    struct Reset;
    impl Drop for Reset {
        fn drop(&mut self) {
            QA_REGISTRY.with(|slot| {
                slot.take();
            });
        }
    }
    QA_REGISTRY.with(|slot| {
        assert!(slot.borrow().is_none());
        slot.replace(Some(path));
    });
    let _reset = Reset;
    f();
}

fn registry_path() -> PathBuf {
    #[cfg(test)]
    if let Some(path) = QA_REGISTRY.with(|slot| slot.borrow().clone()) {
        return path;
    }
    static PATH: std::sync::OnceLock<PathBuf> = std::sync::OnceLock::new();
    PATH.get_or_init(|| crate::platform::dirs::adopted_data_entry("ai_sessions.json")).clone()
}

/// Upsert one hook-reported identity. The registry stores no transcript or
/// prompt content; title is an optional user-facing label supplied by Nebula.
pub fn record_hook_session(
    source: &str,
    id: &str,
    cwd: &str,
    title: Option<&str>,
) -> std::io::Result<()> {
    record_hook_session_at(&registry_path(), source, id, cwd, title)
}

fn record_hook_session_at(
    path: &Path,
    source: &str,
    id: &str,
    cwd: &str,
    title: Option<&str>,
) -> std::io::Result<()> {
    let Some(agent) = crate::ai_agents::AgentKind::parse(source) else {
        return Ok(());
    };
    // Reuse command construction as the untrusted-id validator. Unsupported
    // clients are still worth remembering for future syntax support.
    if agent.resume_command(id).is_none()
        && agent.fork_command(id).is_none()
        && !valid_registry_id(id)
    {
        return Ok(());
    }
    let Some(_lock) = crate::atomic_file::try_lock(path)? else {
        return Ok(());
    };
    let mut registry = load_registry(path);
    let now = SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_secs();
    let cwd = cwd.trim();
    let title = title.map(truncate_title).unwrap_or_default();
    if let Some(existing) = registry
        .sessions
        .iter_mut()
        .find(|session| session.source == agent.slug() && session.id == id)
    {
        if unchanged_within_interval(existing, cwd, &title, now) {
            // Nothing but `last_seen` would move, and the writer would just
            // fsync the same bytes again. Keep the previous timestamp.
            return Ok(());
        }
        existing.last_seen = now;
        if !cwd.is_empty() {
            existing.cwd = cwd.to_owned();
        }
        if !title.is_empty() {
            existing.title = title;
        }
    } else {
        registry.sessions.push(RegistrySession {
            source: agent.slug().to_owned(),
            id: id.to_owned(),
            title,
            cwd: cwd.to_owned(),
            last_seen: now,
        });
    }
    registry.sessions.sort_by_key(|session| std::cmp::Reverse(session.last_seen));
    registry.sessions.truncate(REGISTRY_LIMIT);
    registry.version = REGISTRY_VERSION;
    let bytes = serde_json::to_vec_pretty(&registry).map_err(std::io::Error::other)?;
    crate::atomic_file::write(path, &bytes)
}

fn valid_registry_id(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= 64
        && id.bytes().all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b'.'))
}

fn load_registry(path: &Path) -> SessionRegistry {
    std::fs::read(path)
        .ok()
        .and_then(|bytes| serde_json::from_slice(&bytes).ok())
        .unwrap_or_default()
}

fn registry_sessions() -> Vec<AiSession> {
    load_registry(&registry_path())
        .sessions
        .into_iter()
        .filter_map(|session| {
            let source = crate::ai_agents::AgentKind::parse(&session.source)?;
            Some(AiSession {
                source,
                id: session.id,
                title: session.title,
                project: session.cwd,
                modified: UNIX_EPOCH.checked_add(Duration::from_secs(session.last_seen))?,
                path: None,
            })
        })
        .collect()
}

/// 扫描 CLI 原生档案并与 hook 索引合并；同一 source/id 只保留一条。
pub fn scan(limit: usize) -> Vec<AiSession> {
    merge_sessions(scan_claude().into_iter().chain(scan_codex()), registry_sessions(), limit)
}

fn merge_sessions(
    native: impl IntoIterator<Item = AiSession>,
    indexed: Vec<AiSession>,
    limit: usize,
) -> Vec<AiSession> {
    use std::collections::hash_map::Entry;
    let mut by_key = HashMap::new();
    for session in native {
        match by_key.entry((session.source, session.id.clone())) {
            Entry::Vacant(slot) => {
                slot.insert(session);
            },
            Entry::Occupied(mut slot) => {
                // After a restore two native files can have the same thread ID.
                // Pick a stable winner before applying the registry timestamp.
                let old = slot.get();
                if (session.modified, &session.path) > (old.modified, &old.path) {
                    slot.insert(session);
                }
            },
        }
    }
    for indexed in indexed {
        let key = (indexed.source, indexed.id.clone());
        if let Some(existing) = by_key.get_mut(&key) {
            existing.modified = existing.modified.max(indexed.modified);
            if existing.project.is_empty() {
                existing.project = indexed.project;
            }
            if existing.title.is_empty() {
                existing.title = indexed.title;
            }
        } else {
            by_key.insert(key, indexed);
        }
    }
    let mut all: Vec<_> = by_key.into_values().collect();
    all.sort_unstable_by(|a, b| {
        b.modified
            .cmp(&a.modified)
            .then_with(|| a.source.slug().cmp(b.source.slug()))
            .then_with(|| a.id.cmp(&b.id))
    });
    // Do not turn a page of conflicting headers into an unbounded disk scan.
    all.truncate(limit);
    all.retain_mut(AiSession::fill_details);
    all
}

/// 「3 分钟前 / 2 小时前 / 5 天前」式的相对时间，面板右侧的 hint 用。
pub fn relative_label(modified: SystemTime, language: crate::i18n::UiLanguage) -> String {
    use crate::i18n::Message;
    let elapsed = SystemTime::now().duration_since(modified).unwrap_or(Duration::ZERO);
    let minutes = elapsed.as_secs() / 60;
    let (singular, plural, count) = match minutes {
        0 => return language.text(Message::VcsTimeNow).to_owned(),
        1..=59 => (Message::VcsTimeMinute, Message::VcsTimeMinutes, minutes),
        60..=1439 => (Message::VcsTimeHour, Message::VcsTimeHours, minutes / 60),
        _ => (Message::VcsTimeDay, Message::VcsTimeDays, minutes / 1440),
    };
    if count == 1 {
        language.text(singular).to_owned()
    } else {
        language.format(plural, &[("count", &count.to_string())])
    }
}

fn modified_of(path: &Path) -> SystemTime {
    path.metadata().and_then(|m| m.modified()).unwrap_or(SystemTime::UNIX_EPOCH)
}

/// `~/.claude/projects/<编码目录>/<uuid>.jsonl`，一个文件一个会话。
fn scan_claude() -> Vec<AiSession> {
    let Some(root) = crate::platform::dirs::home_dir().map(|h| h.join(".claude").join("projects"))
    else {
        return Vec::new();
    };
    let Ok(projects) = std::fs::read_dir(root) else { return Vec::new() };
    let mut out = Vec::new();
    for project in projects.flatten() {
        let project_label = project.file_name().to_string_lossy().into_owned();
        let Ok(files) = std::fs::read_dir(project.path()) else { continue };
        for file in files.flatten() {
            let path = file.path();
            if path.extension().is_none_or(|e| e != "jsonl") {
                continue;
            }
            let Some(id) = path.file_stem().map(|s| s.to_string_lossy().into_owned()) else {
                continue;
            };
            out.push(AiSession {
                source: crate::ai_agents::AgentKind::Claude,
                id,
                title: String::new(),
                project: project_label.clone(),
                modified: modified_of(&path),
                path: Some(path),
            });
        }
    }
    out
}

/// `$CODEX_HOME/sessions/YYYY/MM/DD/rollout-<时间戳>-<uuid>.jsonl`。
fn scan_codex() -> Vec<AiSession> {
    let Some(home) = crate::platform::dirs::codex_home() else { return Vec::new() };
    let Ok(root) = std::path::absolute(home.join("sessions")) else { return Vec::new() };
    scan_codex_root(root)
}

fn scan_codex_root(root: PathBuf) -> Vec<AiSession> {
    let mut out = Vec::new();
    // 目录按年/月/日三层嵌套；有限深度的手写递归比引一个 walkdir 轻。
    let mut stack = vec![(root, 0u8)];
    while let Some((dir, depth)) = stack.pop() {
        let Ok(entries) = std::fs::read_dir(dir) else { continue };
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_dir() {
                if depth < 4 {
                    stack.push((path, depth + 1));
                }
                continue;
            }
            if path.extension().is_none_or(|e| e != "jsonl") {
                continue;
            }
            let Some(id) = codex_session_id(&path) else { continue };
            out.push(AiSession {
                source: crate::ai_agents::AgentKind::Codex,
                id,
                title: String::new(),
                project: String::new(),
                modified: modified_of(&path),
                path: Some(path),
            });
        }
    }
    out
}

/// rollout 文件名末尾是会话 uuid：`rollout-2026-08-01T12-30-00-<uuid>.jsonl`。
/// 按「最后 36 个字符 + 连字符位置」验证，不然时间戳里的数字段会被当成 id。
fn codex_session_id(path: &Path) -> Option<String> {
    crate::session::codex_rollout_id(path.to_str()?).map(str::to_owned)
}

fn read_head(path: &Path, limit: usize) -> std::io::Result<String> {
    use std::io::Read;
    let mut file = std::fs::File::open(path)?;
    let mut buffer = vec![0u8; limit];
    let mut filled = 0;
    // read 不保证填满：读到 EOF 或缓冲满为止。
    loop {
        let n = file.read(&mut buffer[filled..])?;
        if n == 0 {
            break;
        }
        filled += n;
        if filled == buffer.len() {
            break;
        }
    }
    buffer.truncate(filled);
    Ok(String::from_utf8_lossy(&buffer).into_owned())
}

fn truncate_title(text: &str) -> String {
    let text = text.trim().replace(['\r', '\n'], " ");
    let mut out: String = text.chars().take(TITLE_STORAGE_CHARS).collect();
    if text.chars().count() > TITLE_STORAGE_CHARS {
        out.push('…');
    }
    out
}

/// CLI 自动注入的指令/上下文块——JSONL 里挂在 user 名下，看着像"第一条用户
/// 消息"，实际没有一个字是用户敲的。拿它们当标题，列表里就是一排
/// 「# AGENTS.md instructions <INSTRUCTIONS>…」（用户 08-02 截图的现场）。
fn looks_injected(text: &str) -> bool {
    text.starts_with('<')
        || text.starts_with("Caveat:")
        || text.starts_with("# AGENTS.md")
        || text.starts_with("# CLAUDE.md")
        || text.starts_with("[Request interrupted")
}

/// claude 会话的标题：优先 `summary` 行（压缩过的会话第一行就是），否则
/// 首条 user 消息的文本。头部截断出的半行 JSON 解析失败即跳过，天然安全。
fn claude_title(head: &str) -> Option<String> {
    for line in head.lines() {
        let Ok(value) = serde_json::from_str::<serde_json::Value>(line) else { continue };
        match value.get("type").and_then(|t| t.as_str()) {
            Some("summary") => {
                if let Some(summary) = value.get("summary").and_then(|s| s.as_str()) {
                    if !summary.trim().is_empty() {
                        return Some(truncate_title(summary));
                    }
                }
            },
            Some("user") => {
                let content = value.pointer("/message/content");
                let text = match content {
                    Some(serde_json::Value::String(text)) => Some(text.clone()),
                    Some(serde_json::Value::Array(parts)) => parts.iter().find_map(|part| {
                        (part.get("type").and_then(|t| t.as_str()) == Some("text"))
                            .then(|| part.get("text").and_then(|t| t.as_str()).map(str::to_owned))
                            .flatten()
                    }),
                    _ => None,
                };
                if let Some(text) = text {
                    let text = text.trim();
                    // isMeta 是 CLI 打在注入行上的标记（/clear 回显、上下文
                    // 快照等）——内容再像人话也不是用户说的；没打标记的再过
                    // 一遍 `looks_injected` 的形态筛。
                    let meta = value.get("isMeta").and_then(|m| m.as_bool()).unwrap_or(false);
                    if !meta && !text.is_empty() && !looks_injected(text) {
                        return Some(truncate_title(text));
                    }
                }
            },
            _ => {},
        }
    }
    None
}

/// codex rollout 的 (标题, cwd)：session_meta 行给 cwd，首条 user 输入给标题。
fn codex_details(head: &str, file: &str) -> Option<(Option<String>, Option<String>)> {
    let mut title = None;
    let mut cwd = None;
    let mut saw_header = false;
    for line in head.lines() {
        if title.is_some() && saw_header {
            break;
        }
        let Ok(value) = serde_json::from_str::<serde_json::Value>(line) else { continue };
        if !saw_header && value["type"] == "session_meta" {
            saw_header = true;
            let payload = value.get("payload").unwrap_or(&value);
            // Older files may have no ID in their header. Missing evidence is
            // not a contradiction, but never pair another thread's cwd with
            // a filename-derived resume/fork command or revive its stale hook.
            if (payload.get("id").is_some() || payload.get("session_id").is_some())
                && crate::session::codex_metadata_id(payload, file)?
                    != crate::session::codex_rollout_id(file)?
            {
                return None;
            }
            if payload
                .get("thread_source")
                .or_else(|| value.get("thread_source"))
                .is_some_and(|thread| thread != "user")
                || payload
                    .get("source")
                    .is_some_and(|source| source == "subagent" || source.get("subagent").is_some())
            {
                return None;
            }
            cwd = payload
                .get("cwd")
                .and_then(|c| c.as_str())
                .filter(|dir| crate::session::valid_absolute_native_path(dir))
                .map(str::to_owned);
            continue;
        }
        let Some(payload) = value.get("payload") else { continue };
        if title.is_none()
            && payload.get("role").and_then(|r| r.as_str()) == Some("user")
            && let Some(parts) = payload.get("content").and_then(|c| c.as_array())
        {
            let text = parts.iter().find_map(|part| {
                (part.get("type").and_then(|t| t.as_str()) == Some("input_text"))
                    .then(|| part.get("text").and_then(|t| t.as_str()).map(str::to_owned))
                    .flatten()
            });
            if let Some(text) = text {
                let text = text.trim();
                if !text.is_empty() && !looks_injected(text) {
                    title = Some(truncate_title(text));
                }
            }
        }
    }
    Some((title, cwd))
}

#[cfg(test)]
mod tests {
    use super::*;

    const THREAD: &str = "0199a213-c2a4-7cf5-8f6b-d746fbb6e86c";
    const ROLLOUT: &str = "/sessions/rollout-date-0199a213-c2a4-7cf5-8f6b-d746fbb6e86c.jsonl";

    #[test]
    fn old_registry_and_duplicate_rollouts_resolve_to_one_confirmed_directory() {
        let root = tempfile::tempdir().unwrap();
        let dir = root.path().join("2026/12/01");
        std::fs::create_dir_all(&dir).unwrap();
        let meta = serde_json::json!({"type":"session_meta", "payload":{
            "source":"vscode", "originator":"codex-tui", "thread_source":"user",
            "session_id":THREAD, "cwd":"/project-b"
        }});
        let head = format!(
            "{{\"type\":\"turn_context\",\"payload\":{{\"cwd\":\"/unrelated\"}}}}\n{meta}\n"
        );
        for stamp in ["old", "new"] {
            std::fs::write(dir.join(format!("rollout-{stamp}-{THREAD}.jsonl")), &head).unwrap();
        }
        let mut stale = AiSession::test_session(AiSessionSource::Codex, THREAD, "keep title");
        stale.project = "/project-a".into();
        let rows = merge_sessions(scan_codex_root(root.path().to_owned()), vec![stale], 30);
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].project, "/project-b");
        assert_eq!(rows[0].title, "keep title");
        assert_eq!(rows[0].resume_command(), Some(format!("codex resume {THREAD}")));
        assert_eq!(rows[0].fork_command(), Some(format!("codex fork {THREAD}")));
    }

    #[test]
    fn contradictory_codex_headers_do_not_revive_stale_hook_targets() {
        let root = tempfile::tempdir().unwrap();
        let path = root.path().join(format!("rollout-date-{THREAD}.jsonl"));
        for payload in [
            serde_json::json!({"id":"1199a213-c2a4-7cf5-8f6b-d746fbb6e86c"}),
            serde_json::json!({"id":THREAD, "thread_source":"guardian"}),
            serde_json::json!({"id":THREAD, "source":{"subagent":"review"}}),
        ] {
            let meta = serde_json::json!({"type":"session_meta", "payload":payload});
            std::fs::write(&path, meta.to_string()).unwrap();
            let stale = AiSession::test_session(AiSessionSource::Codex, THREAD, "old");
            let rows = merge_sessions(scan_codex_root(root.path().to_owned()), vec![stale], 30);
            assert!(rows.is_empty());
        }
        let legacy = r#"{"type":"session_meta","payload":{"cwd":"/legacy"}}"#;
        assert_eq!(codex_details(legacy, ROLLOUT).unwrap().1.as_deref(), Some("/legacy"));
        let turn = r#"{"type":"turn_context","payload":{"cwd":"/unrelated"}}"#;
        assert_eq!(codex_details(turn, ROLLOUT).unwrap().1, None);
    }

    #[test]
    fn a_compacted_claude_session_titles_from_its_summary_line() {
        let head = r#"{"type":"summary","summary":"修复 SSH 编辑器身份条","leafUuid":"x"}
{"type":"user","message":{"content":"继续"}}"#;
        assert_eq!(claude_title(head), Some("修复 SSH 编辑器身份条".to_owned()));
    }

    #[test]
    fn a_fresh_claude_session_titles_from_the_first_user_message() {
        let head = r#"{"type":"file-history-snapshot","messageId":"m1"}
{"type":"user","message":{"role":"user","content":[{"type":"text","text":"帮我查一下这个 panic 的根因"}]}}"#;
        assert_eq!(claude_title(head), Some("帮我查一下这个 panic 的根因".to_owned()));
    }

    #[test]
    fn injected_system_blocks_never_become_titles() {
        // 首条 user 是 <system-reminder> 注入时要跳过它取下一条真人消息。
        let head = r#"{"type":"user","message":{"content":"<system-reminder>ctx</system-reminder>"}}
{"type":"user","message":{"content":"真正的问题"}}"#;
        assert_eq!(claude_title(head), Some("真正的问题".to_owned()));
    }

    #[test]
    fn injected_instructions_and_meta_lines_never_become_titles() {
        // 用户 08-02 截图：列表里一排「# AGENTS.md instructions…」。这类
        // 注入块（还有打了 isMeta 的 /clear 回显）都挂在 user 名下，必须
        // 跳过去取后面第一条真人消息。
        let head = r##"{"type":"user","message":{"content":[{"type":"text","text":"# AGENTS.md instructions <INSTRUCTIONS> 【基础环境与规范】"}]}}
{"type":"user","isMeta":true,"message":{"content":"看着像人话的注入行"}}
{"type":"user","message":{"content":"Caveat: The messages below were generated..."}}
{"type":"user","message":{"content":"真正的第一句"}}"##;
        assert_eq!(claude_title(head), Some("真正的第一句".to_owned()));
    }

    #[test]
    fn codex_agents_md_injection_is_skipped() {
        let head = r##"{"timestamp":"t","type":"session_meta","payload":{"id":"0199a213-c2a4-7cf5-8f6b-d746fbb6e86c","cwd":"D:\\proj"}}
{"type":"response_item","payload":{"type":"message","role":"user","content":[{"type":"input_text","text":"# AGENTS.md instructions\n【基础环境与规范】"}]}}
{"type":"response_item","payload":{"type":"message","role":"user","content":[{"type":"input_text","text":"帮我看个 bug"}]}}"##;
        let (title, cwd) = codex_details(head, ROLLOUT).unwrap();
        assert_eq!(title, Some("帮我看个 bug".to_owned()));
        assert_eq!(cwd, Some(r"D:\proj".to_owned()));
    }

    #[test]
    fn place_labels_shorten_to_something_recognizable() {
        let codex = AiSession {
            source: AiSessionSource::Codex,
            id: "x".into(),
            title: String::new(),
            project: Path::new("projects").join("nebula").to_string_lossy().into_owned(),
            modified: SystemTime::UNIX_EPOCH,
            path: None,
        };
        assert_eq!(codex.place_label(), "nebula");
        let claude = AiSession {
            source: AiSessionSource::Claude,
            project: "D--temp-build-nebula".into(),
            ..codex
        };
        assert_eq!(claude.place_label(), "nebula");
    }

    #[test]
    fn a_truncated_trailing_line_is_ignored_not_fatal() {
        let head = "{\"type\":\"summary\",\"summary\":\"标题\"}\n{\"type\":\"user\",\"mess";
        assert_eq!(claude_title(head), Some("标题".to_owned()));
    }

    #[test]
    fn codex_rollout_yields_cwd_and_first_user_text() {
        let head = r#"{"timestamp":"t","type":"session_meta","payload":{"id":"0199a213-c2a4-7cf5-8f6b-d746fbb6e86c","cwd":"D:\\proj"}}
{"type":"response_item","payload":{"type":"message","role":"user","content":[{"type":"input_text","text":"打包发布"}]}}"#;
        let (title, cwd) = codex_details(head, ROLLOUT).unwrap();
        assert_eq!(title, Some("打包发布".to_owned()));
        assert_eq!(cwd, Some(r"D:\proj".to_owned()));
    }

    #[test]
    fn codex_ids_come_from_the_uuid_tail_only() {
        let path = Path::new(
            "/sessions/rollout-2026-08-01T12-30-00-0199a213-c2a4-7cf5-8f6b-d746fbb6e86c.jsonl",
        );
        assert_eq!(codex_session_id(path), Some("0199a213-c2a4-7cf5-8f6b-d746fbb6e86c".to_owned()));
        // 名字不带 uuid 的不是会话文件。
        assert_eq!(codex_session_id(Path::new("rollout-notes.jsonl")), None);
    }

    #[test]
    fn resume_commands_match_each_clis_syntax() {
        let claude = AiSession {
            source: AiSessionSource::Claude,
            id: "abc-123".into(),
            title: String::new(),
            project: String::new(),
            modified: SystemTime::UNIX_EPOCH,
            path: None,
        };
        assert_eq!(claude.resume_command().as_deref(), Some("claude --resume abc-123"));
        assert_eq!(
            claude.fork_command().as_deref(),
            Some("claude --resume abc-123 --fork-session")
        );
        let codex = AiSession { source: AiSessionSource::Codex, ..claude };
        assert_eq!(codex.resume_command().as_deref(), Some("codex resume abc-123"));
        assert_eq!(codex.fork_command().as_deref(), Some("codex fork abc-123"));
    }

    #[test]
    fn hook_registry_upserts_identity_without_transcript_content() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("ai_sessions.json");
        record_hook_session_at(&path, "opencode", "session-1", r"D:\repo", None).unwrap();
        record_hook_session_at(
            &path,
            "opencode",
            "session-1",
            r"D:\repo\worktree",
            Some("修复登录"),
        )
        .unwrap();
        let registry = load_registry(&path);
        assert_eq!(registry.sessions.len(), 1);
        let saved = &registry.sessions[0];
        assert_eq!(saved.source, "opencode");
        assert_eq!(saved.id, "session-1");
        assert_eq!(saved.cwd, r"D:\repo\worktree");
        assert_eq!(saved.title, "修复登录");
        let raw = std::fs::read_to_string(path).unwrap();
        assert!(!raw.contains("message"));
        assert!(!raw.contains("transcript"));
    }

    #[test]
    fn titles_collapse_newlines_and_cap_length() {
        let long = "第一行\n第二行".to_owned() + &"字".repeat(TITLE_STORAGE_CHARS + 80);
        let title = truncate_title(&long);
        assert!(title.starts_with("第一行 第二行"));
        assert!(title.ends_with('…'));
        assert!(title.chars().count() <= TITLE_STORAGE_CHARS + 1);
    }

    #[test]
    fn the_rewrite_interval_is_pure() {
        let session = RegistrySession {
            source: "opencode".into(),
            id: "session-1".into(),
            title: "标题".into(),
            cwd: r"D:\repo".into(),
            last_seen: 1_000,
        };
        // 未变化的身份在窗口内可跳过；空字段表示保留旧值。
        assert!(unchanged_within_interval(&session, r"D:\repo", "标题", 1_059));
        assert!(unchanged_within_interval(&session, "", "", 1_010));
        // 到达窗口边界或字段变化必须落盘。
        assert!(!unchanged_within_interval(&session, r"D:\repo", "标题", 1_060));
        assert!(!unchanged_within_interval(&session, r"D:\other", "标题", 1_010));
        assert!(!unchanged_within_interval(&session, r"D:\repo", "别的标题", 1_010));
    }

    /// 未知字段会被 serde 忽略而原样保留；用它观察是否发生了重写。
    fn write_sentinel_registry(path: &Path, id: &str, last_seen: u64) {
        let json = format!(
            r#"{{"version":1,"sentinel":true,"sessions":[{{"source":"opencode","id":"{id}","cwd":"D:\\repo","last_seen":{last_seen}}}]}}"#
        );
        std::fs::write(path, json).unwrap();
    }

    #[test]
    fn unchanged_events_within_a_minute_skip_the_rewrite() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("ai_sessions.json");
        let now = SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_secs();
        write_sentinel_registry(&path, "session-2", now);
        record_hook_session_at(&path, "opencode", "session-2", r"D:\repo", None).unwrap();
        // 同 cwd、无新标题且 last_seen 在 60s 内：不重写，哨兵字段仍在。
        assert!(std::fs::read_to_string(&path).unwrap().contains("sentinel"));
    }

    #[test]
    fn changed_cwd_or_title_still_rewrites() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("ai_sessions.json");
        record_hook_session_at(&path, "opencode", "session-3", r"D:\repo", Some("旧标题")).unwrap();
        record_hook_session_at(&path, "opencode", "session-3", r"D:\repo\worktree", None).unwrap();
        let registry = load_registry(&path);
        assert_eq!(registry.sessions[0].cwd, r"D:\repo\worktree");
        // 本次没给标题，旧标题保留。
        assert_eq!(registry.sessions[0].title, "旧标题");
        record_hook_session_at(&path, "opencode", "session-3", r"D:\repo\worktree", Some("新标题"))
            .unwrap();
        assert_eq!(load_registry(&path).sessions[0].title, "新标题");
    }

    #[test]
    fn events_after_the_interval_still_write() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("ai_sessions.json");
        let now = SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_secs();
        write_sentinel_registry(&path, "session-4", now - REGISTRY_WRITE_INTERVAL_SECS);
        record_hook_session_at(&path, "opencode", "session-4", r"D:\repo", None).unwrap();
        // 到了窗口边界必须重写：哨兵消失且 last_seen 前移。
        assert!(!std::fs::read_to_string(&path).unwrap().contains("sentinel"));
        assert!(load_registry(&path).sessions[0].last_seen >= now);
    }

    #[test]
    fn new_sessions_still_write() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("ai_sessions.json");
        record_hook_session_at(&path, "opencode", "session-5", r"D:\repo", None).unwrap();
        assert_eq!(load_registry(&path).sessions.len(), 1);
    }
}
