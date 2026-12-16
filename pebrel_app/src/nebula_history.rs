//! Persistent, scoped command history backing Pebrel's fish-style suggestions.
//!
//! Local Windows shells share one pool. WSL commands are isolated by distro,
//! and SSH commands by destination, so a valid command on one machine never
//! becomes a misleading suggestion on another.

use std::cmp::Reverse;
use std::collections::{BTreeMap, BinaryHeap, HashMap, HashSet};
use std::io::{BufRead, BufReader, Read, Seek, SeekFrom, Write};
use std::ops::Bound::{Included, Unbounded};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

const HISTORY_MAX: usize = 5_000;
pub(crate) const LOCAL_HISTORY_FILE: &str = "pebrel_history.jsonl";
pub(crate) const WSL_HISTORY_FILE: &str = "pebrel_history_wsl.jsonl";
pub(crate) const SSH_HISTORY_FILE: &str = "pebrel_history_ssh.jsonl";

#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub enum HistoryScope {
    #[default]
    Local,
    Wsl(String),
    Ssh(String),
}

impl HistoryScope {
    fn normalized(self) -> Self {
        match self {
            Self::Local => Self::Local,
            Self::Wsl(distro) => Self::Wsl(normalize_identity(&distro)),
            Self::Ssh(destination) => Self::Ssh(normalize_ssh_identity(&destination)),
        }
    }

    fn file_name(&self) -> &'static str {
        match self {
            Self::Local => LOCAL_HISTORY_FILE,
            Self::Wsl(_) => WSL_HISTORY_FILE,
            Self::Ssh(_) => SSH_HISTORY_FILE,
        }
    }

    fn identity(&self) -> Option<&str> {
        match self {
            Self::Local => None,
            Self::Wsl(identity) | Self::Ssh(identity) => Some(identity),
        }
    }
}

fn normalize_identity(identity: &str) -> String {
    identity.trim().to_ascii_lowercase()
}

fn normalize_ssh_identity(destination: &str) -> String {
    let destination = destination.trim();
    match destination.rsplit_once('@') {
        Some((user, host)) => format!("{user}@{}", host.to_ascii_lowercase()),
        None => destination.to_ascii_lowercase(),
    }
}

#[derive(Debug, Default)]
struct HistoryIndex {
    // A stable submission sequence lets repeated commands move without
    // rewriting the positions of every other entry in the pool.
    entries: BTreeMap<u64, Arc<str>>,
    index: BTreeMap<Arc<str>, HistoryRank>,
}

/// Accepted submissions rank by frequency first; the latest use breaks ties.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
struct HistoryRank {
    uses: u64,
    position: u64,
}

fn ranked_commands<'a, Rank: Ord>(
    candidates: impl Iterator<Item = (Rank, &'a str)>,
    limit: usize,
) -> impl DoubleEndedIterator<Item = &'a str> {
    let mut best = BinaryHeap::new();
    for candidate in candidates {
        if best.len() < limit {
            best.push(Reverse(candidate));
        } else if let Some(mut worst) = best.peek_mut()
            && candidate > worst.0
        {
            *worst = Reverse(candidate);
        }
    }
    best.into_sorted_vec().into_iter().map(|Reverse((_, command))| command)
}

impl HistoryIndex {
    fn hint(&self, prefix: &str) -> Option<&str> {
        self.hint_with_cancel(prefix, &|| false)
    }

    fn hint_with_cancel(&self, prefix: &str, cancelled: &dyn Fn() -> bool) -> Option<&str> {
        if prefix.is_empty() {
            return None;
        }
        let mut best: Option<(HistoryRank, &str)> = None;
        for (cmd, &rank) in self.index.range::<str, _>((Included(prefix), Unbounded)) {
            if cancelled() {
                return None;
            }
            if !cmd.starts_with(prefix) {
                break;
            }
            if cmd.len() == prefix.len() {
                continue;
            }
            if best.is_none_or(|(best_rank, _)| rank > best_rank) {
                best = Some((rank, &cmd[prefix.len()..]));
            }
        }
        best.map(|(_, remainder)| remainder)
    }

