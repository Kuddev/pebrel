//! 非 TTY 的 pane 进程执行。
//!
//! `pane.run` 仍然把命令送进现有交互 shell；这里刻意走独立 child，确保
//! stdout/stderr 可以分开捕获，也不会改变 shell history、cwd 或环境。公开参数是
//! argv 而不是命令行字符串，因此不存在一层隐式 shell 展开。

use std::collections::HashMap;
use std::io::{self, Read};
use std::path::{Path, PathBuf};
use std::process::{Command, ExitStatus, Stdio};
use std::sync::Arc;
use std::time::{Duration, Instant};

use serde::Serialize;
use serde_json::{Value, json};

use crate::platform::process::{ProcessGroup, configure_process_group};
use crate::runtime_api::{ApiError, RuntimeCommand, RuntimeDispatch};

#[derive(Clone, Debug)]
enum ExecLocation {
    Host,
    Wsl { distro: Option<String>, user: Option<String> },
}

/// 创建 pane 时冻结的、可由独立 child 安全复用的上下文。
///
/// 环境语义是“继承 Nebula 宿主进程，再叠加 PTY 创建时的 overrides”。运行中
/// shell 里的 `export` / `$env:` 不会反向流回父进程，因此不能假装能继承它们。
#[derive(Clone, Debug)]
pub(crate) struct PaneExecContext {
    location: ExecLocation,
    shell_program: Option<String>,
    env: HashMap<String, String>,
    fallback_cwd: Option<PathBuf>,
}

impl PaneExecContext {
    pub(crate) fn for_git(mut self) -> Self {
        // 手机没有凭据交互通道；保留宿主 SSH/credential 配置，但不弹出凭据窗口。
        let vars = [
            ("GIT_TERMINAL_PROMPT", "0"),
            ("GCM_INTERACTIVE", "never"),
            ("SSH_ASKPASS_REQUIRE", "never"),
        ];
        if matches!(self.location, ExecLocation::Wsl { .. }) {
            let mut forwarded = self
                .env
                .get("WSLENV")
                .cloned()
                .or_else(|| std::env::var("WSLENV").ok())
                .unwrap_or_default();
            for (key, _) in vars {
                if !forwarded.split(':').any(|entry| entry.split('/').next() == Some(key)) {
                    if !forwarded.is_empty() {
                        forwarded.push(':');
                    }
                    forwarded.push_str(key);
                    forwarded.push_str("/u");
                }
            }
            self.env.insert("WSLENV".into(), forwarded);
        }
        self.env.extend(vars.map(|(key, value)| (key.into(), value.into())));
        self
    }

    pub(crate) fn shell_program(&self) -> Option<&str> {
        self.shell_program.as_deref()
    }
    /// Distinguish a host process from WSL, including its default distribution.
    pub(crate) fn wsl_distribution(&self) -> Option<Option<&str>> {
        match &self.location {
            ExecLocation::Host => None,
            ExecLocation::Wsl { distro, .. } => Some(distro.as_deref()),
        }
    }

    pub(crate) fn for_wsl_distribution(&self, name: &str) -> Option<Self> {
        let mut context = self.clone();
        let ExecLocation::Wsl { distro, .. } = &mut context.location else { return None };
        if distro.as_deref().is_some_and(|old| old != name) {
            return None;
        }
        *distro = Some(name.to_owned());
        Some(context)
    }

    pub(crate) fn wsl_user(&self) -> Option<&str> {
        match &self.location {
            ExecLocation::Host => None,
            ExecLocation::Wsl { user, .. } => user.as_deref(),
        }
    }

    pub(crate) fn process_instance(&self) -> Option<&str> {
        self.env
            .get(crate::agent_env::PROCESS_ENV)
            .map(String::as_str)
            .filter(|value| !value.is_empty())
    }

    /// Only the probe's copy follows the PTY's original GUI across reattachment.
    pub(crate) fn for_identity_probe(
        mut self,
        original: Option<Option<std::num::NonZeroU32>>,
    ) -> Option<Self> {
        if let Some(pid) = original
            && (crate::platform::Platform::current() == crate::platform::Platform::Linux
                || self.wsl_distribution().is_some())
        {
            self.process_instance()?;
            self.env.insert(crate::agent_env::PROCESS_ENV.into(), pid?.to_string());
        }
        Some(self)
    }

