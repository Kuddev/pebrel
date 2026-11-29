//! WSL transport for the shared POSIX hook installer. No provider policy here.
//!
//! A guest has its own home and executable search path. Windows hook files and
//! Windows PIDs cannot stand in for either. Delivery uses the pane's existing
//! authenticated OSC protocol, with a fresh token for every PTY.

use std::collections::HashMap;
use std::process::Command;
use std::sync::{OnceLock, mpsc};
use std::time::{Duration, Instant};

use nebula_terminal::tty;
use serde_json::json;

use crate::ai_hook::remote::{self, Action, Snapshot};
use crate::shell_detect::{WslDistribution, WslOptions};

const BUDGET: Duration = Duration::from_secs(8);
const MAX_OUTPUT: usize = 20 * 1024 * 1024;
const RETRY_AFTER: Duration = Duration::from_secs(300);

#[derive(Clone, Debug, Eq, Hash, PartialEq)]
enum Distribution {
    Name(String),
    Id(String),
}

#[derive(Clone, Debug, Eq, Hash, PartialEq)]
struct Target {
    distro: Distribution,
    user: Option<String>,
}

impl Target {
    fn from_shell(shell: &tty::Shell) -> Option<Self> {
        let launch = crate::shell_detect::wsl_launch(shell.program(), shell.args())?;
        Self::from_launch(&launch, crate::platform::shell::default_wsl_distro)
    }

    fn from_launch(
        launch: &WslOptions<'_>,
        default: impl FnOnce() -> Option<String>,
    ) -> Option<Self> {
        let distro = match launch.distribution {
            WslDistribution::Id(id) => Distribution::Id(id.to_owned()),
            _ => Distribution::Name(launch.spawn_distro(default)?),
        };
        Some(Self { distro, user: launch.user.map(str::to_owned) })
    }

    fn nested(args: &[String], default_distro: impl FnOnce() -> Option<String>) -> Option<Self> {
        let launch = crate::shell_detect::wsl_launch("wsl.exe", args)?;
        if let Some(command) = launch.command {
            let name = command.rsplit('/').next()?;
            if !crate::process_tree::is_shell_executable(name)
                && !matches!(name, "claude" | "codex")
            {
                return None;
            }
        }
        Self::from_launch(&launch, default_distro)
    }

    fn command(&self) -> Command {
        let mut command = Command::new("wsl.exe");
        match &self.distro {
            Distribution::Name(name) => command.args(["--distribution", name]),
            Distribution::Id(id) => command.args(["--distribution-id", id]),
        };
        if let Some(user) = &self.user {
            command.args(["--user", user]);
        }
        // This is a separate setup process. The user's interactive shell and
        // its launch arguments are left to WSL's normal /etc/passwd selection.
        command.args(["--exec", "sh", "-lc", "exec python3 -"]);
        crate::platform::process::hidden_command(&mut command);
        command
    }

    /// One request/response round trip within what is left of `deadline`
    /// (both calls of an installation share one budget).
    fn exchange(&self, request: &[u8], deadline: Instant) -> Result<String, String> {
        let budget = deadline.saturating_duration_since(Instant::now());
        let read = crate::platform::process_output::read_with_input;
        read(self.command(), request, budget, MAX_OUTPUT, &|| false)
            .map(|output| String::from_utf8_lossy(&output).into_owned())
            .map_err(|error| format!("WSL hook setup {error}"))
    }

    fn install(&self, action: Action) -> Result<(), String> {
        let deadline = Instant::now() + BUDGET;
        let raw = self.exchange(
            &remote::request(&json!({"action":"snapshot", "detect_codex":true})),
            deadline,
        )?;
        let snapshot: Snapshot = serde_json::from_value(remote::response(&raw)?)
            .map_err(|_| "invalid WSL integration snapshot")?;
        let Some(files) = snapshot.for_wsl().plan(action)? else { return Ok(()) };
        if files.is_empty() {
            return Ok(());
        }
        let raw =
            self.exchange(&remote::request(&json!({"action":"apply", "files":files})), deadline)?;
        if remote::response(&raw)?.get("applied").and_then(serde_json::Value::as_bool) != Some(true)
        {
            return Err("WSL integration did not confirm installation".into());
        }
        log::info!("ai_hook: WSL hook files updated; Codex may require review in /hooks");
        Ok(())
    }
}

