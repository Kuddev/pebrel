//! 应用补齐入口：管理共享来源和请求快照，不持有窗口、终端网格或执行器。

use std::sync::{
    Arc, Mutex, OnceLock,
    atomic::{AtomicBool, AtomicU64, Ordering},
};

use crate::display::suggest_engine::{self, HistorySource, Input, SuggestSources};
use crate::display::{CompletionStyle, SuggestEnv};
use crate::nebula_history::{HistoryScope, NebulaHistory};
use crate::runtime_exec::PaneExecContext;
use crate::ssh_session::PaneConnection;
use pebrel_completions::command_context::ShellSyntax;
use pebrel_completions::semantic::{Context as SemanticContext, Source};

mod connections;
pub(crate) mod metadata;
pub(crate) mod paths;
mod project_scripts;

pub(crate) use suggest_engine::Candidates;

// A directory report must not parse every command log on the event thread.
static HISTORY: OnceLock<Mutex<NebulaHistory>> = OnceLock::new();

fn history() -> &'static Mutex<NebulaHistory> {
    HISTORY.get_or_init(|| Mutex::new(NebulaHistory::load()))
}

fn local_commands(env: &SuggestEnv) -> Option<&'static OnceLock<Vec<String>>> {
    env.is_this_machine().then(crate::display::nebula_commands_handle)
}

#[derive(Clone, Default)]
pub(crate) struct Cancellation(Arc<AtomicBool>);

impl Cancellation {
    pub(crate) fn is_cancelled(&self) -> bool {
        self.0.load(Ordering::Relaxed)
    }

    pub(crate) fn cancel(&self) {
        self.0.store(true, Ordering::Relaxed);
    }
}

/// 来源缓存跟随 pane，具体来源及其适用条件不再由界面决定。
#[derive(Debug, Default)]
pub(crate) struct Session {
    revision: Arc<AtomicU64>,
    git: Arc<crate::git_completion::Cache>,
    scripts: Arc<project_scripts::Cache>,
    connections: Arc<connections::Cache>,
    ssh_dirs: Arc<crate::remote_dirs::PaneCache>,
}

impl Session {
    pub(crate) fn invalidate(&self) {
        // Cancel work captured before the command boundary, including queued
        // requests that have not yet observed any individual source cache.
        self.revision.fetch_add(1, Ordering::Release);
        self.git.invalidate();
        self.scripts.invalidate();
        self.connections.invalidate();
        self.ssh_dirs.invalidate();
    }

    pub(crate) fn cache_ssh_directory(
        &self,
        pane: &PaneConnection,
        dir: String,
        entries: Vec<crate::remote_dirs::RemoteEntry>,
    ) {
        if !pane.scope_closed() && pane.allows_auxiliary_channels() {
            self.ssh_dirs.insert(pane.generation(), dir, entries);
            self.revision.fetch_add(1, Ordering::Release);
        }
    }

    pub(crate) fn cache_key(
        &self,
        cwd: &str,
        env: &SuggestEnv,
        line: &str,
        style: CompletionStyle,
        ssh_generation: Option<u64>,
    ) -> String {
        let generation = suggest_engine::command_generation(local_commands(env));
        let ssh_dirs = ssh_generation.map(|id| (self.ssh_dirs.as_ref(), id));
        let input = Input { cwd, env, line, ssh_dirs };
        let key = suggest_engine::suggestion_key(&input, style, generation);
        let revision = ssh_generation.map(|_| self.revision.load(Ordering::Acquire));
        format!("{key}\0history={}\0ssh={revision:?}", history_revision())
    }

    pub(crate) fn request(
        &self,
        cwd: String,
        env: SuggestEnv,
        line: String,
        style: CompletionStyle,
        execution: Option<&PaneExecContext>,
    ) -> Request {
        let cursor = line.len();
        self.request_at(cwd, env, line, cursor, style, execution)
    }

    pub(crate) fn request_at(
        &self,
        cwd: String,
        env: SuggestEnv,
        line: String,
        cursor: usize,
        style: CompletionStyle,
        execution: Option<&PaneExecContext>,
    ) -> Request {
        self.request_with_syntax(cwd, env, line, cursor, style, execution, None)
    }

    pub(crate) fn request_with_syntax(
        &self,
        cwd: String,
        env: SuggestEnv,
        line: String,
        cursor: usize,
        style: CompletionStyle,
        execution: Option<&PaneExecContext>,
        syntax_override: Option<ShellSyntax>,
    ) -> Request {
        let captured = self.revision.load(Ordering::Acquire);
        let env = if env.is_this_machine()
            && let Some(distro) = execution.and_then(PaneExecContext::wsl_distribution)
        {
            // 执行快照已确认是 WSL 时，尚未刷新的视图标签不能放行宿主文件系统。
            SuggestEnv::Wsl { distro: distro.unwrap_or_default().to_owned() }
        } else {
            env
        };
        let local =
            env.is_this_machine() && execution.is_none_or(|e| e.wsl_distribution().is_none());
        // 方言是输入事实；远端/嵌套 shell 未证明方言时只接受通用字面量。
        let syntax = syntax_override.unwrap_or_else(|| {
            if local {
                execution
                    .and_then(PaneExecContext::shell_program)
                    .map(ShellSyntax::for_program)
                    .unwrap_or_else(|| {
                        ShellSyntax::for_program(&crate::platform::shell::default_shell_id())
                    })
            } else {
                ShellSyntax::Literal
            }
        });
        let semantic = SemanticContext::parse(&line, cursor, syntax).filter(|context| {
            // 无目录通道的嵌套 shell 仍能召回本会话历史；空路径来源不应把历史挡住。
            !matches!(context.source, Source::Paths { .. }) || local || env.can_query_remote_paths()
        });
        // 只有需要本机 Git I/O 的请求才复制启动环境。
        let git = if semantic.as_ref().is_some_and(|c| {
            matches!(
                c.source,
                Source::Remotes
                    | Source::RemoteBranches
                    | Source::PushRefs { .. }
                    | Source::Branches { .. }
                    | Source::Revisions { .. }
                    | Source::RevisionsAndPaths { .. }
                    | Source::Tracking { .. }
            )
        }) {
            metadata::Execution::from_scope(&env, execution)
                .map(|execution| (self.git.clone(), execution))
        } else {
            None
        };
        let scripts = if semantic
            .as_ref()
            .is_some_and(|c| matches!(c.source, Source::ProjectScripts | Source::Workspaces))
        {
            metadata::Execution::from_scope(&env, execution)
                .map(|execution| (self.scripts.clone(), execution))
        } else {
            None
        };
        let connections = connections::Scope::capture(&env, execution)
            .map(|scope| (self.connections.clone(), scope));
        Request {
            revision: self.revision.clone(),
            captured,
            cwd,
            env,
            line,
            cursor,
            style,
            ssh_pane: None,
            ssh_dirs: self.ssh_dirs.clone(),
            git,
            semantic,
            scripts,
            connections,
            syntax,
        }
    }
}