    pub(crate) fn from_pty_options(options: &pebrel_terminal::tty::Options) -> Self {
        let wsl = options.shell.as_ref().is_some_and(|shell| is_wsl_program(shell.program()));
        Self::from_classified_options(options, wsl)
    }

    pub(crate) fn from_literal_pty_options(options: &pebrel_terminal::tty::Options) -> Self {
        let wsl = options.shell.as_ref().is_some_and(|shell| {
            crate::platform::launch_directory::is_wsl_program(shell.program())
        });
        Self::from_classified_options(options, wsl)
    }

    fn from_classified_options(options: &pebrel_terminal::tty::Options, wsl: bool) -> Self {
        let location = options.shell.as_ref().filter(|_| wsl).map_or(ExecLocation::Host, |shell| {
            ExecLocation::Wsl {
                distro: crate::shell_detect::wsl_launch_distro(shell.program(), shell.args())
                    .map(str::to_owned),
                user: crate::shell_detect::wsl_launch_user(shell.program(), shell.args())
                    .map(str::to_owned),
            }
        });
        let mut env = options.env.clone();
        if matches!(location, ExecLocation::Wsl { .. }) {
            crate::shell_detect::strip_wsl_zsh_takeover(&mut env);
        }
        Self {
            location,
            shell_program: options.shell.as_ref().map(|shell| shell.program().to_owned()),
            env,
            fallback_cwd: options
                .working_directory
                .clone()
                .or_else(|| std::env::current_dir().ok()),
        }
    }

    #[cfg(test)]
    fn host(cwd: PathBuf) -> Self {
        Self {
            location: ExecLocation::Host,
            shell_program: None,
            env: HashMap::new(),
            fallback_cwd: Some(cwd),
        }
    }
}

fn is_wsl_program(program: &str) -> bool {
    Path::new(program)
        .file_stem()
        .and_then(|stem| stem.to_str())
        .is_some_and(|stem| stem.eq_ignore_ascii_case("wsl"))
}

#[derive(Debug)]
struct CapturedBytes {
    bytes: Vec<u8>,
    total_bytes: u64,
}

#[derive(Debug, Serialize)]
struct CapturedText {
    text: String,
    encoding: &'static str,
    total_bytes: u64,
    captured_bytes: usize,
    truncated: bool,
}

impl CapturedBytes {
    fn into_text(self) -> CapturedText {
        let captured_bytes = self.bytes.len();
        let truncated = self.total_bytes > captured_bytes as u64;
        match String::from_utf8(self.bytes) {
            Ok(text) => CapturedText {
                text,
                encoding: "utf-8",
                total_bytes: self.total_bytes,
                captured_bytes,
                truncated,
            },
            Err(error) => CapturedText {
                text: String::from_utf8_lossy(error.as_bytes()).into_owned(),
                encoding: "utf-8-lossy",
                total_bytes: self.total_bytes,
                captured_bytes,
                truncated,
            },
        }
    }
}

fn read_bounded(mut reader: impl Read, limit: usize) -> io::Result<CapturedBytes> {
    let mut kept = Vec::with_capacity(limit.min(64 * 1024));
    let mut total_bytes = 0_u64;
    let mut buffer = [0_u8; 16 * 1024];
    loop {
        let read = reader.read(&mut buffer)?;
        if read == 0 {
            break;
        }
        total_bytes = total_bytes.saturating_add(read as u64);
        let remaining = limit.saturating_sub(kept.len());
        kept.extend_from_slice(&buffer[..read.min(remaining)]);
    }
    Ok(CapturedBytes { bytes: kept, total_bytes })
}

fn capture_thread(
    name: &'static str,
    reader: impl Read + Send + 'static,
    limit: usize,
) -> io::Result<std::thread::JoinHandle<io::Result<CapturedBytes>>> {
    std::thread::Builder::new().name(name.to_owned()).spawn(move || read_bounded(reader, limit))
}

fn host_cwd(reported: &str, fallback: Option<&Path>) -> Result<PathBuf, ApiError> {
    if !reported.trim().is_empty() {
        let path = PathBuf::from(reported);
        if path.is_dir() {
            return Ok(path);
        }
        return Err(ApiError::new(
            "exec_cwd_unavailable",
            "the pane's reported working directory is not a local filesystem directory",
        )
        .details(json!({ "cwd": reported })));
    }
    fallback.filter(|path| path.is_dir()).map(Path::to_path_buf).ok_or_else(|| {
        ApiError::new(
            "exec_cwd_unavailable",
            "the pane has not reported a usable local working directory",
        )
    })
}