/// A Windows pane can enter WSL after startup. Its stream parser must already own
/// the token forwarded to the guest, even when the initial process is PowerShell.
fn prepare_pane(options: &mut tty::Options, enabled: bool) {
    if !enabled {
        return;
    }
    let token = match crate::bearer_token::generate() {
        Ok(token) => token,
        Err(error) => {
            log::warn!("ai_hook: WSL channel unavailable: {error}");
            return;
        },
    };
    options.env.insert(remote::TOKEN_ENV.into(), token);
    crate::shell_detect::append_wslenv(
        options.env.entry("WSLENV".into()).or_default(),
        remote::TOKEN_ENV,
    );
    let Some(target) = options.shell.as_ref().and_then(Target::from_shell) else { return };
    match worker().and_then(|tx| tx.try_send(target).ok()) {
        Some(()) => {},
        None => log::warn!("ai_hook: WSL setup queue unavailable; retry with setup-ai --wsl"),
    }
}

pub(crate) fn prepare(options: &mut tty::Options) {
    prepare_pane(options, nebula_settings::RawSettings::load().bool_on("ai_hooks") != Some(false));
}

/// Runs in the short-lived helper called by PowerShell, before the real guest
/// command starts. Automatic setup honors the guest's removal/opt-out receipt.
pub(crate) fn prepare_nested(args: &[String]) {
    if nebula_settings::RawSettings::load().bool_on("ai_hooks") == Some(false) {
        return;
    }
    let Some(target) = Target::nested(args, crate::platform::shell::default_wsl_distro) else {
        return;
    };
    if let Err(error) = target.install(Action::Automatic) {
        log::warn!("ai_hook: nested WSL integration unavailable: {error}");
    }
}

fn worker() -> Option<&'static mpsc::SyncSender<Target>> {
    static WORKER: OnceLock<Option<mpsc::SyncSender<Target>>> = OnceLock::new();
    WORKER
        .get_or_init(|| {
            let (tx, rx) = mpsc::sync_channel::<Target>(16);
            std::thread::Builder::new()
                .name("pebrel-wsl-hooks".into())
                .spawn(move || {
                    let mut attempted: HashMap<Target, Instant> = HashMap::new();
                    while let Ok(target) = rx.recv() {
                        if nebula_settings::RawSettings::load().bool_on("ai_hooks") == Some(false) {
                            continue;
                        }
                        attempted.retain(|_, at| at.elapsed() < RETRY_AFTER);
                        if attempted.contains_key(&target) {
                            continue;
                        }
                        // Cache has a fixed bound even if custom launchers invent users.
                        if attempted.len() >= 32 {
                            attempted.clear();
                        }
                        attempted.insert(target.clone(), Instant::now());
                        if let Err(error) = target.install(Action::Automatic) {
                            log::warn!("ai_hook: WSL integration unavailable: {error}");
                        }
                    }
                })
                .ok()
                .map(|_| tx)
        })
        .as_ref()
}