    fn hints(&self, prefix: &str, limit: usize) -> Vec<(&str, &str)> {
        if prefix.is_empty() || limit == 0 {
            return Vec::new();
        }
        let matches = self
            .index
            .range::<str, _>((Included(prefix), Unbounded))
            .take_while(|(cmd, _)| cmd.starts_with(prefix))
            .filter(|(cmd, _)| cmd.len() != prefix.len())
            .map(|(cmd, &rank)| (rank, cmd.as_ref()));
        ranked_commands(matches, limit).map(|cmd| (cmd, &cmd[prefix.len()..])).collect()
    }

    fn insert(&mut self, cmd: &str) {
        let position = self.entries.last_key_value().map_or(0, |(last, _)| last + 1);
        if let Some(rank) = self.index.get_mut(cmd) {
            let existing =
                self.entries.remove(&rank.position).expect("indexed command has a position");
            rank.uses = rank.uses.saturating_add(1);
            rank.position = position;
            self.entries.insert(position, existing);
            return;
        }

        let command: Arc<str> = cmd.into();
        self.entries.insert(position, command.clone());
        self.index.insert(command, HistoryRank { uses: 1, position });
        if self.entries.len() > HISTORY_MAX {
            let (_, oldest) = self.entries.pop_first().expect("overfull history");
            self.index.remove(&oldest);
        }
    }
}

#[derive(Debug, Default)]
pub struct NebulaHistory {
    pools: HashMap<HistoryScope, HistoryIndex>,
    append_directory: Option<PathBuf>,
    // Shared by every target in a category, just like the JSONL file.
    check_tail: HashSet<&'static str>,
}

impl NebulaHistory {
    pub fn load() -> Self {
        let persist = pebrel_settings::RawSettings::try_load()
            .is_ok_and(|raw| raw.command_history_persists());
        set_persistence(persist);
        Self::load_at(crate::platform::dirs::data_dir(), true)
    }

    fn load_at(directory: &Path, persist: bool) -> Self {
        let mut history = Self {
            pools: HashMap::new(),
            append_directory: persist.then(|| directory.to_path_buf()),
            check_tail: HashSet::new(),
        };
        for scope in [
            HistoryScope::Local,
            HistoryScope::Wsl(String::new()),
            HistoryScope::Ssh(String::new()),
        ] {
            history.load_file(&scope, &directory.join(scope.file_name()));
        }
        history_debug_log(directory, || {
            format!(
                "history_load scopes={} entries={}",
                history.pools.len(),
                history.pools.values().map(|pool| pool.entries.len()).sum::<usize>()
            )
        });
        history
    }

    pub fn record(&mut self, scope: &HistoryScope, cmd: &str, cwd: &str) {
        // A leading space keeps the command out of memory and disk, like bash's
        // `HISTCONTROL=ignorespace`. Callers must pass the line before trimming it.
        if cmd.starts_with(' ') {
            return;
        }
        let scope = scope.clone().normalized();
        let cmd = cmd.trim();
        if cmd.is_empty() {
            return;
        }
        let pool = self.pools.entry(scope.clone()).or_default();
        pool.insert(cmd);
        if let Some(directory) = &self.append_directory
            && PERSIST.load(Ordering::Relaxed)
        {
            let file = scope.file_name();
            if append(directory, &scope, cmd, cwd, self.check_tail.remove(file)).is_err() {
                // A failed write may already have appended part of its line.
                self.check_tail.insert(file);
            }
            history_debug_log(directory, || {
                format!(
                    "history_record scope={scope:?} cmd={cmd:?} cwd={cwd:?} entries={}",
                    pool.entries.len()
                )
            });
        }
    }

    /// Popup search retains spelling and ranks matching commands by frequency, then recency.
    /// Inline ghost suggestions remain literal suffixes of the current input.
    pub fn search(&self, scope: &HistoryScope, text: &str, limit: usize) -> Vec<&str> {
        self.search_with_cancel(scope, text, limit, &|| false)
    }

    pub(crate) fn search_with_cancel(
        &self,
        scope: &HistoryScope,
        text: &str,
        limit: usize,
        cancelled: &dyn Fn() -> bool,
    ) -> Vec<&str> {
        if text.trim().is_empty() || limit == 0 {
            return Vec::new();
        }
        let Some(pool) = self.pools.get(&scope.clone().normalized()) else { return Vec::new() };
        let mut query = pebrel_completions::command_search::CommandQuery::new(text);
        let matches =
            pool.index.iter().take_while(|_| !cancelled()).filter_map(|(command, &rank)| {
                let command = command.as_ref();
                (command != text && query.matches(command)).then_some((rank, command))
            });
        let ranked = ranked_commands(matches, limit);
        if cancelled() {
            return Vec::new();
        }
        ranked.collect()
    }