pub(crate) fn build_command(
    context: &PaneExecContext,
    reported_cwd: &str,
    argv: &[String],
) -> Result<(Command, Value), ApiError> {
    let program = argv.first().expect("validated pane.exec argv");
    let mut command;
    let execution;
    match &context.location {
        ExecLocation::Host => {
            let cwd = host_cwd(reported_cwd, context.fallback_cwd.as_deref())?;
            command = Command::new(program);
            command.args(&argv[1..]).current_dir(&cwd);
            execution = json!({ "environment": "host", "cwd": cwd });
        },
        ExecLocation::Wsl { distro, user } => {
            let guest_cwd = crate::shell_detect::wsl_guest_cwd(reported_cwd);
            // --cd 由启动选项解析器处理；--exec 后的 argv 由原生参数边界保留，
            // 不把前者的限制扩展到 Python 字符串、提交说明等合法参数。
            if let Some(value) =
                guest_cwd.filter(|value| !crate::shell_detect::wsl_accepts_startup_arg(value))
            {
                return Err(ApiError::new(
                    "exec_argument_unsupported",
                    "WSL startup working directories containing a double quote are not supported",
                )
                .details(json!({ "argument": value })));
            }
            command = Command::new("wsl.exe");
            if let Some(distro) = distro {
                command.args(["--distribution", distro]);
            }
            if let Some(user) = user {
                command.args(["--user", user]);
            }
            if let Some(cwd) = guest_cwd {
                command.args(["--cd", cwd]);
            } else if !reported_cwd.trim().is_empty() {
                // WSL accepts a host cwd by inheriting CreateProcessW's working directory.
                let cwd = host_cwd(reported_cwd, context.fallback_cwd.as_deref())?;
                command.current_dir(cwd);
            }
            command.arg("--exec").arg(program).args(&argv[1..]);
            execution = json!({
                "environment": "wsl",
                "distribution": distro,
                "cwd": guest_cwd
            });
        },
    }
    command.envs(&context.env).stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped());
    configure_process_group(&mut command);
    Ok((command, execution))
}

pub(crate) fn spawn(dispatch: Arc<RuntimeDispatch>, context: PaneExecContext, cwd: String) {
    let worker_dispatch = dispatch.clone();
    let result = std::thread::Builder::new().name("nebula-pane-exec".to_owned()).spawn(move || {
        let result = match &worker_dispatch.command {
            RuntimeCommand::Exec { argv, timeout_ms, max_output_bytes, .. } => {
                execute(context, cwd, argv.clone(), *timeout_ms, *max_output_bytes)
            },
            RuntimeCommand::Git { request, .. } => {
                crate::runtime_api::git::execute(context, cwd, request)
            },
            _ => Err(ApiError::new(
                "invalid_runtime_command",
                "command does not own a process worker",
            )),
        };
        worker_dispatch.respond(result);
    });
    if let Err(error) = result {
        dispatch.respond(Err(ApiError::new(
            "exec_spawn_failed",
            format!("failed to start the pane.exec worker: {error}"),
        )));
    }
}

