//! Nebula - The GPU Enhanced Terminal.

#![warn(rust_2018_idioms, future_incompatible)]
#![deny(clippy::all, clippy::if_not_else, clippy::enum_glob_use)]
#![cfg_attr(clippy, deny(warnings))]
// With the default subsystem, 'console', windows creates an additional console
// window for the program.
// This is silently ignored on non-windows systems.
// See https://msdn.microsoft.com/en-us/library/4cc7ya5b.aspx for more details.
#![windows_subsystem = "windows"]

#[cfg(all(
    feature = "legacy-shell",
    not(any(feature = "x11", feature = "wayland", target_os = "macos", windows))
))]
compile_error!(r#"at least one of the "x11"/"wayland" features must be enabled"#);

#[cfg(feature = "legacy-shell")]
use std::env;
use std::error::Error;
use std::fmt::Write as _;
#[cfg(feature = "legacy-shell")]
use std::fs;
#[cfg(feature = "legacy-shell")]
use std::io::{self, Write};
#[cfg(feature = "legacy-shell")]
use std::path::PathBuf;

use log::info;
#[cfg(windows)]
use windows_sys::Win32::System::Console::{ATTACH_PARENT_PROCESS, AttachConsole, FreeConsole};
#[cfg(feature = "legacy-shell")]
use winit::event_loop::EventLoop;
#[cfg(all(feature = "x11", not(any(target_os = "macos", windows))))]
use winit::raw_window_handle::{HasDisplayHandle, RawDisplayHandle};

use nebula_terminal::tty;

mod agent_env;
mod ai_agents;
mod ai_assistant;
mod ai_hook;
mod ai_providers;
mod ai_sessions;
mod app_icon;
mod assistant_answer;
mod atomic_file;
mod backup_remote;
mod bearer_token;
mod brand;
mod chemistry;
mod cli;
mod clipboard;
mod codex_config;
mod command_lenses;
mod completion;
mod completion_context;
mod config;
mod config_cli;
mod daemon;
mod directory_history;
#[cfg(feature = "legacy-shell")]
mod display;
#[cfg(all(feature = "gpui-shell", not(feature = "legacy-shell")))]
#[path = "product_ui/mod.rs"]
mod display;
mod document_io;
mod encrypted_backup;
#[cfg(feature = "legacy-shell")]
mod event;
mod file_uri;
mod font_install;
mod git_completion;
mod git_worktree;
#[cfg(feature = "gpui-shell")]
mod gpui_shell;
mod i18n;
#[cfg(feature = "legacy-shell")]
mod input;
#[cfg(all(feature = "gpui-shell", not(feature = "legacy-shell")))]
#[path = "product_input.rs"]
mod input;
#[path = "i18n/outcomes.rs"]
mod localized_status;
mod logging;
mod luau;
#[cfg(target_os = "macos")]
mod macos;
mod markdown;
mod math;
mod message_bar;
mod migrate;
mod mobile_connection;
mod motion;
mod mux;
mod native_result_model;
mod native_view_cli;
mod nebula_history;
mod notify;
#[cfg(windows)]
mod panic;
mod platform;
mod plugins;
#[cfg(all(unix, feature = "legacy-shell"))]
mod polling;
mod process_tree;
mod prompt_suggestions;
mod provider_test;
mod proxy_test;
mod remote_dirs;
mod render_cache;
#[cfg(feature = "legacy-shell")]
mod renderer;
#[cfg(all(feature = "gpui-shell", not(feature = "legacy-shell")))]
#[path = "product_renderer.rs"]
mod renderer;
mod runtime_api;
mod runtime_exec;
mod saved_commands;
#[cfg(feature = "legacy-shell")]
mod scheduler;
#[cfg(test)]
mod scientific_corpus;
mod scrollbar;
mod serial_session;
mod session;
mod shell_detect;
mod ssh;
mod ssh_credentials;
mod ssh_profiles;
mod ssh_prompt;
mod ssh_proxy;
mod ssh_session;
mod ssh_sftp;
mod string;
mod svn_status;
mod sync;
mod taskbar;
mod terminal_profiles;
mod text_document;
mod text_preview;
#[cfg(feature = "gpui-shell")]
pub(crate) mod theme_library;
mod tray;
mod update_check;
#[cfg(feature = "gpui-shell")]
mod update_download;
mod update_proxy;
mod ux;
#[cfg(feature = "legacy-shell")]
pub(crate) mod window_context;
#[cfg(all(feature = "gpui-shell", not(feature = "legacy-shell")))]
#[path = "product_window_context.rs"]
pub(crate) mod window_context;
#[cfg(feature = "legacy-shell")]
mod window_transition;

#[cfg(feature = "legacy-shell")]
mod gl {
    #![allow(clippy::all, unsafe_op_in_unsafe_fn)]
    include!(concat!(env!("OUT_DIR"), "/gl_bindings.rs"));
}

#[cfg(unix)]
use crate::cli::MessageOptions;
#[cfg(not(any(target_os = "macos", windows)))]
use crate::cli::SocketMessage;
use crate::cli::{Options, Subcommands};
use crate::config::UiConfig;
#[cfg(feature = "legacy-shell")]
use crate::config::monitor::ConfigMonitor;
#[cfg(feature = "legacy-shell")]
use crate::event::{Event, Processor};
#[cfg(target_os = "macos")]
use crate::macos::locale;
// 旧壳的 Unix socket IPC 与信号轮询；GPUI 壳的控制面走 runtime_api 自己的
// 传输，不再依赖这套 winit `Event` 代理。
#[cfg(all(unix, feature = "legacy-shell"))]
use crate::polling::{IoListener, ipc};

fn main() -> Result<(), Box<dyn Error>> {
    #[cfg(all(target_os = "macos", feature = "gpui-shell"))]
    if let Some(code) = update_download::handoff::macos::run_helper_if_requested() {
        std::process::exit(code);
    }
    if let Some(code) = platform::ai_session_identity::run_helper_if_requested() {
        std::process::exit(code);
    }
    // No worker threads exist yet; import the new override names for legacy readers.
    unsafe { platform::environment::import_environment_aliases() };
    // OpenSSH AskPass reuses the GUI executable as a credential helper. It
    // must exit before CLI parsing or window initialization because ssh passes
    // the human-readable prompt as an argument, not as a Nebula subcommand.
    #[cfg(windows)]
    if let Some(code) = ssh_credentials::run_askpass_from_env() {
        std::process::exit(code);
    }

    boot_trace("main enter");

    // When linked with the windows subsystem windows won't automatically attach
    // to the console of the parent process, so we do it explicitly. This fails
    // silently if the parent has no console.
    #[cfg(windows)]
    unsafe {
        AttachConsole(ATTACH_PARENT_PROCESS);
    }

    // Load command line options.
    let options = Options::new();
    if let Err(error) = nebula_settings::migrate_legacy_data() {
        platform::startup::report_error(&error, options.subcommands.is_none());
        return Err(error.into());
    }
    #[cfg(windows)]
    panic::attach_handler();

    if options.subcommands.is_none()
        && let Err(error) = platform::startup::prepare_gui_process()
    {
        platform::startup::report_error(&error, true);
        return Err(error.into());
    }

    // 产品主窗：GPUI 作为 nebula.exe 的 UI 层，从主线程直接进 GPUI
    // 消息循环，winit 旧壳完全不启动。1.1.0 安装包 / 双击 / 资源管理器
    // 右键都走这里；`--legacy-shell` 才回旧壳。
    //
    // mux probe 必须在 `run_shell` 之前：第二份 GUI 进程交给驻留实例
    // （ATTACH），不能再拉一套 PTY。
    #[cfg(feature = "gpui-shell")]
    if wants_gpui_shell(&options) {
        let terminal_options = &options.window_options.terminal_options;
        // `--shell <id>`（右键菜单「在 Pebrel 中打开（Ubuntu）」用它）一路带到
        // 首个标签；缺省仍然用设置里的默认 shell。
        let shell_id = terminal_options.shell_id();
        let requested_shell = terminal_options.command().map(Into::into).or_else(|| {
            crate::gpui_shell::workspace::shell_launch::startup_shell(shell_id.clone())
        });
        // 桌面文件管理器多选时，右键的那一项走 `--working-directory`，其余选项
        // 作为尾部位置参数追加；两者合成一份按顺序去重的目录表。
        let initial_directories: Vec<std::path::PathBuf> = terminal_options
            .startup_directories()
            .into_iter()
            .filter_map(|path| {
                platform::launch_directory::validate(
                    path,
                    platform::launch_directory::is_wsl(requested_shell.as_ref()),
                )
            })
            .collect();
        platform::startup::prepare_gui();
        let _log_file = logging::initialize(&options).expect("Unable to initialize logger");
        // 显式点名的 shell 解析不了就别开窗：悄悄换回默认 shell 是这条路径最该
        // 避免的失败（用户点的是 Ubuntu，拿到的却是 PowerShell）。校验排在交接
        // 之前，坏 id 不会被丢给驻留实例。
        if let Some(shell_id) = shell_id.as_deref()
            && let Err(error) =
                crate::gpui_shell::workspace::shell_launch::resolve_shell_id(shell_id)
        {
            platform::startup::report_error(&error, true);
            return Err(error.into());
        }
        #[cfg(windows)]
        if try_hand_over_to_resident(&options) {
            return Ok(());
        }
        // The first WSL pane spawns before any guest could answer; ask its guest
        // now, off this thread, so a running distribution has answered by then
        // (see `platform::wsl_guest_shell`). An explicit command opens no shell.
        if terminal_options.command().is_none() {
            let shell_id = shell_id.clone();
            platform::wsl_guest_shell::warm_up(move || {
                crate::gpui_shell::workspace::shell_launch::startup_shell(shell_id)
            });
        }
        gpui_shell::run_shell(
            initial_directories,
            terminal_options.command(),
            shell_id,
            options.config_file.clone(),
            options.launched_at_login,
            terminal_options.hold,
        );
        return Ok(());
    }

    match options.subcommands {
        Some(Subcommands::Predict(options)) => {
            std::process::exit(prompt_suggestions::launcher::run(options))
        },
        Some(Subcommands::Ctl(options)) => runtime_api::run_cli(options)?,
        // Resource-verb commands are thin aliases over `ctl`, speaking the same
        // serialized protocol (see `runtime_api::shortcuts`).
        Some(Subcommands::Env(options)) => runtime_api::shortcuts::env(options)?,
        Some(Subcommands::Window(options)) => runtime_api::shortcuts::window(options)?,
        Some(Subcommands::Tab(options)) => runtime_api::shortcuts::tab(options)?,
        Some(Subcommands::Pane(options)) => runtime_api::shortcuts::pane(options)?,
        Some(Subcommands::Agent(options)) => runtime_api::shortcuts::agent(options)?,
        #[cfg(all(unix, feature = "legacy-shell"))]
        Some(Subcommands::Msg(options)) => msg(options)?,
        Some(Subcommands::Migrate(options)) => migrate::migrate(options),
        Some(Subcommands::Config(options)) => std::process::exit(config_cli::run(options)),
        Some(Subcommands::Plugin(options)) => std::process::exit(plugins::cli::run(options)),
        #[cfg(feature = "gpui-shell")]
        Some(Subcommands::Theme(options)) => {
            std::process::exit(theme_library::package::cli::run(options))
        },
        Some(Subcommands::View(options)) => std::process::exit(native_view_cli::run(options)),
        #[cfg(windows)]
        Some(Subcommands::NotifyTest) => std::process::exit(crate::notify::notify_test()),
        Some(Subcommands::SetupAi(options)) => {
            #[cfg(windows)]
            if let Some(distro) = &options.wsl {
                std::process::exit(crate::platform::wsl_hooks::setup_cli(
                    distro,
                    options.wsl_user.as_deref(),
                    options.remove,
                ));
            }
            #[cfg(not(windows))]
            if options.wsl.is_some() {
                return Err("--wsl requires a Windows host; use --ssh for remote setup".into());
            }
            if let Some(destination) = &options.ssh {
                std::process::exit(crate::ssh_session::setup_ai_cli(destination, options.remove));
            }
            std::process::exit(crate::ai_hook::setup_ai_cli(options.remove))
        },
        #[cfg(windows)]
        Some(Subcommands::Ssh(options)) => std::process::exit(crate::ssh::run(options.args)),
        None => {
            #[cfg(feature = "legacy-shell")]
            nebula(options)?;
            #[cfg(not(feature = "legacy-shell"))]
            return Err("the requested legacy-only mode is unavailable in this GPUI build".into());
        },
    }

    Ok(())
}

/// `msg` subcommand entrypoint.
#[cfg(all(unix, feature = "legacy-shell"))]
#[allow(unused_mut)]
fn msg(mut options: MessageOptions) -> Result<(), Box<dyn Error>> {
    #[cfg(not(any(target_os = "macos", windows)))]
    if let SocketMessage::CreateWindow(window_options) = &mut options.message {
        window_options.activation_token =
            env::var("XDG_ACTIVATION_TOKEN").or_else(|_| env::var("DESKTOP_STARTUP_ID")).ok();
    }
    ipc::send_message(options.socket, options.message).map_err(|err| err.into())
}

/// Temporary files stored for Nebula.
///
/// This stores temporary files to automate their destruction through its `Drop` implementation.
#[cfg(feature = "legacy-shell")]
struct TemporaryFiles {
    #[cfg(unix)]
    socket_path: Option<PathBuf>,
    log_file: Option<PathBuf>,
}

#[cfg(feature = "legacy-shell")]
impl Drop for TemporaryFiles {
    fn drop(&mut self) {
        // Clean up the IPC socket file.
        #[cfg(unix)]
        if let Some(socket_path) = self.socket_path.as_deref() {
            let _ = fs::remove_file(socket_path);
        }

        // Clean up logfile.
        if let Some(log_file) = &self.log_file {
            if fs::remove_file(log_file).is_ok() {
                let _ = writeln!(io::stdout(), "Deleted log file at \"{}\"", log_file.display());
            }
        }
    }
}

/// Startup profiling: `NEBULA_BOOT_TRACE=1 nebula` prints a per-stage
/// timeline to stderr, timed from process entry. First call sets t=0, so it
/// must be the first statement in `main`.
pub(crate) fn boot_trace(label: &str) {
    use std::sync::OnceLock;
    use std::time::Instant;
    static T0: OnceLock<Instant> = OnceLock::new();
    static ON: OnceLock<bool> = OnceLock::new();
    let t0 = *T0.get_or_init(Instant::now);
    if *ON.get_or_init(|| std::env::var_os("NEBULA_BOOT_TRACE").is_some()) {
        eprintln!("[boot +{:>7.1}ms] {label}", t0.elapsed().as_secs_f64() * 1000.0);
    }
}

/// Run main Nebula entrypoint.
///
/// Creates a window, the terminal state, PTY, I/O event loop, input processor,
/// config change monitor, and runs the main display loop.
#[cfg(feature = "legacy-shell")]
fn nebula(mut options: Options) -> Result<(), Box<dyn Error>> {
    // WebDAV 启动自动拉取（spec 003）：守门函数一次文件读判断是否配置；
    // 未配置的用户到此为止，加密/网络代码一行不跑。结果静默（warn log），
    // settings 变化由 mtime 监视生效，避免刚启动就弹消息条。
    if sync::auto_pull_enabled() {
        std::thread::spawn(|| {
            let result = sync::pull();
            sync::warn_result(&result);
        });
    }

    // Mux hand-over: a plain re-launch of Nebula does not start a second
    // terminal — the resident instance re-attaches its detached tabs (their
    // PTYs never stopped) or focuses its window. Explicit intent (-e,
    // --daemon) always starts a real instance.
    #[cfg(windows)]
    if try_hand_over_to_resident(&options) {
        return Ok(());
    }
    boot_trace("mux probe done");

    // Setup winit event loop. Windows observes native size/move stages via a
    // WinEvent hook installed on this thread (see window_transition); winit's
    // own message dispatch is untouched.
    let native_window_stages = window_transition::NativeWindowStageTracker::new();
    let mut event_loop_builder = EventLoop::<Event>::with_user_event();
    let window_event_loop = event_loop_builder.build()?;
    boot_trace("event loop built");

    // Initialize the logger as soon as possible as to capture output from other subsystems.
    let log_file = logging::initialize_legacy(&options, window_event_loop.create_proxy())
        .expect("Unable to initialize logger");

    info!("Welcome to Nebula");
    info!("Version {}", env!("VERSION"));

    // Real-time AI-CLI turn notifications: the named-pipe server must exist
    // before the first PTY spawns (children inherit NEBULA_NOTIFY_PIPE), and
    // the settings guard installs claude's hooks / codex's notify now and
    // re-installs them whenever another tool (ccswitch…) rewrites the config.
    // The notify proxy powers toast click-to-focus. See ai_hook / notify.
    notify::init_proxy(window_event_loop.create_proxy());
    update_check::spawn_once(window_event_loop.create_proxy());
    #[cfg(windows)]
    let _ai_config_guard = ai_hook::spawn_config_guard();
    #[cfg(windows)]
    {
        ai_hook::spawn_server(window_event_loop.create_proxy());
        // 托盘 attention（T1-3）：常驻图标 + agent 状态菜单。开关读原始
        // 设置存储——事件循环还没有任何窗口/Display 可问。
        tray::init(window_event_loop.create_proxy());
        tray::set_enabled(display::tray_enabled());
    }

    #[cfg(all(feature = "x11", not(any(target_os = "macos", windows))))]
    info!(
        "Running on {}",
        if matches!(
            window_event_loop.display_handle().unwrap().as_raw(),
            RawDisplayHandle::Wayland(_)
        ) {
            "Wayland"
        } else {
            "X11"
        }
    );
    #[cfg(not(any(feature = "x11", target_os = "macos", windows)))]
    info!("Running on Wayland");

    // Load configuration file.
    let config = config::load(&mut options);
    log_config_path(&config);
    boot_trace("config loaded");

    // Update the log level from config.
    log::set_max_level(config.debug.log_level);

    // Set tty environment variables.
    tty::setup_env();

    // Set env vars from config.
    for (key, value) in config.env.iter() {
        unsafe { env::set_var(key, value) };
    }

    // Switch to home directory.
    #[cfg(target_os = "macos")]
    env::set_current_dir(home::home_dir().unwrap()).unwrap();

    // Set macOS locale.
    #[cfg(target_os = "macos")]
    locale::set_locale_environment();

    #[cfg(target_os = "macos")]
    macos::disable_autofill();

    // Spawn the Unix I/O event polling thread.
    #[cfg(unix)]
    let socket_path = match IoListener::spawn(&config, &options, window_event_loop.create_proxy()) {
        Ok(handle) => handle.ipc_socket_path,
        Err(err) if options.daemon => return Err(err.into()),
        Err(err) => {
            log::warn!("Unable to create socket: {err:?}");
            None
        },
    };

    // Setup automatic RAII cleanup for our files.
    let log_cleanup = log_file.filter(|_| !config.debug.persistent_logging);
    let _files = TemporaryFiles {
        #[cfg(unix)]
        socket_path,
        log_file: log_cleanup,
    };

    // The server and event processor share only an immutable snapshot hub;
    // every runtime mutation still crosses the typed winit event protocol.
    let runtime_hub = runtime_api::RuntimeHub::new();
    let mut processor = Processor::new(
        config,
        options,
        &window_event_loop,
        native_window_stages,
        runtime_hub.clone(),
    );

    // Serve both the legacy attach verb and the versioned runtime API for the
    // lifetime of the event loop; dropping it removes the discovery file.
    let _runtime_server =
        runtime_api::RuntimeServer::spawn(window_event_loop.create_proxy(), runtime_hub);

    // Start event loop and block until shutdown.
    let result = processor.run(window_event_loop);

    // 摘掉托盘图标：进程退出后残影会留在通知区直到用户悬停。
    #[cfg(windows)]
    tray::shutdown();

    directory_history::shutdown();

    // `Processor` must be dropped before calling `FreeConsole`.
    //
    // This is needed for ConPTY backend. Otherwise a deadlock can occur.
    // The cause:
    //   - Drop for ConPTY will deadlock if the conout pipe has already been dropped
    //   - ConPTY is dropped when the last of processor and window context are dropped, because both
    //     of them own an Arc<ConPTY>
    //
    // The fix is to ensure that processor is dropped first. That way, when window context (i.e.
    // PTY) is dropped, it can ensure ConPTY is dropped before the conout pipe in the PTY drop
    // order.
    //
    // FIXME: Change PTY API to enforce the correct drop order with the typesystem.

    // Terminate the config monitor.
    if let Some(config_monitor) = processor.config_monitor.take() {
        config_monitor.shutdown();
    }

    // Without explicitly detaching the console cmd won't redraw it's prompt.
    #[cfg(windows)]
    unsafe {
        FreeConsole();
    }

    info!("Goodbye");

    result
}

/// `gpui-shell` 构建的 GUI 默认进 GPUI。子命令、daemon、ref-test 和
/// `--legacy-shell` 仍走旧路径。`--gpui` 只是显式同义开关。
#[cfg(feature = "gpui-shell")]
fn wants_gpui_shell(options: &Options) -> bool {
    #[cfg(feature = "legacy-shell")]
    if options.legacy_shell {
        return false;
    }
    if options.subcommands.is_some() || options.daemon || options.ref_test {
        return false;
    }
    true
}

/// Windows 单实例交接：普通启动或带工作目录、无 `-e` 时，先 ATTACH 到
/// 驻留进程，再 `tab.new`。GPUI 与 winit 共用，避免第二份进程无声退出。
#[cfg(windows)]
fn try_hand_over_to_resident(options: &Options) -> bool {
    if platform::elevation::requires_isolation() {
        return false;
    }
    let terminal_options = &options.window_options.terminal_options;
    // 这些入口从不交接；提前返回，避免为独立命令启动新增设置读取和目录检查。
    if options.daemon || terminal_options.command().is_some() || terminal_options.hold {
        return false;
    }
    let shell_id = terminal_options.shell_id();
    let settings = nebula_settings::RuntimeSettings::load();
    let launch_dirs = resident_launch_directories(terminal_options, &settings);
    if settings.windowing_behavior == nebula_settings::WindowingBehaviorName::UseNew {
        return runtime_api::try_open_window_existing(
            launch_dirs.first().map(|dir| dir.as_path()),
            shell_id.as_deref(),
        );
    }
    if launch_dirs.is_empty() && runtime_api::try_open_default_tab_existing(shell_id.as_deref()) {
        return true;
    }
    // Explorer 右键「在 Pebrel 中打开」带着 --working-directory 走到这里，
    // 多选时其余目录以尾部位置参数跟来。每个目录各发一次 `tab.new`，只要
    // 有一次被驻留实例接下就视为本进程已交接（再本地开窗会多出一扇窗）；
    // 全部失败才回落到独立启动。
    if !launch_dirs.is_empty() {
        let mut handed_over = false;
        for dir in &launch_dirs {
            handed_over |= runtime_api::try_open_directory_existing(dir, shell_id.as_deref());
        }
        if handed_over {
            return true;
        }
    }
    false
}

fn resident_launch_directories(
    options: &cli::TerminalOptions,
    settings: &nebula_settings::RuntimeSettings,
) -> Vec<std::path::PathBuf> {
    let directories = options.startup_directories();
    if directories.is_empty() {
        // 没有显式目录时才让「启动目录」设置顶上来；一次多选绝不能被设置
        // 覆盖成同一个目录。
        return resident_launch_directory(options, settings).into_iter().collect();
    }
    #[cfg(feature = "gpui-shell")]
    let shell = options.command().map(Into::into).or_else(|| {
        crate::gpui_shell::workspace::shell_launch::startup_shell(
            options.shell_id().or_else(|| settings.shell.clone()),
        )
    });
    #[cfg(not(feature = "gpui-shell"))]
    let shell = options.command().map(Into::into);
    let wsl = platform::launch_directory::is_wsl(shell.as_ref());
    let mut resolved = Vec::new();
    for directory in directories {
        if let Some(directory) =
            platform::startup::resident_launch_directory(Some(directory), settings, wsl)
            && !resolved.contains(&directory)
        {
            resolved.push(directory);
        }
    }
    resolved
}

fn resident_launch_directory(
    options: &cli::TerminalOptions,
    settings: &nebula_settings::RuntimeSettings,
) -> Option<std::path::PathBuf> {
    #[cfg(feature = "gpui-shell")]
    let shell = options.command().map(Into::into).or_else(|| {
        crate::gpui_shell::workspace::shell_launch::startup_shell(
            options.shell_id().or_else(|| settings.shell.clone()),
        )
    });
    #[cfg(not(feature = "gpui-shell"))]
    let shell = options.command().map(Into::into);
    platform::startup::resident_launch_directory(
        options.resolved_working_directory(),
        settings,
        platform::launch_directory::is_wsl(shell.as_ref()),
    )
}

#[cfg(test)]
mod resident_launch_tests {
    use super::*;
    use clap::Parser as _;
    use nebula_settings::{RawSettings, RuntimeSettings};

    #[test]
    fn ordinary_resident_launch_honors_the_configured_directory() {
        let directory = tempfile::Builder::new().prefix("pebrel 启动目录 ").tempdir().unwrap();
        let mut settings = RuntimeSettings::from_raw(&RawSettings::default());
        settings.startup_directory = Some(format!(" {} ", directory.path().display()));
        let options = Options::try_parse_from(["pebrel", "--gpui"]).unwrap();
        assert_eq!(
            resident_launch_directory(&options.window_options.terminal_options, &settings),
            Some(std::path::absolute(directory.path()).unwrap()),
        );
    }

    #[test]
    fn explicit_resident_directory_keeps_precedence_and_relative_resolution() {
        let directory = tempfile::tempdir().unwrap();
        let mut settings = RuntimeSettings::from_raw(&RawSettings::default());
        settings.startup_directory = Some(directory.path().to_string_lossy().into_owned());
        for args in [vec!["pebrel", "--working-directory", "."], vec!["pebrel", "."]] {
            let options = Options::try_parse_from(args).unwrap();
            assert_eq!(
                resident_launch_directory(&options.window_options.terminal_options, &settings),
                Some(std::env::current_dir().unwrap()),
            );
        }
        let missing = directory.path().join("missing");
        let mut options = cli::TerminalOptions::default();
        options.working_directory = Some(missing);
        assert_eq!(resident_launch_directory(&options, &settings), None);
    }

    #[test]
    fn unusable_startup_directory_keeps_the_launch_directory_fallback() {
        let directory = tempfile::tempdir().unwrap();
        let file = directory.path().join("file");
        std::fs::write(&file, "not a directory").unwrap();
        let mut settings = RuntimeSettings::from_raw(&RawSettings::default());
        for configured in [
            None,
            Some(String::new()),
            Some("   ".to_owned()),
            Some(directory.path().join("missing").to_string_lossy().into_owned()),
            Some(file.to_string_lossy().into_owned()),
        ] {
            settings.startup_directory = configured;
            assert_eq!(
                resident_launch_directory(&cli::TerminalOptions::default(), &settings),
                Some(std::env::current_dir().unwrap()),
            );
        }
    }
}

fn log_config_path(config: &UiConfig) {
    if config.config_paths.is_empty() {
        return;
    }

    let mut msg = String::from("Configuration files loaded from:");
    for path in &config.config_paths {
        let _ = write!(msg, "\n  {:?}", path.display());
    }

    info!("{msg}");
}