    pub fn hint(&self, scope: &HistoryScope, prefix: &str) -> Option<&str> {
        self.pools.get(&scope.clone().normalized())?.hint(prefix)
    }

    pub(crate) fn hint_with_cancel(
        &self,
        scope: &HistoryScope,
        prefix: &str,
        cancelled: &dyn Fn() -> bool,
    ) -> Option<&str> {
        self.pools.get(&scope.clone().normalized())?.hint_with_cancel(prefix, cancelled)
    }

    pub fn hints(&self, scope: &HistoryScope, prefix: &str, limit: usize) -> Vec<(&str, &str)> {
        self.pools
            .get(&scope.clone().normalized())
            .map_or_else(Vec::new, |pool| pool.hints(prefix, limit))
    }

    /// The caller serializes this with recording. Failed categories retain their
    /// in-memory entries, while successfully removed files cannot reappear on exit.
    pub(crate) fn clear_at(&mut self, directory: &Path) -> Result<(), String> {
        let mut errors = Vec::new();
        for file in history_file_names() {
            if let Err(error) = std::fs::remove_file(directory.join(file))
                && error.kind() != std::io::ErrorKind::NotFound
            {
                errors.push(format!("{file}: {error}"));
                continue;
            }
            self.check_tail.remove(file);
            self.pools.retain(|scope, _| scope.file_name() != file);
        }
        if errors.is_empty() { Ok(()) } else { Err(errors.join("; ")) }
    }

    fn load_file(&mut self, category: &HistoryScope, path: &Path) {
        let Ok(file) = std::fs::File::open(path) else { return };
        let mut reader = BufReader::new(file);
        let mut line = Vec::new();
        // Split on bytes so a damaged UTF-8 record cannot hide adjacent commands.
        while let Ok(1..) = reader.read_until(b'\n', &mut line) {
            if !line.ends_with(b"\n") {
                self.check_tail.insert(category.file_name());
            }
            if let Ok(text) = std::str::from_utf8(&line)
                && let Some((scope, cmd)) = parse_record(category, text)
            {
                self.pools.entry(scope).or_default().insert(&cmd);
            }
            line.clear();
        }
    }
}

#[cfg(test)]
mod deletion_tests;

pub(crate) fn history_file_names() -> [&'static str; 3] {
    [LOCAL_HISTORY_FILE, WSL_HISTORY_FILE, SSH_HISTORY_FILE]
}

fn history_debug_log(directory: &Path, message: impl FnOnce() -> String) {
    static ENABLED: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    if !*ENABLED.get_or_init(|| {
        std::env::var("PEBREL_DEBUG_LOG").or_else(|_| std::env::var("NEBULA_DEBUG_LOG")).is_ok_and(
            |value| {
                let value = value.trim();
                !value.is_empty() && value != "0" && !value.eq_ignore_ascii_case("false")
            },
        )
    }) {
        return;
    }
    let ts = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|duration| format!("{}.{:03}", duration.as_secs(), duration.subsec_millis()))
        .unwrap_or_else(|_| "0.000".to_owned());
    let path = directory.join("pebrel_debug.log");
    if let Ok(mut file) = std::fs::OpenOptions::new().create(true).append(true).open(path) {
        let _ = writeln!(file, "[{ts}] {}", message());
    }
}

/// Mirrors `command_history_persist`. It starts on so a shell that has not applied
/// settings yet keeps the historical behavior.
static PERSIST: AtomicBool = AtomicBool::new(true);

/// Off keeps new commands in memory only. Existing files stay readable and are not
/// rewritten, so turning it back on resumes appending after them.
pub(crate) fn set_persistence(enabled: bool) {
    PERSIST.store(enabled, Ordering::Relaxed);
}

#[cfg(test)]
pub(crate) fn persistence_enabled() -> bool {
    PERSIST.load(Ordering::Relaxed)
}

/// Serializes tests that flip the process-wide gate so they cannot observe each other.
#[cfg(test)]
pub(crate) static PERSISTENCE_TEST_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