/// 后台只收到当前输入与已确认的执行环境，不借用整个终端状态。
pub(crate) struct Request {
    revision: Arc<AtomicU64>,
    captured: u64,
    cwd: String,
    env: SuggestEnv,
    line: String,
    cursor: usize,
    style: CompletionStyle,
    ssh_pane: Option<PaneConnection>,
    ssh_dirs: Arc<crate::remote_dirs::PaneCache>,
    git: Option<(Arc<crate::git_completion::Cache>, metadata::Execution)>,
    semantic: Option<SemanticContext>,
    scripts: Option<(Arc<project_scripts::Cache>, metadata::Execution)>,
    connections: Option<(Arc<connections::Cache>, connections::Scope)>,
    syntax: ShellSyntax,
}

impl Request {
    /// Paths (including ordinary shell arguments) and metadata share one pane guard.
    pub(crate) fn bind_ssh_pane(
        &mut self,
        destination: &str,
        capture: impl FnOnce() -> Option<PaneConnection>,
    ) -> Option<PaneConnection> {
        let SuggestEnv::Ssh { destination: target } = &self.env else { return None };
        let paths = self.semantic.as_ref().is_none_or(|context| {
            matches!(context.source, Source::Paths { .. } | Source::RevisionsAndPaths { .. })
        });
        if !paths && self.git.is_none() && self.scripts.is_none() {
            return None;
        }
        self.ssh_pane = if target == destination {
            capture().filter(PaneConnection::allows_auxiliary_channels)
        } else {
            None
        };
        if self.ssh_pane.is_none() {
            // Match request_with_syntax for a shell with no directory channel.
            // A pre-parsed path context would otherwise suppress scoped history.
            self.env = SuggestEnv::Shell { scope: self.env.history_scope() };
            self.semantic =
                self.semantic.take().filter(|c| !matches!(c.source, Source::Paths { .. }));
            self.git = None;
            self.scripts = None;
        }
        self.ssh_pane.clone()
    }

    pub(crate) fn calculate(mut self, cancellation: &Cancellation) -> Candidates {
        let cancelled = || {
            cancellation.is_cancelled()
                || self.revision.load(Ordering::Acquire) != self.captured
                || self.ssh_pane.as_ref().is_some_and(PaneConnection::scope_closed)
        };
        let finish = |result| if cancelled() { Candidates::default() } else { result };
        if cancelled() || self.semantic.is_none() && self.cursor != self.line.len() {
            return Candidates::default();
        }
        let pane = self.ssh_pane.as_ref();
        if pane.is_some_and(|pane| !pane.allows_auxiliary_channels()) {
            return Candidates::default();
        }
        let input = Input {
            cwd: &self.cwd,
            env: &self.env,
            line: &self.line,
            ssh_dirs: pane.map(|pane| (self.ssh_dirs.as_ref(), pane.generation())),
        };
        if self.git.as_mut().is_some_and(|(_, execution)| !execution.prepare(pane)) {
            self.git = None;
        }
        if self.scripts.as_mut().is_some_and(|(_, execution)| !execution.prepare(pane)) {
            self.scripts = None;
        }
        let semantic = self.semantic.as_ref().and_then(|context| match context.source {
            Source::Words(_) | Source::Options => Some(context.static_candidates()),
            Source::Remotes
            | Source::RemoteBranches
            | Source::PushRefs { .. }
            | Source::Branches { .. }
            | Source::Revisions { .. }
            | Source::RevisionsAndPaths { .. }
            | Source::Tracking { .. } => self.git.as_ref().and_then(|(cache, execution)| {
                crate::git_completion::complete_available(
                    cache, execution, &self.cwd, context, &cancelled,
                )
                .or_else(|| execution.is_host().then(Vec::new))
            }),
            Source::ProjectScripts | Source::Workspaces => {
                self.scripts.as_ref().and_then(|(cache, execution)| {
                    cache
                        .complete_in(&self.cwd, context, &cancelled, execution)
                        .or_else(|| execution.is_host().then(Vec::new))
                })
            },
            Source::SshHosts { .. } | Source::WslDistributions => {
                self.connections.as_ref().map_or_else(
                    || Some(Vec::new()),
                    |(cache, scope)| cache.complete(&self.cwd, context, scope, &cancelled),
                )
            },
            Source::None | Source::Paths { .. } => Some(Vec::new()),
        });
        if cancelled() {
            return Candidates::default();
        }
        if self.semantic.is_some() && semantic.is_none() {
            return finish(self.scoped_history(&cancelled));
        }
        if let Some(candidates) = semantic {
            let mut candidates: Vec<pebrel_completions::SemanticSuggestion> =
                candidates.into_iter().map(Into::into).collect();
            let mut pending = None;
            if let Some(context) = self.semantic.as_ref().filter(|c| {
                matches!(c.source, Source::Paths { .. } | Source::RevisionsAndPaths { .. })
            }) {
                let (paths, demand) = paths::complete(
                    &input,
                    self.syntax,
                    &crate::directory_history::global(),
                    self.style,
                    Some(context),
                    &cancelled,
                );
                candidates.extend(paths);
                pending = demand;
            }
            // 历史只给仍然有效的语义候选提权，不能复活已删除的分支/脚本。
            if !candidates.is_empty() {
                let recent = history()
                    .lock()
                    .unwrap_or_else(std::sync::PoisonError::into_inner)
                    .hint_with_cancel(&self.env.history_scope(), &self.line, &cancelled)
                    .map(|suffix| format!("{}{suffix}", self.line));
                if let Some(recent) = recent {
                    if let Some(index) = candidates.iter().position(|candidate| {
                        let candidate = &candidate.suggestion;
                        self.line.get(..candidate.span.start).is_some_and(|head| {
                            recent.strip_prefix(head) == Some(candidate.value.as_str())
                        })
                    }) {
                        candidates[..=index].rotate_right(1);
                    }
                }
            }
            if cancelled() {
                return Candidates::default();
            }
            let mut result = suggest_engine::semantic_candidates_at(
                &self.line,
                self.cursor,
                self.style,
                candidates,
            );
            result.pending_remote_dir = pending;
            return finish(result);
        }
        let commands = local_commands(&self.env);
        let result = suggest_engine::calculate(
            &SuggestSources {
                history: HistorySource::Shared(history()),
                directories: &crate::directory_history::global(),
                commands,
                enabled: true,
                style: self.style,
            },
            &input,
            self.syntax,
            &cancelled,
        );
        finish(result)
    }