pub(crate) fn execute(
    context: PaneExecContext,
    cwd: String,
    argv: Vec<String>,
    timeout_ms: u64,
    max_output_bytes: usize,
) -> Result<Value, ApiError> {
    let started = Instant::now();
    let (mut command, execution) = build_command(&context, &cwd, &argv)?;
    let mut child = command.spawn().map_err(|error| {
        ApiError::new("exec_spawn_failed", format!("failed to start {:?}: {error}", argv[0]))
            .details(json!({ "argv": argv, "execution": execution }))
    })?;
    let group = ProcessGroup::attach(&child).map_err(|error| {
        let _ = child.kill();
        let _ = child.wait();
        ApiError::new(
            "exec_spawn_failed",
            format!("failed to isolate the pane.exec process: {error}"),
        )
    })?;
    let stdout = child.stdout.take().ok_or_else(|| {
        ApiError::new("exec_capture_failed", "pane.exec child did not expose stdout")
    })?;
    let stderr = child.stderr.take().ok_or_else(|| {
        ApiError::new("exec_capture_failed", "pane.exec child did not expose stderr")
    })?;
    // 两条 pipe 必须并行排水；顺序 read_to_end 会在另一条 pipe 填满时死锁。
    let stdout = capture_thread("nebula-pane-exec-stdout", stdout, max_output_bytes)
        .map_err(|error| ApiError::new("exec_capture_failed", error.to_string()))?;
    let stderr = capture_thread("nebula-pane-exec-stderr", stderr, max_output_bytes)
        .map_err(|error| ApiError::new("exec_capture_failed", error.to_string()))?;

    let timeout = Duration::from_millis(timeout_ms);
    let (status, timed_out) = loop {
        match child.try_wait() {
            Ok(Some(status)) => break (status, false),
            Ok(None) if started.elapsed() < timeout => {
                std::thread::sleep(Duration::from_millis(10));
            },
            Ok(None) => {
                group.terminate(&mut child);
                let status = child.wait().map_err(|error| {
                    ApiError::new(
                        "exec_wait_failed",
                        format!("failed to reap timed-out pane.exec child: {error}"),
                    )
                })?;
                break (status, true);
            },
            Err(error) => {
                group.terminate(&mut child);
                let _ = child.wait();
                return Err(ApiError::new(
                    "exec_wait_failed",
                    format!("failed while waiting for pane.exec child: {error}"),
                ));
            },
        }
    };
    // 直接进程退出后仍存活的后台后代也属于这次一次性 exec；先收掉它们，
    // stdout/stderr reader 才不会因继承的 pipe handle 永久等不到 EOF。
    group.finish();

    let stdout = join_capture(stdout, "stdout")?.into_text();
    let stderr = join_capture(stderr, "stderr")?.into_text();
    // Keep the common path as simple as `result.stdout`, while retaining the
    // byte/encoding evidence needed to reason about truncation and lossy UTF-8.
    let capture = json!({
        "stdout": {
            "encoding": stdout.encoding,
            "total_bytes": stdout.total_bytes,
            "captured_bytes": stdout.captured_bytes,
            "truncated": stdout.truncated,
        },
        "stderr": {
            "encoding": stderr.encoding,
            "total_bytes": stderr.total_bytes,
            "captured_bytes": stderr.captured_bytes,
            "truncated": stderr.truncated,
        }
    });
    Ok(json!({
        "argv": argv,
        "execution": execution,
        "exit_code": status.code(),
        "success": status.success() && !timed_out,
        "timed_out": timed_out,
        "duration_ms": started.elapsed().as_millis() as u64,
        "stdout": stdout.text,
        "stderr": stderr.text,
        "capture": capture,
        "stdout_is_tty": false,
        "stderr_is_tty": false
    }))
}