fn append(
    directory: &Path,
    scope: &HistoryScope,
    cmd: &str,
    cwd: &str,
    check_tail: bool,
) -> std::io::Result<()> {
    let ts = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|duration| duration.as_secs())
        .unwrap_or(0);
    let mut record = serde_json::json!({ "ts": ts, "cwd": cwd, "cmd": cmd });
    if let Some(identity) = scope.identity() {
        record["scope"] = serde_json::Value::String(
            match scope {
                HistoryScope::Wsl(_) => "wsl",
                HistoryScope::Ssh(_) => "ssh",
                HistoryScope::Local => unreachable!(),
            }
            .to_owned(),
        );
        record["target"] = serde_json::Value::String(identity.to_owned());
    }
    let path = directory.join(scope.file_name());
    // Formatting directly into the file emits several writes. Assemble the
    // complete line before appending so other processes cannot interleave fields.
    let mut line = record.to_string();
    line.push('\n');
    let mut file =
        std::fs::OpenOptions::new().create(true).append(true).read(check_tail).open(path)?;
    // Another writer may have finished the line since loading. Include any
    // missing separator in the same append as the new record.
    if check_tail && file.metadata()?.len() != 0 {
        file.seek(SeekFrom::End(-1))?;
        let mut last = [0];
        file.read_exact(&mut last)?;
        if last != [b'\n'] {
            line.insert(0, '\n');
        }
    }
    file.write_all(line.as_bytes())
}

fn parse_record(category: &HistoryScope, line: &str) -> Option<(HistoryScope, String)> {
    let value = serde_json::from_str::<serde_json::Value>(line).ok()?;
    let (file, cmd) = record_fields(&value)?;
    if file != category.file_name() {
        return None;
    }
    let scope = match category {
        HistoryScope::Local => HistoryScope::Local,
        HistoryScope::Wsl(_) => HistoryScope::Wsl(normalize_identity(value["target"].as_str()?)),
        HistoryScope::Ssh(_) => {
            HistoryScope::Ssh(normalize_ssh_identity(value["target"].as_str()?))
        },
    };
    Some((scope, cmd.to_owned()))
}

fn record_fields(value: &serde_json::Value) -> Option<(&'static str, &str)> {
    let cmd = value.get("cmd")?.as_str()?.trim();
    if cmd.is_empty() {
        return None;
    }
    // Only a missing scope denotes a legacy local record.
    let file = match value.get("scope") {
        None => LOCAL_HISTORY_FILE,
        Some(scope) => {
            let target = value.get("target")?.as_str()?.trim();
            if target.is_empty() {
                return None;
            }
            match scope.as_str()? {
                "wsl" => WSL_HISTORY_FILE,
                "ssh" => SSH_HISTORY_FILE,
                _ => return None,
            }
        },
    };
    Some((file, cmd))
}

fn sync_record(line: &str) -> Option<(&'static str, u64)> {
    // An imported record must survive a single JSONL append and reload.
    if line.contains('\n') {
        return None;
    }
    let value = serde_json::from_str::<serde_json::Value>(line).ok()?;
    let (file, _) = record_fields(&value)?;
    Some((file, value["ts"].as_u64().unwrap_or(0)))
}

pub(crate) fn record_category_file(line: &str) -> Option<&'static str> {
    sync_record(line).map(|(file, _)| file)
}

/// Local rows must match their file. Merged packets have no source file.
pub(crate) fn newest_sync_records<'a>(
    lines: impl Iterator<Item = (Option<&'a str>, &'a str)>,
    limit: usize,
) -> Vec<String> {
    let candidates = lines.enumerate().filter_map(|(position, (source, line))| {
        let (file, timestamp) = sync_record(line)?;
        // A later submission wins ties, exactly as in a stable sort followed by a tail.
        source.is_none_or(|name| name == file).then_some(((timestamp, position), line))
    });
    ranked_commands(candidates, limit).rev().map(str::to_owned).collect()
}

#[cfg(test)]
mod tests {
    #[test]
    fn cancellation_stops_history_matching_before_traversing_the_whole_pool() {
        let scope = super::HistoryScope::Local;
        let commands: Vec<_> = (0..100).map(|i| format!("git switch branch-{i}")).collect();
        let history = hist(scope.clone(), &commands.iter().map(String::as_str).collect::<Vec<_>>());
        for popup in [false, true] {
            let checks = std::cell::Cell::new(0);
            let cancelled = || {
                checks.set(checks.get() + 1);
                checks.get() >= 3
            };
            if popup {
                assert!(history.search_with_cancel(&scope, "git", 8, &cancelled).is_empty());
            } else {
                assert!(history.hint_with_cancel(&scope, "git", &cancelled).is_none());
            }
            assert!(checks.get() <= 4, "old input must not scan the remaining history");
        }
        assert_eq!(history.hint(&scope, "git switch "), Some("branch-99"));
    }