    fn scoped_history(&self, cancelled: &dyn Fn() -> bool) -> Candidates {
        if self.cursor != self.line.len() {
            return Candidates::default();
        }
        let scope = self.env.history_scope();
        let history = history().lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        let commands = if self.style == CompletionStyle::Popup {
            history
                .search_with_cancel(&scope, &self.line, 8, cancelled)
                .into_iter()
                .map(str::to_owned)
                .collect::<Vec<_>>()
        } else {
            history
                .hint_with_cancel(&scope, &self.line, cancelled)
                .map(|suffix| format!("{}{suffix}", self.line))
                .into_iter()
                .collect()
        };
        drop(history);
        if cancelled() {
            return Candidates::default();
        }
        let candidates = commands
            .into_iter()
            .filter(|line| line.len() <= 4096 && !line.chars().any(char::is_control))
            .map(|value| {
                pebrel_completions::Suggestion {
                    value,
                    span: pebrel_completions::Span::new(0, self.line.len()),
                    ..Default::default()
                }
                .into()
            })
            .collect();
        suggest_engine::semantic_candidates_at(&self.line, self.cursor, self.style, candidates)
    }
}

static HISTORY_REVISION: AtomicU64 = AtomicU64::new(0);

/// Reading the revision never initializes history or performs filesystem I/O.
pub(crate) fn history_revision() -> u64 {
    HISTORY_REVISION.load(Ordering::Acquire)
}

/// Run on a worker. The shared lock orders file removal with concurrent records.
pub(crate) fn clear_command_history() -> Result<(), String> {
    let mut history = history().lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    let result = history.clear_at(&crate::platform::dirs::data_dir());
    // Even a partial clear invalidates every pending query and cached result.
    HISTORY_REVISION.fetch_add(1, Ordering::Release);
    result
}

pub(crate) fn record_command(scope: &HistoryScope, line: &str, cwd: &str) {
    history().lock().unwrap_or_else(std::sync::PoisonError::into_inner).record(scope, line, cwd);
    // Repeating a command changes its rank even when the candidate text is unchanged.
    HISTORY_REVISION.fetch_add(1, Ordering::Release);
}

pub(crate) fn record_directory(cwd: &str) {
    if !cwd.is_empty() {
        // Preserve the local prompt's asynchronous PATH warm-up before first input.
        crate::display::nebula_commands_handle();
        crate::directory_history::global().record(cwd);
    }
}