pub(crate) fn setup_cli(distro: &str, user: Option<&str>, remove: bool) -> i32 {
    let target =
        Target { distro: Distribution::Name(distro.into()), user: user.map(str::to_owned) };
    match target.install(if remove { Action::Remove } else { Action::Install }) {
        Ok(()) => {
            println!(
                "{}",
                if remove {
                    "WSL hook integration removed."
                } else {
                    "WSL hook integration installed. Open a new Pebrel WSL terminal. Codex may require review in /hooks."
                }
            );
            0
        },
        Err(error) => {
            eprintln!("WSL hook integration: {error}");
            1
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn powershell_panes_forward_distinct_hook_tokens_before_entering_wsl() {
        let mut options = tty::Options {
            shell: Some(tty::Shell::new("pwsh.exe".into(), vec![])),
            ..Default::default()
        };
        options.env.insert("WSLENV".into(), "OTHER/p".into());
        prepare_pane(&mut options, false);
        assert!(!options.env.contains_key(remote::TOKEN_ENV));
        assert_eq!(options.env["WSLENV"], "OTHER/p");
        prepare_pane(&mut options, true);
        let first = options.env[remote::TOKEN_ENV].clone();
        assert_eq!(first.len(), 32);
        assert!(first.bytes().all(|b| b.is_ascii_hexdigit()));
        prepare_pane(&mut options, true);
        assert_ne!(options.env[remote::TOKEN_ENV], first);
        assert_eq!(options.env["WSLENV"], format!("OTHER/p:{}", remote::TOKEN_ENV));
    }

    #[test]
    fn nested_setup_follows_the_launched_guest_and_skips_management_commands() {
        use clap::Parser as _;
        let id = "{e63d9aa1-1234-4fac-8cdb-0123456789ab}";
        for (arguments, expected) in [
            (vec![], Some(("Default", None))),
            (
                vec!["--distribution", "Dev Guest", "-u", "alice"],
                Some(("Dev Guest", Some("alice"))),
            ),
            (
                vec!["--distribution=Dev", "--user=guest", "--exec", "/bin/codex", "-d", "other"],
                Some(("Dev", Some("guest"))),
            ),
            (vec!["-e", "/bin/bash", "-lc", "codex"], Some(("Default", None))),
            (vec!["--exec", "true"], None),
            (vec!["--list", "--verbose"], None),
            (vec!["--shutdown"], None),
            (vec!["--unregister", "Old"], None),
            (vec!["--distribution-id", id], Some((id, None))),
            (vec!["--system"], None),
        ] {
            let parsed = crate::cli::Options::try_parse_from(
                ["pebrel", "prepare-wsl-hooks", "--"].into_iter().chain(arguments.iter().copied()),
            )
            .unwrap();
            let Some(crate::cli::Subcommands::PrepareWslHooks { args }) = parsed.subcommands else {
                panic!("unexpected command")
            };
            assert_eq!(args, arguments);
            let target = Target::nested(&args, || Some("Default".into()));
            assert_eq!(
                target.as_ref().map(|t| {
                    let (Distribution::Name(value) | Distribution::Id(value)) = &t.distro;
                    (value.as_str(), t.user.as_deref())
                }),
                expected
            );
        }
    }

    #[test]
    fn direct_setup_handles_management_system_and_distribution_ids_before_background_install() {
        let shell = |args: &[&str]| {
            tty::Shell::new("wsl.exe".into(), args.iter().copied().map(str::to_owned).collect())
        };
        let id = "{e63d9aa1-1234-4fac-8cdb-0123456789ab}";
        for args in [
            &["--shutdown"][..],
            &["--list", "--verbose"],
            &["-d", "Dev", "--terminate", "Other"],
            &["--system", "-d", "Dev"],
            &["-d", "Dev", "--system", "--exec", "codex"],
            &["--distribution-id"],
        ] {
            assert!(Target::from_shell(&shell(args)).is_none(), "{args:?}");
            assert!(Target::nested(shell(args).args(), || panic!("unexpected default")).is_none());
        }
        for args in [
            vec!["--distribution-id", id, "-u", "alice"],
            vec![id, "~", "--user=alice", "--exec", "codex", "--shutdown"],
        ] {
            let shell = shell(&args);
            for target in [
                Target::from_shell(&shell),
                Target::nested(shell.args(), || panic!("unexpected default")),
            ] {
                let command = target.unwrap().command();
                let args: Vec<_> = command.get_args().map(|arg| arg.to_str().unwrap()).collect();
                assert_eq!(
                    args,
                    [
                        "--distribution-id",
                        id,
                        "--user",
                        "alice",
                        "--exec",
                        "sh",
                        "-lc",
                        "exec python3 -"
                    ]
                );
            }
        }
        let custom = shell(&["-d", "Team", "--exec", "custom", "--system"]);
        assert_eq!(Target::from_shell(&custom).unwrap().distro, Distribution::Name("Team".into()));
        assert!(Target::nested(custom.args(), || panic!("unexpected default")).is_none());
    }

    #[test]
    fn setup_targets_the_same_distribution_and_user_without_changing_the_shell() {
        let shell = tty::Shell::new(
            "wsl.exe".into(),
            vec![
                "-d".into(),
                "Debian custom".into(),
                "-u".into(),
                "alice".into(),
                "--cd".into(),
                "/work/my project".into(),
            ],
        );
        let target = Target::from_shell(&shell).unwrap();
        let command = target.command();
        let args: Vec<_> =
            command.get_args().map(|arg| arg.to_string_lossy().into_owned()).collect();
        assert_eq!(
            args,
            [
                "--distribution",
                "Debian custom",
                "--user",
                "alice",
                "--exec",
                "sh",
                "-lc",
                "exec python3 -"
            ]
        );
        assert_eq!(shell.args()[4..], ["--cd", "/work/my project"]);
        assert!(Target::from_shell(&tty::Shell::new("pwsh.exe".into(), vec![])).is_none());
        // Same detector as every other WSL rule: an unquoted spaced path is still WSL.
        let spaced = tty::Shell::new(r"C:\Program Files\WSL\wsl.exe".into(), shell.args().to_vec());
        assert!(Target::from_shell(&spaced).is_some());
    }
}