    #[test]
    fn popup_search_ignores_case_and_keeps_remote_history_scoped() {
        let local = super::HistoryScope::Local;
        let mut history =
            hist(local.clone(), &["Docker compose up", "docker compose logs", "git status"]);
        history
            .pools
            .entry(super::HistoryScope::Wsl("ubuntu".into()))
            .or_default()
            .insert("docker remote-only");
        assert_eq!(
            history.search(&local, "COMPOSE DOCKER", 8),
            vec!["docker compose logs", "Docker compose up"]
        );
        assert_eq!(history.search(&local, "dck cmp", 1), vec!["docker compose logs"]);
        assert!(history.search(&local, "remote-only", 8).is_empty());
        assert_eq!(
            history.hint(&local, "DOCKER"),
            None,
            "an inline suffix cannot correct a prefix's spelling"
        );
    }

    #[test]
    #[ignore = "informational cost measurement with a populated local history"]
    fn popup_search_cost_for_full_history() {
        let scope = super::HistoryScope::Local;
        let mut history = super::NebulaHistory::default();
        let pool = history.pools.entry(scope.clone()).or_default();
        for index in 0..5000 {
            pool.insert(&format!("docker compose -p service-{index} logs --tail 100"));
        }
        let started = std::time::Instant::now();
        for _ in 0..100 {
            std::hint::black_box(history.search(&scope, "DCK CMP logs", 8));
        }
        println!("100 popup queries over 5000 history entries: {:?}", started.elapsed());
    }
    use super::*;

    fn hist(scope: HistoryScope, cmds: &[&str]) -> NebulaHistory {
        let mut history = NebulaHistory::default();
        let pool = history.pools.entry(scope.normalized()).or_default();
        for command in cmds {
            pool.insert(command);
        }
        history
    }

    #[test]
    fn leading_space_commands_stay_out_of_memory_and_disk() {
        let scope = HistoryScope::Ssh("leading-space-unit".into());
        let mut history = NebulaHistory::default();
        history.record(&scope, " echo hidden", "/");
        history.record(&scope, "   echo hidden-too", "/");
        // `record` returns before `append`, so no history file sees these lines.
        assert!(history.pools.get(&scope.normalized()).is_none());
    }

    #[test]
    fn memory_only_commands_still_feed_scoped_suggestions() {
        let mut history = NebulaHistory::default();
        let scope = HistoryScope::Ssh("memory-only-fixture".into());
        history.record(&scope, "echo retained", "/");
        assert_eq!(history.hint(&scope, "echo "), Some("retained"));
        assert!(history.hint(&HistoryScope::Local, "echo ").is_none());
    }

    #[test]
    fn damaged_lines_do_not_hide_valid_commands_or_cross_scope_boundaries() {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join(LOCAL_HISTORY_FILE);
        let data = b"{\"cmd\":\"echo before\"}\r\n\
                     {\"cmd\":\"echo invalid\xff\"}\n\
                     {\"cmd\":\"echo truncated\"\n\
                     {\"scope\":\"ssh\",\"target\":\"box\",\"cmd\":\"echo remote\"}\n\
                     {\"cmd\":\"echo after\"}";
        std::fs::write(&path, data).unwrap();
        let history = NebulaHistory::load_at(directory.path(), false);
        assert_eq!(
            history.search(&HistoryScope::Local, "echo", 8),
            vec!["echo after", "echo before"]
        );
        assert_eq!(history.pools.len(), 1);
        assert_eq!(std::fs::read(path).unwrap(), data);
    }