#[cfg(test)]
pub(crate) fn history_hint_for_test(scope: &HistoryScope, prefix: &str) -> Option<String> {
    history()
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .hint(scope, prefix)
        .map(str::to_owned)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn direct_ssh_metadata_pins_its_owner_and_never_reverts_to_destination_lookup() {
        let session = Session::default();
        let destination = "pane.invalid";
        let request = |line: &str| {
            session.request(
                "/fixture".into(),
                SuggestEnv::Ssh { destination: destination.into() },
                line.into(),
                CompletionStyle::Popup,
                None,
            )
        };
        for line in ["git switch fe", "npm run bu", "npm -w app run bu"] {
            let (owner, pane) = PaneConnection::detached_for_test();
            let mut bound = request(line);
            let guard = bound.bind_ssh_pane(destination, || Some(pane.clone())).unwrap();
            assert!(guard.same_scope(&pane));
            assert!(bound.ssh_pane.as_ref().unwrap().same_scope(&pane));
            assert_eq!(bound.git.is_some(), line.starts_with("git"));
            assert_eq!(bound.scripts.is_some(), line.starts_with("npm"));
            drop(owner);
            assert!(guard.scope_closed());
            let result = bound.calculate(&Cancellation::default());
            assert!(result.completion_items.is_empty() && result.suggestion.is_empty());

            let mut missing = request(line);
            assert!(missing.bind_ssh_pane(destination, || None).is_none());
            assert!(missing.git.is_none() && missing.scripts.is_none());
            let mut mismatch = request(line);
            assert!(mismatch.bind_ssh_pane("other.invalid", || panic!("wrong pane")).is_none());
            assert!(mismatch.git.is_none() && mismatch.scripts.is_none());
        }
        let mut ordinary = request("git sw");
        assert!(ordinary.bind_ssh_pane(destination, || panic!("not metadata")).is_none());
        let context = ordinary.semantic.unwrap();
        assert!(context.static_candidates().iter().any(|item| item.value == "switch"));
    }

    #[test]
    fn ssh_paths_pin_the_pane_even_without_a_metadata_query() {
        let session = Session::default();
        let destination = "path-owner.invalid";
        let env = SuggestEnv::Ssh { destination: destination.into() };
        let request = |line: &str| {
            session.request(
                "/project".into(),
                env.clone(),
                line.into(),
                CompletionStyle::Popup,
                None,
            )
        };
        let key = |generation| {
            session.cache_key("/project", &env, "cat ./fi", CompletionStyle::Popup, generation)
        };
        let (owner, pane) = PaneConnection::detached_for_test();
        let (_other, replacement) = PaneConnection::detached_for_test();
        let generation = Some(pane.generation());
        assert_ne!(key(generation), key(Some(replacement.generation())));
        assert_ne!(key(generation), key(None));
        let before = key(generation);
        session.invalidate();
        assert_ne!(key(generation), before);

        for line in ["cat ./fi", "unknown-command ./fi", "git checkout -- fi"] {
            let mut missing = request(line);
            assert!(missing.bind_ssh_pane(destination, || None).is_none());
            assert!(!missing.env.can_query_remote_paths());
            assert_eq!(missing.env.history_scope(), env.history_scope());
            let mut mismatch = request(line);
            assert!(mismatch.bind_ssh_pane("other.invalid", || panic!("wrong pane")).is_none());
            assert!(!mismatch.env.can_query_remote_paths());
        }
        let mut bound = request("cat ./fi");
        let guard = bound.bind_ssh_pane(destination, || Some(pane.clone())).unwrap();
        assert!(guard.same_scope(&pane));
        drop(owner);
        session.cache_ssh_directory(&pane, "/project".into(), Vec::new());
        assert_eq!(session.ssh_dirs.lookup(pane.generation(), "/project"), None);
        let result = bound.calculate(&Cancellation::default());
        assert!(result.pending_remote_dir.is_none() && result.completion_items.is_empty());
    }

    #[test]
    fn directory_reports_leave_command_history_unloaded_until_first_use() {
        const CHILD: &str = "PEBREL_TEST_DIRECTORY_HISTORY_LAZY";
        if std::env::var_os(CHILD).is_none() {
            let directory = tempfile::tempdir().unwrap();
            let output = std::process::Command::new(std::env::current_exe().unwrap())
                .arg("directory_reports_leave_command_history_unloaded_until_first_use")
                .env(CHILD, directory.path())
                .env("PEBREL_CONFIG_DIR", directory.path())
                .env("PATH", directory.path())
                .output()
                .unwrap();
            assert!(output.status.success(), "{}", String::from_utf8_lossy(&output.stdout));
            return;
        }

        let directory = crate::platform::dirs::data_dir();
        assert_eq!(std::env::var_os(CHILD).as_deref(), Some(directory.as_os_str()));
        assert!(!directory.join(crate::nebula_history::LOCAL_HISTORY_FILE).exists());
        std::fs::write(
            directory.join(crate::nebula_history::LOCAL_HISTORY_FILE),
            "{\"cmd\":\"echo sample\"}\n",
        )
        .unwrap();
        record_directory(directory.to_str().unwrap());
        assert!(HISTORY.get().is_none());
        assert_eq!(history_hint_for_test(&HistoryScope::Local, "echo ").as_deref(), Some("sample"));
        crate::directory_history::shutdown();
    }

    #[test]
    fn foreign_completion_uses_guest_commands_without_a_local_catalog() {
        for env in [
            SuggestEnv::Wsl { distro: "Debian".into() },
            SuggestEnv::Ssh { destination: "example.invalid".into() },
            SuggestEnv::Shell { scope: HistoryScope::Ssh("shell.invalid".into()) },
        ] {
            assert!(local_commands(&env).is_none());
            let session = Session::default();
            let result = session
                .request(String::new(), env, "systemc".into(), CompletionStyle::Popup, None)
                .calculate(&Cancellation::default());
            assert!(result.completion_items.iter().any(|item| item.insert == "tl"));
        }
    }

    #[test]
    #[ignore = "requires an owned WSL distribution and an isolated SSH config fixture"]
    fn wsl_ssh_completion_reads_the_captured_guest_config() {
        assert_eq!(crate::platform::Platform::current(), crate::platform::Platform::Windows);
        let distro = std::env::var("PEBREL_WSL_SSH_QA_DISTRO").unwrap();
        let user = std::env::var("PEBREL_WSL_SSH_QA_USER").unwrap();
        let config = std::env::var("PEBREL_WSL_SSH_QA_CONFIG").unwrap();
        assert!(config.starts_with('/') && !config.contains('\''));
        let execution = PaneExecContext::from_pty_options(&pebrel_terminal::tty::Options {
            shell: Some(pebrel_terminal::tty::Shell::new(
                "wsl.exe".into(),
                vec!["-d".into(), distro.clone(), "-u".into(), user],
            )),
            ..Default::default()
        });
        let session = Session::default();
        let env = SuggestEnv::Wsl { distro };
        let query = |line: &str, style, cancellation: &Cancellation| {
            session
                .request_with_syntax(
                    "/".into(),
                    env.clone(),
                    line.into(),
                    line.len(),
                    style,
                    Some(&execution),
                    Some(ShellSyntax::Posix),
                )
                .calculate(cancellation)
        };
        let line = format!("ssh -F '{config}' me@pebrel-qa-pr");
        for style in [CompletionStyle::Inline, CompletionStyle::Popup, CompletionStyle::Hybrid] {
            let result = query(&line, style, &Cancellation::default());
            if style == CompletionStyle::Popup {
                assert_eq!(result.completion_items.len(), 1);
                assert_eq!(result.completion_items[0].insert, "oduction");
            } else {
                assert_eq!(result.suggestion, "oduction");
            }
        }
        let jump = format!("ssh -F '{config}' -J me@pebrel-qa-pr");
        assert_eq!(
            query(&jump, CompletionStyle::Popup, &Cancellation::default()).completion_items[0]
                .insert,
            "oduction"
        );
        assert!(
            query("ssh -F none pebrel-qa-", CompletionStyle::Popup, &Cancellation::default())
                .completion_items
                .is_empty()
        );
        session.invalidate();
        let cancelled = Cancellation::default();
        cancelled.cancel();
        assert!(query(&line, CompletionStyle::Popup, &cancelled).completion_items.is_empty());
    }

    #[test]
    fn unavailable_ssh_directory_preserves_scoped_history_without_a_fetch() {
        let session = Session::default();
        let destination = "history-without-a-channel.invalid";
        let env = SuggestEnv::Ssh { destination: destination.into() };
        record_command(&env.history_scope(), "cat readme", "/guest");
        let (owner, old) = PaneConnection::detached_for_test();
        drop(owner);
        for style in [CompletionStyle::Inline, CompletionStyle::Popup, CompletionStyle::Hybrid] {
            for missing in [None, Some(old.clone())] {
                let mut request =
                    session.request("/guest".into(), env.clone(), "cat re".into(), style, None);
                assert!(matches!(
                    request.semantic.as_ref().map(|c| &c.source),
                    Some(Source::Paths { .. })
                ));
                assert!(request.bind_ssh_pane(destination, || missing).is_none());
                assert!(request.semantic.is_none());
                let result = request.calculate(&Cancellation::default());
                assert!(result.pending_remote_dir.is_none());
                if style == CompletionStyle::Popup {
                    assert_eq!(result.completion_items[0].insert, "adme");
                } else {
                    assert_eq!(result.suggestion, "adme");
                }
            }
        }
    }

    #[test]
    fn unavailable_foreign_metadata_keeps_scoped_history_without_host_fallback() {
        let session = Session::default();
        for env in [
            SuggestEnv::Shell { scope: HistoryScope::Ssh("completion-nested-history-qa".into()) },
            SuggestEnv::Ssh { destination: "completion-unavailable-history-qa.invalid".into() },
        ] {
            record_command(&env.history_scope(), "git switch guest-history-only", "/guest");
            record_command(&env.history_scope(), "npm run guest-history-task", "/guest");
            for style in [CompletionStyle::Inline, CompletionStyle::Popup, CompletionStyle::Hybrid]
            {
                for (line, suffix) in
                    [("git switch guest-h", "istory-only"), ("npm run guest-h", "istory-task")]
                {
                    let result = session
                        .request("/guest".into(), env.clone(), line.into(), style, None)
                        .calculate(&Cancellation::default());
                    if style == CompletionStyle::Popup {
                        assert_eq!(result.completion_items[0].insert, suffix);
                    } else {
                        assert_eq!(result.suggestion, suffix);
                    }
                    assert!(result.pending_remote_dir.is_none());
                }
            }
        }
    }

    #[test]
    fn network_completion_reads_configured_remotes_and_refspecs_without_network_access() {
        use crate::git_completion::tests::{git, repository};
        let repository = repository();
        git(
            repository.path(),
            &["remote", "add", "origin", "https://example.invalid/not-contacted"],
        );
        git(
            repository.path(),
            &["config", "remote.push-only.url", "https://example.invalid/not-contacted"],
        );
        git(repository.path(), &["update-ref", "refs/remotes/origin/topic", "HEAD"]);
        git(repository.path(), &["update-ref", "refs/remotes/origin/excluded", "HEAD"]);
        git(repository.path(), &["config", "--add", "remote.origin.fetch", "^refs/heads/excluded"]);
        let execution = PaneExecContext::from_pty_options(&pebrel_terminal::tty::Options {
            working_directory: Some(repository.path().to_owned()),
            shell: Some(pebrel_terminal::tty::Shell::new("sh".into(), vec![])),
            ..Default::default()
        });
        let session = Session::default();
        let edits = |line: &str| {
            session
                .request(
                    repository.path().to_str().unwrap().into(),
                    SuggestEnv::Local,
                    line.into(),
                    CompletionStyle::Popup,
                    Some(&execution),
                )
                .calculate(&Cancellation::default())
                .completion_items
        };
        assert_eq!(edits("git push pu")[0].insert, "sh-only");
        assert_eq!(edits("git fetch origin to")[0].insert, "pic");
        assert!(edits("git pull origin ex").is_empty());
        assert_eq!(edits("git push origin main:to")[0].insert, "pic");
        assert!(edits("git fetch missing to").is_empty());
        assert_eq!(
            crate::git_completion::tests::git_output(
                repository.path(),
                &["branch", "--show-current"]
            )
            .trim(),
            "main"
        );
    }

    #[test]
    fn editor_cursor_requests_replace_only_the_active_token_and_keep_following_options() {
        use crate::git_completion::tests::repository;
        let repository = repository();
        let execution = PaneExecContext::from_pty_options(&pebrel_terminal::tty::Options {
            working_directory: Some(repository.path().to_owned()),
            shell: Some(pebrel_terminal::tty::Shell::new("pwsh".into(), vec![])),
            ..Default::default()
        });
        let session = Session::default();
        let line = "git switch \"feature/中-old\" --quiet";
        let cursor = "git switch \"feature/中".len();
        let result = session
            .request_at(
                repository.path().to_str().unwrap().into(),
                SuggestEnv::Local,
                line.into(),
                cursor,
                CompletionStyle::Popup,
                Some(&execution),
            )
            .calculate(&Cancellation::default());
        let item = result.completion_items.iter().find(|item| item.insert.contains("文")).unwrap();
        assert!(item.replace_after_chars > 0);
        let head: String = line[..cursor]
            .chars()
            .take(line[..cursor].chars().count() - item.replace_chars)
            .collect();
        let tail: String = line[cursor..].chars().skip(item.replace_after_chars).collect();
        assert_eq!(format!("{head}{}{tail}", item.insert), "git switch \"feature/中文\" --quiet");
    }

    #[test]
    fn connection_completion_uses_config_includes_and_never_leaks_host_data() {
        let root = tempfile::tempdir().unwrap();
        let included = root.path().join("included.conf");
        std::fs::write(&included, "Host completion-prod completion-stage\nHost * !excluded bad?\n")
            .unwrap();
        std::fs::write(
            root.path().join("config"),
            format!("Include \"{}\"\n", included.to_string_lossy().replace('\\', "/")),
        )
        .unwrap();
        std::fs::write(root.path().join("identity.pem"), b"fixture").unwrap();
        let session = Session::default();
        let query = |env, line: &str, style| {
            session
                .request(root.path().to_string_lossy().into(), env, line.into(), style, None)
                .calculate(&Cancellation::default())
        };
        for style in [CompletionStyle::Inline, CompletionStyle::Popup, CompletionStyle::Hybrid] {
            let r = query(SuggestEnv::Local, "ssh -F config me@completion-pr", style);
            if style == CompletionStyle::Popup {
                assert_eq!(r.completion_items[0].insert, "od");
            } else {
                assert_eq!(r.suggestion, "od");
            }
        }
        for (program, expected) in
            [("sh", "-iidentity.pem"), ("pwsh", "'-iidentity.pem'"), ("cmd", "-iidentity.pem")]
        {
            let execution = PaneExecContext::from_pty_options(&pebrel_terminal::tty::Options {
                shell: Some(pebrel_terminal::tty::Shell::new(program.into(), vec![])),
                ..Default::default()
            });
            let line = "ssh -F config -iidentity";
            for style in [CompletionStyle::Inline, CompletionStyle::Popup, CompletionStyle::Hybrid]
            {
                let result = session
                    .request(
                        root.path().to_string_lossy().into(),
                        SuggestEnv::Local,
                        line.into(),
                        style,
                        Some(&execution),
                    )
                    .calculate(&Cancellation::default());
                let edit = if style == CompletionStyle::Popup {
                    &result.completion_items[0]
                } else {
                    result.suggestion_edit.as_ref().unwrap()
                };
                let accepted: String = line
                    .chars()
                    .take(line.chars().count() - edit.replace_chars)
                    .chain(edit.insert.chars())
                    .collect();
                assert_eq!(accepted, format!("ssh -F config {expected}"), "{program} {style:?}");
            }
        }
        assert!(
            query(SuggestEnv::Local, "ssh -F none completion-", CompletionStyle::Popup)
                .completion_items
                .is_empty()
        );
        std::fs::write(&included, "Host completion-new\n").unwrap();
        session.invalidate();
        assert_eq!(
            query(SuggestEnv::Local, "ssh -F config completion-", CompletionStyle::Popup)
                .completion_items[0]
                .insert,
            "new"
        );
        for env in [
            SuggestEnv::Wsl { distro: "source-isolation".into() },
            SuggestEnv::Ssh { destination: "source-isolation.invalid".into() },
        ] {
            assert!(
                query(env.clone(), "ssh -F config completion-", CompletionStyle::Popup)
                    .completion_items
                    .is_empty()
            );
            assert!(
                query(env.clone(), "wsl -d ", CompletionStyle::Popup).completion_items.is_empty()
            );
            crate::remote_dirs::finish_fetch(
                &env,
                "/project",
                Some(vec![crate::remote_dirs::RemoteEntry {
                    name: "file.txt".into(),
                    is_dir: false,
                }]),
            );
            let r = session
                .request("/project".into(), env, "ls -al fi".into(), CompletionStyle::Popup, None)
                .calculate(&Cancellation::default());
            assert_eq!(r.completion_items[0].insert, "le.txt");
        }
        let names = crate::platform::shell::registered_wsl_distros(&|| false);
        let r = query(SuggestEnv::Local, "wsl -d ", CompletionStyle::Popup);
        assert_eq!(r.completion_items.len(), names.len());
        let execution = PaneExecContext::from_pty_options(&pebrel_terminal::tty::Options {
            shell: Some(pebrel_terminal::tty::Shell::new(
                "wsl.exe".into(),
                vec!["-d".into(), "source-isolation".into()],
            )),
            ..Default::default()
        });
        let result = session
            .request(
                root.path().to_string_lossy().into(),
                SuggestEnv::Local,
                "cat identity".into(),
                CompletionStyle::Popup,
                Some(&execution),
            )
            .calculate(&Cancellation::default());
        assert!(result.completion_items.is_empty(), "stale local labels must not read host paths");
    }

    #[test]
    fn nested_directory_completion_stays_inside_the_typed_parent() {
        let root = tempfile::tempdir().unwrap();
        for name in ["lingting/lingting-agent", "lingting/lingting-boot", "licenseManagerShellext"]
        {
            std::fs::create_dir_all(root.path().join(name)).unwrap();
        }
        let session = Session::default();
        for style in [CompletionStyle::Inline, CompletionStyle::Popup, CompletionStyle::Hybrid] {
            for (line, expected) in
                [("cd lin", "cd lingting/"), ("cd lingting/li", "cd lingting/lingting-agent/")]
            {
                let result = session
                    .request_with_syntax(
                        root.path().to_string_lossy().into_owned(),
                        SuggestEnv::Local,
                        line.into(),
                        line.len(),
                        style,
                        None,
                        Some(ShellSyntax::Posix),
                    )
                    .calculate(&Cancellation::default());
                let item = if style == CompletionStyle::Popup {
                    &result.completion_items[0]
                } else {
                    result.suggestion_edit.as_ref().unwrap()
                };
                let accepted: String = line
                    .chars()
                    .take(line.chars().count() - item.replace_chars)
                    .chain(item.insert.chars())
                    .collect();
                assert_eq!(accepted, expected, "{style:?}: {line}");
            }
        }
    }

    #[test]
    fn path_completion_preserves_quotes_utf8_types_and_directory_roles_in_all_modes() {
        use crate::display::NebulaCompletionKind;
        use pebrel_completions::command_context::CommandContext;
        let directory = tempfile::tempdir().unwrap();
        for name in ["repo 中文", "'quote", "quote", "a...b", "~"] {
            std::fs::create_dir(directory.path().join(name)).unwrap();
            std::fs::write(directory.path().join(name).join("child file.txt"), b"").unwrap();
        }
        std::fs::write(directory.path().join("repo other.txt"), b"").unwrap();
        let session = Session::default();
        for (program, syntax) in [
            ("sh", ShellSyntax::Posix),
            ("pwsh", ShellSyntax::PowerShell),
            ("cmd", ShellSyntax::Cmd),
        ] {
            let execution = PaneExecContext::from_pty_options(&pebrel_terminal::tty::Options {
                shell: Some(pebrel_terminal::tty::Shell::new(program.into(), vec![])),
                ..Default::default()
            });
            for style in [CompletionStyle::Inline, CompletionStyle::Popup, CompletionStyle::Hybrid]
            {
                for line in [
                    "git -C repo",
                    "git -C \"repo\"",
                    "cat \"repo 中文/ch",
                    "cat 'a...b/ch",
                    "cat \"'quote/ch",
                    "cat '~/ch",
                ] {
                    if syntax == ShellSyntax::Cmd && line.contains('\'') {
                        continue;
                    }
                    let result = session
                        .request(
                            directory.path().to_str().unwrap().into(),
                            SuggestEnv::Local,
                            line.into(),
                            style,
                            Some(&execution),
                        )
                        .calculate(&Cancellation::default());
                    let item = if style == CompletionStyle::Popup {
                        assert_eq!(result.completion_items.len(), 1, "{program}: {line}");
                        &result.completion_items[0]
                    } else {
                        result.suggestion_edit.as_ref().expect(line)
                    };
                    let accepted: String = line
                        .chars()
                        .take(line.chars().count() - item.replace_chars)
                        .chain(item.insert.chars())
                        .collect();
                    let decoded = CommandContext::parse(&accepted, accepted.len(), syntax).unwrap();
                    let target = directory.path().join(decoded.prefix());
                    assert!(target.exists(), "{program}: {accepted}");
                    assert_eq!(
                        item.kind,
                        if target.is_dir() {
                            NebulaCompletionKind::Dir
                        } else {
                            NebulaCompletionKind::File
                        }
                    );
                }
            }
        }
        let line = "git -C \"repo 中文\" checkout -- child";
        let result = session
            .request(
                directory.path().to_str().unwrap().into(),
                SuggestEnv::Local,
                line.into(),
                CompletionStyle::Popup,
                None,
            )
            .calculate(&Cancellation::default());
        assert_eq!(result.completion_items.len(), 1);
        assert_eq!(result.completion_items[0].kind, NebulaCompletionKind::File);
    }

    #[test]
    fn checkout_completion_combines_branches_and_paths_and_scopes_remote_demand() {
        use crate::display::NebulaCompletionKind;
        let repository = crate::git_completion::tests::repository();
        std::fs::write(repository.path().join("feature-file.txt"), b"").unwrap();
        let execution = PaneExecContext::from_pty_options(&pebrel_terminal::tty::Options {
            working_directory: Some(repository.path().to_owned()),
            ..Default::default()
        });
        let session = Session::default();
        let result = session
            .request(
                repository.path().to_str().unwrap().into(),
                SuggestEnv::Local,
                "git checkout fe".into(),
                CompletionStyle::Popup,
                Some(&execution),
            )
            .calculate(&Cancellation::default());
        assert_eq!(result.completion_items[0].kind, NebulaCompletionKind::Command);
        assert!(result.completion_items.iter().any(|item| item.kind == NebulaCompletionKind::File));
        let env = SuggestEnv::Ssh { destination: "path-context-test.invalid".into() };
        let query = || {
            session
                .request(
                    "/project".into(),
                    env.clone(),
                    "git -C sub checkout -- fi".into(),
                    CompletionStyle::Popup,
                    None,
                )
                .calculate(&Cancellation::default())
        };
        let result = query();
        assert_eq!(result.pending_remote_dir.as_deref(), Some("/project/sub"));
        crate::remote_dirs::finish_fetch(
            &env,
            "/project/sub",
            Some(vec![crate::remote_dirs::RemoteEntry { name: "file.txt".into(), is_dir: false }]),
        );
        assert_eq!(query().completion_items[0].insert, "le.txt");
    }

    #[test]
    fn explicit_tracking_requests_keep_edits_scoped_and_do_not_execute() {
        use crate::git_completion::tests::{git, git_output, repository};
        let repository = repository();
        let cwd = repository.path().to_str().unwrap();
        git(repository.path(), &["remote", "add", "origin", "https://example.invalid/tracking"]);
        git(repository.path(), &["update-ref", "refs/remotes/origin/topic", "HEAD"]);
        let session = Session::default();
        for program in ["sh", "pwsh", "cmd"] {
            let execution = PaneExecContext::from_pty_options(&pebrel_terminal::tty::Options {
                working_directory: Some(repository.path().to_owned()),
                shell: Some(pebrel_terminal::tty::Shell::new(program.into(), vec![])),
                ..Default::default()
            });
            for style in [CompletionStyle::Inline, CompletionStyle::Popup, CompletionStyle::Hybrid]
            {
                for (line, expected) in [
                    ("git switch --track origin/to", "git switch --track origin/topic"),
                    ("git checkout -t \"origin/to\"", "git checkout -t \"origin/topic\""),
                    ("git switch --no-track origin/to", "git switch --no-track origin/topic"),
                    ("git switch --track=inh", "git switch --track=inherit"),
                ] {
                    let result = session
                        .request(
                            cwd.into(),
                            SuggestEnv::Local,
                            line.into(),
                            style,
                            Some(&execution),
                        )
                        .calculate(&Cancellation::default());
                    let edit = if style == CompletionStyle::Popup {
                        assert_eq!(result.completion_items.len(), 1, "{program}: {line}");
                        &result.completion_items[0]
                    } else {
                        result.suggestion_edit.as_ref().expect(line)
                    };
                    let accepted: String = line
                        .chars()
                        .take(line.chars().count() - edit.replace_chars)
                        .chain(edit.insert.chars())
                        .collect();
                    assert_eq!(accepted, expected, "{program} {style:?}");
                }
            }
            for env in [
                SuggestEnv::Wsl { distro: "tracking-isolation".into() },
                SuggestEnv::Ssh { destination: "tracking-isolation.invalid".into() },
                SuggestEnv::Shell { scope: HistoryScope::Ssh("tracking-nested.invalid".into()) },
            ] {
                let result = session
                    .request(
                        cwd.into(),
                        env,
                        "git switch --track origin/to".into(),
                        CompletionStyle::Popup,
                        Some(&execution),
                    )
                    .calculate(&Cancellation::default());
                assert!(result.completion_items.is_empty());
                assert!(result.pending_remote_dir.is_none());
            }
        }
        // 所有模式的请求只产生编辑；此处尚未显式提交命令，仓库应保持原状。
        assert_eq!(git_output(repository.path(), &["branch", "--show-current"]).trim(), "main");
        assert!(git_output(repository.path(), &["for-each-ref", "refs/heads/topic"]).is_empty());
    }

    #[test]
    fn invalidated_queued_request_cannot_query_or_return_a_replacement_project() {
        let directory = tempfile::tempdir().unwrap();
        let cwd = directory.path().to_str().unwrap();
        std::fs::write(
            directory.path().join("package.json"),
            r#"{"scripts":{"queued-task":"echo fixture"}}"#,
        )
        .unwrap();
        let session = Session::default();
        let other = Session::default();
        let request = |session: &Session| {
            session.request(
                cwd.into(),
                SuggestEnv::Local,
                "npm run queued-".into(),
                CompletionStyle::Popup,
                None,
            )
        };
        let old = request(&session);
        let independent = request(&other);
        session.invalidate();
        let token = Cancellation::default();
        let result = old.calculate(&token);
        assert!(result.completion_items.is_empty());
        assert!(result.suggestion.is_empty());
        assert!(result.pending_remote_dir.is_none());
        assert!(!token.is_cancelled());
        assert_eq!(independent.calculate(&token).completion_items[0].insert, "task");
        assert_eq!(request(&session).calculate(&token).completion_items[0].insert, "task");
    }

    #[test]
    fn completion_requests_work_without_a_view_and_keep_repository_invalidation() {
        let repository = crate::git_completion::tests::repository();
        let cwd = repository.path().to_str().unwrap();
        let execution = PaneExecContext::from_pty_options(&pebrel_terminal::tty::Options {
            working_directory: Some(repository.path().to_owned()),
            ..Default::default()
        });
        let session = Session::default();
        let query = |line: &str, cancellation: &Cancellation| {
            session
                .request(
                    cwd.into(),
                    SuggestEnv::Local,
                    line.into(),
                    CompletionStyle::Popup,
                    Some(&execution),
                )
                .calculate(cancellation)
        };
        let active = Cancellation::default();
        assert_eq!(query("git switch feature/", &active).completion_items.len(), 2);
        crate::git_completion::tests::git(repository.path(), &["branch", "feature/beta"]);
        // Slow native Git must not make this invalidation assertion depend on the cache TTL.
        crate::git_completion::tests::retain_snapshot_for_test(&session.git);
        assert_eq!(query("git switch feature/", &active).completion_items.len(), 2);
        session.invalidate();
        assert_eq!(query("git switch feature/", &active).completion_items.len(), 3);

        let cancelled = Cancellation::default();
        cancelled.cancel();
        let result = query("git switch feature/", &cancelled);
        assert!(result.completion_items.is_empty());
        assert!(result.suggestion.is_empty());
        assert!(result.pending_remote_dir.is_none());
        assert_eq!(query("git switch feature/", &active).completion_items.len(), 3);
    }

    #[test]
    fn completion_request_routes_foreign_filesystems_without_host_candidates() {
        let directory = tempfile::tempdir().unwrap();
        std::fs::write(directory.path().join("request-only.txt"), b"").unwrap();
        let cwd = directory.path().to_str().unwrap();
        let session = Session::default();
        let query = |env| {
            session
                .request(cwd.into(), env, "cat request-only".into(), CompletionStyle::Popup, None)
                .calculate(&Cancellation::default())
        };
        assert!(query(SuggestEnv::Local).completion_items.iter().any(|item| item.insert == ".txt"));
        for env in [
            SuggestEnv::Wsl { distro: "completion-request-test".into() },
            SuggestEnv::Ssh { destination: "completion-request-test.invalid".into() },
            SuggestEnv::Shell {
                scope: HistoryScope::Ssh("nested-completion-request.invalid".into()),
            },
        ] {
            assert!(query(env).completion_items.is_empty());
        }
    }

    #[test]
    fn semantic_requests_share_modes_and_never_read_a_foreign_project() {
        let directory = tempfile::tempdir().unwrap();
        std::fs::write(
            directory.path().join("package.json"),
            r#"{"scripts":{"build:中文":"echo ok"}}"#,
        )
        .unwrap();
        let session = Session::default();
        let query = |env, line: &str, style| {
            session
                .request(directory.path().to_str().unwrap().into(), env, line.into(), style, None)
                .calculate(&Cancellation::default())
        };
        for style in [CompletionStyle::Inline, CompletionStyle::Popup, CompletionStyle::Hybrid] {
            for (line, insert) in
                [("npm run build:中", "文"), ("git sw", "itch"), ("git rebase --empty=k", "eep")]
            {
                let result = query(SuggestEnv::Local, line, style);
                if style == CompletionStyle::Popup {
                    assert_eq!(result.completion_items[0].insert, insert);
                } else {
                    assert_eq!(result.suggestion, insert);
                }
            }
        }
        for env in [
            SuggestEnv::Wsl { distro: "semantic-isolation".into() },
            SuggestEnv::Ssh { destination: "semantic-isolation.invalid".into() },
            SuggestEnv::Shell { scope: HistoryScope::Ssh("nested-semantic.invalid".into()) },
        ] {
            assert!(
                query(env.clone(), "npm run bu", CompletionStyle::Popup)
                    .completion_items
                    .is_empty()
            );
            assert_eq!(
                query(env, "git sw", CompletionStyle::Popup).completion_items[0].insert,
                "itch"
            );
        }
        assert!(
            query(SuggestEnv::Local, "git switch -c ", CompletionStyle::Popup)
                .completion_items
                .is_empty()
        );
    }

    #[test]
    fn editor_file_history_only_ranks_candidates_in_the_current_directory() {
        use crate::remote_dirs::RemoteEntry;

        let root = tempfile::tempdir().unwrap();
        let first = root.path().join("first");
        let second = root.path().join("second");
        let empty = root.path().join("empty");
        for path in [&first, &second, &empty] {
            std::fs::create_dir(path).unwrap();
        }
        for name in ["issue845-a.txt", "issue845-z.txt"] {
            std::fs::write(first.join(name), b"").unwrap();
        }
        std::fs::write(second.join("issue845-b.txt"), b"").unwrap();
        let session = Session::default();
        for env in [
            SuggestEnv::Local,
            SuggestEnv::Wsl { distro: "editor-cwd-845".into() },
            SuggestEnv::Ssh { destination: "editor-cwd-845.invalid".into() },
        ] {
            let cwds = if env.is_this_machine() {
                [&first, &second, &empty].map(|path| path.to_string_lossy().into_owned())
            } else {
                let cwds = ["/editor-first", "/editor-second", "/editor-empty"].map(str::to_owned);
                for (cwd, names) in cwds.iter().zip([
                    vec!["issue845-a.txt", "issue845-z.txt"],
                    vec!["issue845-b.txt"],
                    vec![],
                ]) {
                    crate::remote_dirs::finish_fetch(
                        &env,
                        cwd,
                        Some(
                            names
                                .into_iter()
                                .map(|name| RemoteEntry { name: name.into(), is_dir: false })
                                .collect(),
                        ),
                    );
                }
                cwds
            };
            for command in ["nvim", "code", "cat"] {
                let line = format!("{command} ");
                record_command(&env.history_scope(), &format!("{line}issue845-z.txt"), &cwds[0]);
                for style in
                    [CompletionStyle::Inline, CompletionStyle::Popup, CompletionStyle::Hybrid]
                {
                    for (cwd, expected) in cwds.iter().zip([
                        vec!["issue845-z.txt", "issue845-a.txt"],
                        vec!["issue845-b.txt"],
                        vec![],
                    ]) {
                        let result = session
                            .request_with_syntax(
                                cwd.clone(),
                                env.clone(),
                                line.clone(),
                                line.len(),
                                style,
                                None,
                                Some(ShellSyntax::Posix),
                            )
                            .calculate(&Cancellation::default());
                        if style == CompletionStyle::Popup {
                            assert_eq!(
                                result
                                    .completion_items
                                    .iter()
                                    .map(|item| item.insert.as_str())
                                    .collect::<Vec<_>>(),
                                expected,
                                "{env:?}: {line} in {cwd}"
                            );
                        } else {
                            assert_eq!(
                                result.suggestion,
                                expected.first().copied().unwrap_or_default(),
                                "{env:?}: {line} in {cwd}"
                            );
                        }
                        assert!(result.pending_remote_dir.is_none());
                    }
                }
                if !env.is_this_machine() {
                    let result = session
                        .request(
                            "/editor-pending".into(),
                            env.clone(),
                            line,
                            CompletionStyle::Inline,
                            None,
                        )
                        .calculate(&Cancellation::default());
                    assert_eq!(result.pending_remote_dir.as_deref(), Some("/editor-pending"));
                    assert!(
                        result.suggestion.is_empty(),
                        "pending directories cannot fall back to stale history"
                    );
                }
            }
        }
    }

    #[test]
    fn semantic_history_only_promotes_candidates_in_the_current_project() {
        let directory = tempfile::tempdir().unwrap();
        let cwd = directory.path().to_str().unwrap();
        let manifest = directory.path().join("package.json");
        std::fs::write(
            &manifest,
            r#"{"scripts":{"semantic-rank-a":"echo a","semantic-rank-z":"echo z"}}"#,
        )
        .unwrap();
        let session = Session::default();
        record_command(&HistoryScope::Local, "npm run semantic-rank-z", cwd);
        let query = || {
            session
                .request(
                    cwd.into(),
                    SuggestEnv::Local,
                    "npm run semantic-rank-".into(),
                    CompletionStyle::Popup,
                    None,
                )
                .calculate(&Cancellation::default())
        };
        assert_eq!(query().completion_items[0].insert, "z");
        std::fs::write(&manifest, r#"{"scripts":{"semantic-rank-a":"echo a"}}"#).unwrap();
        session.invalidate();
        let result = query();
        assert_eq!(result.completion_items.len(), 1);
        assert_eq!(result.completion_items[0].insert, "a");
    }
}