fn join_capture(
    handle: std::thread::JoinHandle<io::Result<CapturedBytes>>,
    stream: &str,
) -> Result<CapturedBytes, ApiError> {
    handle
        .join()
        .map_err(|_| ApiError::new("exec_capture_failed", format!("{stream} reader panicked")))?
        .map_err(|error| {
            ApiError::new(
                "exec_capture_failed",
                format!("failed to read pane.exec {stream}: {error}"),
            )
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn native_probes_need_the_original_process_scope_only_on_linux() {
        let mut exec = PaneExecContext::host(PathBuf::new());
        exec.env.insert(crate::agent_env::PROCESS_ENV.into(), "72".into());
        let probe = exec.clone().for_identity_probe(Some(std::num::NonZeroU32::new(41))).unwrap();
        let linux = crate::platform::Platform::current() == crate::platform::Platform::Linux;
        let expected = if linux { "41" } else { "72" };
        assert_eq!(probe.process_instance(), Some(expected));
        assert_eq!(exec.for_identity_probe(Some(None)).is_none(), linux);
    }

    #[test]
    fn reattached_wsl_probe_uses_original_scope_only_for_the_pty() {
        let mut options = pebrel_terminal::tty::Options {
            shell: Some(pebrel_terminal::tty::Shell::new("wsl.exe".into(), Vec::new())),
            ..Default::default()
        };
        let original = Some(std::num::NonZeroU32::new(41));
        let missing = PaneExecContext::from_pty_options(&options);
        assert!(missing.for_identity_probe(original).is_none());
        options.env.insert(crate::agent_env::PROCESS_ENV.into(), "72".into());
        let exec = PaneExecContext::from_pty_options(&options);
        let probe = exec.clone().for_identity_probe(original).unwrap();
        assert_eq!(probe.process_instance(), Some("41"));
        assert!(exec.clone().for_identity_probe(Some(None)).is_none());
        assert_eq!(exec.process_instance(), Some("72"));
        assert_eq!(exec.for_identity_probe(None).unwrap().process_instance(), Some("72"));
    }

    #[test]
    fn literal_programs_use_host_scope_when_native_wsl_is_unavailable() {
        let options = pebrel_terminal::tty::Options {
            shell: Some(pebrel_terminal::tty::Shell::new(
                "wsl.exe".into(),
                vec!["-d".into(), "Ubuntu".into()],
            )),
            ..Default::default()
        };
        let context = PaneExecContext::from_literal_pty_options(&options);
        if crate::platform::Platform::current() == crate::platform::Platform::Windows {
            assert_eq!(context.wsl_distribution(), Some(Some("Ubuntu")));
        } else {
            assert_eq!(context.wsl_distribution(), None);
        }
    }

    #[test]
    fn launch_location_distinguishes_host_default_wsl_and_named_wsl() {
        let mut options = pebrel_terminal::tty::Options::default();
        assert_eq!(PaneExecContext::from_pty_options(&options).wsl_distribution(), None);
        options.shell = Some(pebrel_terminal::tty::Shell::new("wsl.exe".into(), Vec::new()));
        assert_eq!(PaneExecContext::from_pty_options(&options).wsl_distribution(), Some(None));
        options.shell = Some(pebrel_terminal::tty::Shell::new(
            "wsl.exe".into(),
            vec!["--distribution".into(), "Debian".into(), "--user".into(), "hello".into()],
        ));
        assert_eq!(
            PaneExecContext::from_pty_options(&options).wsl_distribution(),
            Some(Some("Debian"))
        );
        assert_eq!(PaneExecContext::from_pty_options(&options).wsl_user(), Some("hello"));
    }

    /// 启动目录和直接执行参数是不同的解析边界。
    #[test]
    fn wsl_exec_preserves_argv_and_checks_startup_directory() {
        let mut options = pebrel_terminal::tty::Options::default();
        options.shell = Some(pebrel_terminal::tty::Shell::new(
            "wsl.exe".into(),
            vec!["-d".into(), "Ubuntu".into()],
        ));
        let context = PaneExecContext::from_pty_options(&options);
        let argv = |list: &[&str]| list.iter().map(|arg| (*arg).to_owned()).collect::<Vec<_>>();
        let unsupported = |cwd: &str, argv: &[String]| {
            build_command(&context, cwd, argv)
                .is_err_and(|error| error.code == "exec_argument_unsupported")
        };
        assert!(unsupported("/tmp/i\" touch /tmp/x #", &argv(&["pwd"])));
        assert!(!unsupported("/srv/my project", &argv(&["git", "status"])));
        let expected = argv(&["git", "commit", "-m", "say \"hi\"", "trailing \\"]);
        let (command, _) = build_command(&context, "/srv", &expected).unwrap();
        let args: Vec<_> =
            command.get_args().map(|arg| arg.to_string_lossy().into_owned()).collect();
        let delimiter = args.iter().position(|arg| arg == "--exec").unwrap();
        assert_eq!(&args[delimiter + 1..], &expected);
    }

    #[test]
    fn bounded_reader_drains_but_keeps_only_the_limit() {
        let captured = read_bounded(std::io::Cursor::new(b"abcdefghij"), 4).unwrap();
        assert_eq!(captured.bytes, b"abcd");
        assert_eq!(captured.total_bytes, 10);
        let text = captured.into_text();
        assert!(text.truncated);
        assert_eq!(text.captured_bytes, 4);
    }

    #[test]
    fn independent_child_keeps_stdout_and_stderr_separate() {
        let cwd = std::env::current_dir().unwrap();
        #[cfg(windows)]
        let argv = vec![
            "cmd.exe".to_owned(),
            "/D".to_owned(),
            "/S".to_owned(),
            "/C".to_owned(),
            "(echo out)&(echo err 1>&2)&exit /b 7".to_owned(),
        ];
        #[cfg(not(windows))]
        let argv =
            vec!["sh".to_owned(), "-c".to_owned(), "printf out; printf err >&2; exit 7".to_owned()];

        let result = execute(PaneExecContext::host(cwd), String::new(), argv, 5_000, 1024)
            .expect("child executes");
        assert_eq!(result["exit_code"], 7);
        assert!(result["stdout"].as_str().unwrap().contains("out"));
        assert!(result["stderr"].as_str().unwrap().contains("err"));
        assert_eq!(result["capture"]["stdout"]["encoding"], "utf-8");
        assert_eq!(result["stdout_is_tty"], false);
        assert_eq!(result["stderr_is_tty"], false);
    }
}