    #[test]
    fn appending_separates_unterminated_history_even_after_an_invalid_tail() {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join(LOCAL_HISTORY_FILE);
        for tail in [br#"{"cmd":"echo old"}"#.as_slice(), b"{\"cmd\":", b"\xff"] {
            std::fs::write(&path, tail).unwrap();
            let mut history = NebulaHistory::load_at(directory.path(), true);
            assert_eq!(std::fs::read(&path).unwrap(), tail);
            history.record(&HistoryScope::Local, "echo first", "/");
            history.record(&HistoryScope::Local, "echo second", "/");
            let bytes = std::fs::read(&path).unwrap();
            assert!(bytes.starts_with(tail));
            assert_eq!(bytes.iter().filter(|&&byte| byte == b'\n').count(), 3);
            let loaded = NebulaHistory::load_at(directory.path(), false);
            let mut expected = vec!["echo second", "echo first"];
            if tail.ends_with(b"}") {
                expected.push("echo old");
            }
            assert_eq!(loaded.search(&HistoryScope::Local, "echo", 8), expected);
        }
    }

    #[test]
    fn another_writer_finishing_a_shared_history_line_needs_no_extra_separator() {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join(SSH_HISTORY_FILE);
        let old = r#"{"scope":"ssh","target":"first","cmd":"echo old"}"#;
        std::fs::write(&path, old).unwrap();
        let mut history = NebulaHistory::load_at(directory.path(), true);
        std::fs::write(&path, format!("{old}\r\n")).unwrap();
        let other = HistoryScope::Ssh("second".into());
        history.record(&other, "echo new", "/");
        assert_eq!(std::fs::read_to_string(&path).unwrap().lines().count(), 2);
        let loaded = NebulaHistory::load_at(directory.path(), false);
        assert_eq!(loaded.search(&other, "echo", 8), ["echo new"]);
    }

    #[test]
    fn concurrent_appenders_preserve_complete_history_records() {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join(LOCAL_HISTORY_FILE);
        let writers = 8;
        let per_writer = 64;
        let barrier = std::sync::Barrier::new(writers);
        std::thread::scope(|tasks| {
            for writer in 0..writers {
                let (directory, barrier) = (directory.path(), &barrier);
                tasks.spawn(move || {
                    barrier.wait();
                    for index in 0..per_writer {
                        let command = format!("echo fixture-{writer}-{index}");
                        append(directory, &HistoryScope::Local, &command, "/fixture", false)
                            .unwrap();
                    }
                });
            }
        });
        let contents = std::fs::read_to_string(path).unwrap();
        let mut commands = std::collections::HashSet::new();
        for line in contents.lines() {
            let (scope, command) = parse_record(&HistoryScope::Local, line)
                .expect("each append must remain a complete history record");
            assert_eq!(scope, HistoryScope::Local);
            assert!(commands.insert(command));
        }
        assert_eq!(commands.len(), writers * per_writer);
    }

    #[test]
    fn hint_returns_remainder_of_newest_match() {
        let scope = HistoryScope::Local;
        let history = hist(scope.clone(), &["cargo build", "cargo test", "git status"]);
        assert_eq!(history.hint(&scope, "cargo "), Some("test"));
        assert_eq!(history.hint(&scope, "git "), Some("status"));
    }

    #[test]
    fn exact_missing_and_empty_prefixes_have_no_hint() {
        let scope = HistoryScope::Local;
        let history = hist(scope.clone(), &["cargo build"]);
        assert_eq!(history.hint(&scope, "cargo build"), None);
        assert_eq!(history.hint(&scope, "npm "), None);
        assert_eq!(history.hint(&scope, ""), None);
    }

    #[test]
    fn rerunning_a_command_moves_it_to_the_newest_position() {
        let scope = HistoryScope::Local;
        let history = hist(scope.clone(), &["ls", "ll", "ls"]);
        assert_eq!(history.hint(&scope, "l"), Some("s"));
    }

    #[test]
    fn frequency_precedes_recency_for_inline_popup_and_list_suggestions() {
        let scope = HistoryScope::Ssh("user@host".into());
        let history = hist(scope.clone(), &["git status", "git status", "git pull", "git push"]);
        assert_eq!(history.hint(&scope, "git "), Some("status"));
        assert_eq!(history.search(&scope, "git", 3), vec!["git status", "git push", "git pull"]);
        assert_eq!(history.hints(&scope, "git ", 1), vec![("git status", "status")]);
        assert!(history.search(&HistoryScope::Local, "git", 3).is_empty());
        let mut history = history;
        history.pools.get_mut(&scope).unwrap().insert("git pull");
        assert_eq!(history.search(&scope, "git", 3), vec!["git pull", "git status", "git push"]);
    }

    #[test]
    fn reloading_existing_records_recovers_frequency_without_a_format_migration() {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join(SSH_HISTORY_FILE);
        std::fs::write(
            &path,
            [
                r#"{"scope":"ssh","target":"user@host","cmd":"git status"}"#,
                r#"{"scope":"ssh","target":"user@host","cmd":"git status"}"#,
                r#"{"scope":"ssh","target":"user@host","cmd":"git pull"}"#,
                r#"{"scope":"ssh","target":"other@host","cmd":"git push"}"#,
            ]
            .join("\n"),
        )
        .unwrap();
        let mut history = NebulaHistory::default();
        history.load_file(&HistoryScope::Ssh(String::new()), &path);
        assert_eq!(history.hint(&HistoryScope::Ssh("user@host".into()), "git "), Some("status"));
        history.clear_at(directory.path()).unwrap();
        assert!(history.pools.is_empty());
    }

    #[test]
    fn eviction_removes_frequency_and_recency_together() {
        let mut pool = HistoryIndex::default();
        for _ in 0..10 {
            pool.insert("stale");
        }
        for i in 0..HISTORY_MAX {
            pool.insert(&format!("command {i}"));
        }
        assert!(!pool.index.contains_key("stale"));
        pool.insert("stale");
        assert_eq!(pool.index["stale"].uses, 1);
        assert_eq!(pool.entries.len(), HISTORY_MAX);
        assert_eq!(pool.index.len(), HISTORY_MAX);
    }

    #[test]
    fn bounded_prefix_and_fuzzy_results_agree_with_full_history_order() {
        let scope = HistoryScope::Local;
        let mut history = NebulaHistory::default();
        let pool = history.pools.entry(scope.clone()).or_default();
        for i in 0..64 {
            for _ in 0..(i % 5 + 1) {
                pool.insert(&format!("git branch {i}"));
            }
        }
        let mut ordered: Vec<_> = history.pools[&scope].index.iter().collect();
        ordered.sort_unstable_by_key(|(_, rank)| Reverse(**rank));
        for limit in [0, 1, 8, 64, usize::MAX] {
            let expected: Vec<_> =
                ordered.iter().take(limit).map(|(cmd, _)| cmd.as_ref()).collect();
            let prefix: Vec<_> =
                history.hints(&scope, "git ", limit).into_iter().map(|p| p.0).collect();
            assert_eq!(prefix, expected);
            assert_eq!(history.search(&scope, "GT BR", limit), expected);
        }
    }

    #[test]
    fn resubmitting_the_oldest_command_protects_it_from_the_next_eviction() {
        let mut pool = HistoryIndex::default();
        for i in 0..HISTORY_MAX {
            pool.insert(&format!("git switch topic-{i}"));
        }
        pool.insert("git switch topic-0");
        pool.insert("git switch new");
        assert_eq!(pool.hint("git switch "), Some("topic-0"));
        assert!(!pool.index.contains_key("git switch topic-1"));
        assert_eq!(pool.entries.len(), HISTORY_MAX);
        assert_eq!(pool.index.len(), HISTORY_MAX);
        for (command, rank) in &pool.index {
            assert!(Arc::ptr_eq(command, &pool.entries[&rank.position]));
        }
    }

    #[test]
    fn prefix_ranges_do_not_bleed_into_adjacent_commands() {
        let scope = HistoryScope::Local;
        let history = hist(scope.clone(), &["git push", "gitk"]);
        assert_eq!(history.hint(&scope, "git "), Some("push"));
    }

    #[test]
    fn scopes_do_not_leak_commands() {
        let local = HistoryScope::Local;
        let wsl = HistoryScope::Wsl("Ubuntu".to_owned());
        let ssh = HistoryScope::Ssh("root@example.com".to_owned());
        let mut history = NebulaHistory::default();
        history.pools.entry(local.clone().normalized()).or_default().insert("dir windows");
        history.pools.entry(wsl.clone().normalized()).or_default().insert("sudo apt update");
        history.pools.entry(ssh.clone().normalized()).or_default().insert("systemctl restart api");

        assert_eq!(history.hint(&local, "dir "), Some("windows"));
        assert_eq!(history.hint(&wsl, "sudo "), Some("apt update"));
        assert_eq!(history.hint(&ssh, "systemctl "), Some("restart api"));
        assert_eq!(history.hint(&local, "sudo "), None);
        assert_eq!(history.hint(&wsl, "systemctl "), None);
    }

    #[test]
    fn remote_identity_is_case_insensitive() {
        let stored = HistoryScope::Wsl("ubuntu".to_owned());
        let queried = HistoryScope::Wsl("Ubuntu".to_owned());
        let history = hist(stored, &["apt update"]);
        assert_eq!(history.hint(&queried, "apt "), Some("update"));
    }

    #[test]
    fn ssh_normalization_preserves_case_sensitive_user_names() {
        assert_eq!(
            HistoryScope::Ssh("BuildUser@EXAMPLE.COM:22".to_owned()).normalized(),
            HistoryScope::Ssh("BuildUser@example.com:22".to_owned())
        );
        assert_ne!(
            HistoryScope::Ssh("BuildUser@example.com".to_owned()).normalized(),
            HistoryScope::Ssh("builduser@example.com".to_owned()).normalized()
        );
    }

    #[test]
    fn hints_list_matches_newest_first_and_skip_exact() {
        let scope = HistoryScope::Local;
        let history = hist(scope.clone(), &["git pull", "git push", "git status", "git p"]);
        assert_eq!(
            history.hints(&scope, "git p", 2),
            vec![("git push", "ush"), ("git pull", "ull")]
        );
    }

    #[test]
    fn sync_records_route_back_to_their_category_files() {
        assert_eq!(record_category_file(r#"{"cmd":"dir"}"#), Some(LOCAL_HISTORY_FILE));
        assert_eq!(
            record_category_file(r#"{"scope":"wsl","target":"ubuntu","cmd":"ls"}"#),
            Some(WSL_HISTORY_FILE)
        );
        assert_eq!(
            record_category_file(r#"{"scope":"ssh","target":"me@box","cmd":"pwd"}"#),
            Some(SSH_HISTORY_FILE)
        );
        assert_eq!(record_category_file(r#"{"scope":"ssh","cmd":"pwd"}"#), None);
        assert_eq!(record_category_file(r#"{"scope":"future","cmd":"pwd"}"#), None);
        assert_eq!(record_category_file(r#"{"cmd":"  "}"#), None);
        assert_eq!(record_category_file("not json"), None);
    }

    #[test]
    fn category_files_reject_mismatched_record_scopes() {
        let wsl_file = HistoryScope::Wsl(String::new());
        let ssh_record = r#"{"scope":"ssh","target":"me@box","cmd":"pwd"}"#;
        assert_eq!(parse_record(&wsl_file, ssh_record), None);

        for malformed in [
            r#"{"scope":null,"target":"me@box","cmd":"pwd"}"#,
            r#"{"scope":false,"target":"me@box","cmd":"pwd"}"#,
            r#"{"scope":["ssh"],"target":"me@box","cmd":"pwd"}"#,
        ] {
            assert_eq!(record_category_file(malformed), None);
            assert_eq!(parse_record(&HistoryScope::Local, malformed), None);
        }

        let local_record = r#"{"cmd":"dir"}"#;
        assert_eq!(
            parse_record(&HistoryScope::Local, local_record),
            Some((HistoryScope::Local, "dir".to_owned()))
        );
    }

    #[test]
    fn disabled_persistence_keeps_new_commands_in_memory_only() {
        struct Restore;
        impl Drop for Restore {
            fn drop(&mut self) {
                super::set_persistence(true);
            }
        }
        let _lock = super::PERSISTENCE_TEST_LOCK.lock().unwrap_or_else(|error| error.into_inner());
        let _restore = Restore;
        let directory = tempfile::tempdir().unwrap();
        let mut history = NebulaHistory::load_at(directory.path(), true);
        let scope = HistoryScope::Ssh("memory-only-qa".into());
        super::set_persistence(false);
        history.record(&scope, "echo memory-only", "/");
        assert_eq!(history.hint(&scope, "echo memory-"), Some("only"));
        let path = directory.path().join(SSH_HISTORY_FILE);
        assert!(!path.exists());
        super::set_persistence(true);
        history.record(&scope, "echo persisted-again", "/");
        let saved = std::fs::read_to_string(path).unwrap();
        assert!(!saved.contains("echo memory-only"));
        assert!(saved.contains("echo persisted-again"));
    }
}
