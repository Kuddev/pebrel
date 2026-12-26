//! Startup aliases and platform compatibility for local terminal environments.

/// Windows child environments identify names without ASCII case distinctions.
/// Unix launch adapters retain distinct names such as `PATH` and `Path`.
pub(crate) const fn names_case_insensitive() -> bool {
    cfg!(windows)
}

/// Preserve a direct program's argument vector at the native PTY boundary.
pub(crate) fn prepare_literal_command(options: &mut pebrel_terminal::tty::Options) {
    prepare_local_pty_mode(options, true);
}

/// Refresh local pane environments before adding identity and other pane overrides.
pub(crate) fn prepare_local_pty(options: &mut pebrel_terminal::tty::Options) {
    prepare_local_pty_mode(options, false);
}

fn prepare_local_pty_mode(options: &mut pebrel_terminal::tty::Options, literal: bool) {
    #[cfg(windows)]
    {
        if literal {
            options.escape_args = true;
        }
        // 同一次启动共用设置快照，避免重复读盘或两次读取间设置变化。
        let settings = pebrel_settings::RuntimeSettings::load();
        super::launch_directory::prepare_wsl(options, settings.startup_directory.as_deref());
        if !literal {
            super::shell::prepare_startup_directory(options);
        }
        prepare_windows_local_pty(options, settings.refresh_environment);
        // Both Windows shells use this adapter after environment refresh. New
        // panes get the selected protocol; existing processes remain unchanged.
        if crate::ssh_proxy::apply_saved_terminal_proxy_env(&mut options.env, &settings) {
            let inherited =
                if options.env_is_complete { None } else { std::env::var("WSLENV").ok() };
            crate::ssh_proxy::forward_terminal_proxy_to_wsl(&mut options.env, inherited.as_deref());
        }
    }
    #[cfg(not(windows))]
    let _ = (options, literal);
}

#[cfg(windows)]
fn prepare_windows_local_pty(options: &mut pebrel_terminal::tty::Options, refresh: bool) {
    if refresh && let Err(error) = pebrel_terminal::tty::refresh_environment(options) {
        log::warn!("Could not refresh the Windows environment for a new pane: {error}");
    }
    let inherited_override =
        !options.env_is_complete && std::env::var_os(GROK_LEGACY_CONSOLE).is_some();
    apply_local_console_defaults(options, inherited_override);
    keep_complete_search_environment(options);
}

#[cfg(windows)]
fn keep_complete_search_environment(options: &mut pebrel_terminal::tty::Options) {
    // Later pane setup normally falls back to the process PATH and WSLENV
    // when the map is a delta. In a refreshed snapshot absence is authoritative:
    // an old parent value must not resurrect tools or WSL forwarding rules.
    if options.env_is_complete {
        for name in ["PATH", "WSLENV"] {
            if !options.env.keys().any(|key| key.eq_ignore_ascii_case(name)) {
                options.env.insert(name.into(), String::new());
            }
        }
    }
}

#[cfg(windows)]
const GROK_LEGACY_CONSOLE: &str = "GROK_FORCE_LEGACY_CONSOLE";

#[cfg(windows)]
fn apply_local_console_defaults(
    options: &mut pebrel_terminal::tty::Options,
    inherited_override: bool,
) {
    // The refreshed, complete environment is captured before the GPUI spawn
    // calls tty::setup_env(). Updating the parent later cannot change that
    // snapshot. Advertise our actual capabilities in the child environment,
    // including Explorer launches with no parent terminal. Keep explicit values.
    for (name, value) in [("TERM", "xterm-256color"), ("COLORTERM", "truecolor")] {
        if !options.env.keys().any(|key| key.eq_ignore_ascii_case(name)) {
            let inherited = if options.env_is_complete { None } else { std::env::var(name).ok() };
            options.env.insert(name.to_owned(), inherited.unwrap_or_else(|| value.to_owned()));
        }
    }
    // Grok 1.0.25 treats unknown terminal identities on Windows as legacy consoles and
    // omits its Braille logo. Keep our real identity and use its capability override.
    // Remove this default when Grok recognizes Pebrel's terminal capabilities.
    // A complete refreshed environment is authoritative, including deleted keys.
    if (!options.env_is_complete && inherited_override)
        || options.env.keys().any(|name| name.eq_ignore_ascii_case(GROK_LEGACY_CONSOLE))
    {
        return;
    }
    options.env.insert(GROK_LEGACY_CONSOLE.to_owned(), "0".to_owned());
}

/// Must run before any threads start: environment mutation is process-global.
pub unsafe fn import_environment_aliases() {
    for (name, value) in environment_aliases(std::env::vars_os().collect()) {
        unsafe { std::env::set_var(name, value) };
    }
}

pub(crate) fn environment_aliases(
    variables: Vec<(std::ffi::OsString, std::ffi::OsString)>,
) -> Vec<(String, std::ffi::OsString)> {
    let mut aliases = Vec::new();
    for (name, value) in &variables {
        let Some(name) = name.to_str() else { continue };
        let canonical = if cfg!(windows) { name.to_ascii_uppercase() } else { name.to_owned() };
        let name = canonical.as_str();
        if let Some(suffix) = name.strip_prefix("PEBREL_") {
            if configuration_override(suffix) && value.is_empty() {
                continue;
            }
            aliases.push((format!("NEBULA_{suffix}"), value.clone()));
        } else if let Some(suffix) = name.strip_prefix("NEBULA_") {
            if configuration_override(suffix) && value.is_empty() {
                continue;
            }
            let current = format!("PEBREL_{suffix}");
            if !variables.iter().any(|(name, value)| {
                name.to_str().is_some_and(|name| {
                    let matches = if cfg!(windows) {
                        name.eq_ignore_ascii_case(&current)
                    } else {
                        name == current
                    };
                    matches && !(configuration_override(suffix) && value.is_empty())
                })
            }) {
                aliases.push((current, value.clone()));
            }
        }
    }
    aliases
}

fn configuration_override(suffix: &str) -> bool {
    matches!(suffix, "CONFIG_DIR" | "CONFIG_FILE" | "GPUI_CONFIG")
}

#[cfg(test)]
mod tests {
    #[test]
    fn explicit_program_keeps_its_requested_unc_working_directory() {
        let directory = std::path::PathBuf::from(r"\\wsl.localhost\Ubuntu\home\guest");
        let mut options = pebrel_terminal::tty::Options {
            shell: Some(pebrel_terminal::tty::Shell::new(
                "powershell.exe".into(),
                vec!["-NoProfile".into(), "-Command".into(), "pwd".into()],
            )),
            working_directory: Some(directory.clone()),
            ..Default::default()
        };
        #[cfg(windows)]
        let mut legacy = options.clone();
        super::prepare_literal_command(&mut options);
        assert_eq!(options.working_directory, Some(directory));
        #[cfg(windows)]
        {
            assert!(options.escape_args);
            super::prepare_local_pty(&mut legacy);
            if let Some(home) = super::super::dirs::home_dir() {
                assert_eq!(legacy.working_directory, Some(home));
            }
        }
    }

    #[cfg(windows)]
    #[test]
    fn inherited_environment_reaches_a_real_child_with_pane_overrides() {
        const PROBE: &str = "PEBREL_INHERITED_ENVIRONMENT_PROBE";
        const SENTINEL: &str = "C:\\pebrel-parent-path-only;";
        if std::env::var_os(PROBE).is_some() {
            let mut options = pebrel_terminal::tty::Options {
                env: [("PEBREL_PANE_VALUE".into(), "pane-override".into())].into_iter().collect(),
                ..Default::default()
            };
            super::prepare_windows_local_pty(&mut options, false);
            assert!(!options.env_is_complete, "the parent environment must remain inherited");
            let system = std::env::var_os("SystemRoot").unwrap();
            let command = std::path::Path::new(&system)
                .join("System32/WindowsPowerShell/v1.0/powershell.exe");
            let output = std::process::Command::new(command)
                .args([
                    "-NoProfile",
                    "-Command",
                    "[Console]::WriteLine($env:PATH); [Console]::WriteLine($env:PEBREL_PANE_VALUE)",
                ])
                .envs(options.env)
                .output()
                .unwrap();
            assert!(output.status.success());
            let output = String::from_utf8(output.stdout).unwrap();
            let mut lines = output.lines();
            let path = std::env::var("PATH").unwrap();
            assert!(path.starts_with(SENTINEL));
            assert_eq!(lines.next(), Some(path.as_str()));
            assert_eq!(lines.next(), Some("pane-override"));
            return;
        }
        let output = std::process::Command::new(std::env::current_exe().unwrap())
            .args([
                "--exact",
                "platform::environment::tests::inherited_environment_reaches_a_real_child_with_pane_overrides",
                "--nocapture",
            ])
            .env(PROBE, "1")
            .env("PATH", format!("{SENTINEL}{}", std::env::var("PATH").unwrap()))
            .env("PEBREL_PANE_VALUE", "parent-value")
            .output()
            .unwrap();
        assert!(output.status.success(), "{}", String::from_utf8_lossy(&output.stderr));
    }

    #[cfg(windows)]
    #[test]
    fn refreshed_snapshot_does_not_revive_removed_search_paths_during_pane_setup() {
        let mut options = pebrel_terminal::tty::Options::default();
        super::keep_complete_search_environment(&mut options);
        assert!(options.env.is_empty(), "a delta still inherits the parent");
        options.env_is_complete = true;
        super::keep_complete_search_environment(&mut options);
        assert_eq!(options.env["WSLENV"], "");
        assert_eq!(options.env["PATH"], "");
        crate::agent_env::apply(&mut options.env, 9);
        let bin = std::path::PathBuf::from(&options.env[crate::agent_env::BIN_DIR_ENV]);
        assert_eq!(std::env::split_paths(&options.env["PATH"]).collect::<Vec<_>>(), [bin]);
        let once = options.clone();
        super::keep_complete_search_environment(&mut options);
        crate::agent_env::apply(&mut options.env, 9);
        assert!(options == once, "repeated setup changed the pane environment");

        options.env =
            [("Path".into(), r"C:\tools".into()), ("WslEnv".into(), "KEEP/p".into())].into();
        let explicit = options.clone();
        super::keep_complete_search_environment(&mut options);
        assert_eq!(options, explicit);
    }

    #[cfg(windows)]
    #[test]
    fn local_terminal_defaults_enable_grok_unicode_without_changing_identity() {
        let mut options = pebrel_terminal::tty::Options {
            env: [("TERM_PROGRAM", "pebrel"), ("WSLENV", "KEEP/p")]
                .into_iter()
                .map(|(name, value)| (name.to_owned(), value.to_owned()))
                .collect(),
            env_is_complete: true,
            ..Default::default()
        };
        super::apply_local_console_defaults(&mut options, false);
        assert_eq!(options.env[super::GROK_LEGACY_CONSOLE], "0");
        assert_eq!(options.env["TERM_PROGRAM"], "pebrel");
        assert_eq!(options.env["WSLENV"], "KEEP/p");
        assert!(!options.env.contains_key("WT_SESSION"));
        let once = options.clone();
        super::apply_local_console_defaults(&mut options, false);
        assert_eq!(options, once);
    }

    #[cfg(windows)]
    #[test]
    fn local_terminal_defaults_preserve_explicit_grok_overrides_case_insensitively() {
        for name in [super::GROK_LEGACY_CONSOLE, "grok_force_legacy_console"] {
            for value in ["1", "true", "0", "false", ""] {
                let mut options = pebrel_terminal::tty::Options {
                    env: [
                        (name.to_owned(), value.to_owned()),
                        ("TERM".to_owned(), "xterm-256color".to_owned()),
                        ("COLORTERM".to_owned(), "truecolor".to_owned()),
                    ]
                    .into_iter()
                    .collect(),
                    env_is_complete: true,
                    ..Default::default()
                };
                let original = options.clone();
                super::apply_local_console_defaults(&mut options, false);
                assert_eq!(options, original);
            }
        }
    }

    #[cfg(windows)]
    #[test]
    fn inherited_grok_override_only_applies_to_incomplete_environments() {
        let mut options = pebrel_terminal::tty::Options::default();
        super::apply_local_console_defaults(&mut options, true);
        assert!(!options.env.contains_key(super::GROK_LEGACY_CONSOLE));

        // A successful refresh can remove a stale value from the parent's registry
        // snapshot. Do not resurrect it when the new complete environment omits it.
        options.env_is_complete = true;
        super::apply_local_console_defaults(&mut options, true);
        assert_eq!(options.env[super::GROK_LEGACY_CONSOLE], "0");

        let mut fallback = pebrel_terminal::tty::Options::default();
        super::apply_local_console_defaults(&mut fallback, false);
        assert_eq!(fallback.env[super::GROK_LEGACY_CONSOLE], "0");
        assert!(!fallback.env_is_complete);
    }

    #[cfg(windows)]
    #[test]
    fn complete_explorer_environment_advertises_truecolor_to_the_child_process() {
        let mut options = pebrel_terminal::tty::Options {
            env: std::env::vars()
                .filter(|(name, _)| {
                    !["TERM", "COLORTERM", "WT_SESSION", "TERM_PROGRAM"]
                        .iter()
                        .any(|key| name.eq_ignore_ascii_case(key))
                })
                .collect(),
            env_is_complete: true,
            ..Default::default()
        };
        options.env.insert("TERM_PROGRAM".into(), "pebrel".into());
        super::apply_local_console_defaults(&mut options, false);
        assert_eq!(options.env["TERM"], "xterm-256color");
        assert_eq!(options.env["COLORTERM"], "truecolor");
        assert!(!options.env.contains_key("WT_SESSION"));
        // Match the complete-environment child launch, independent of the test
        // runner's terminal. Read the variables from the actual child.
        let system = std::env::var_os("SystemRoot").unwrap();
        let command =
            std::path::Path::new(&system).join("System32/WindowsPowerShell/v1.0/powershell.exe");
        let output = std::process::Command::new(command)
            .args([
                "-NoProfile",
                "-Command",
                "[Console]::WriteLine(\"$env:TERM $env:COLORTERM $env:TERM_PROGRAM\")",
            ])
            .env_clear()
            .env("SystemRoot", system)
            .envs(&options.env)
            .output()
            .unwrap();
        assert!(
            output.status.success(),
            "status={}, stderr={}",
            output.status,
            String::from_utf8_lossy(&output.stderr)
        );
        assert_eq!(
            String::from_utf8(output.stdout).unwrap().trim(),
            "xterm-256color truecolor pebrel"
        );
    }

    #[cfg(windows)]
    #[test]
    fn color_capability_defaults_preserve_explicit_overrides() {
        let mut options = pebrel_terminal::tty::Options {
            env: [
                ("term", "dumb"),
                ("ColorTerm", "24bit"),
                ("NO_COLOR", "1"),
                ("FORCE_COLOR", "0"),
            ]
            .into_iter()
            .map(|(key, value)| (key.into(), value.into()))
            .collect(),
            env_is_complete: true,
            ..Default::default()
        };
        super::apply_local_console_defaults(&mut options, false);
        assert_eq!(options.env["term"], "dumb");
        assert_eq!(options.env["ColorTerm"], "24bit");
        assert_eq!(options.env["NO_COLOR"], "1");
        assert_eq!(options.env["FORCE_COLOR"], "0");
        assert!(!options.env.contains_key("TERM") && !options.env.contains_key("COLORTERM"));
    }

    #[cfg(windows)]
    #[test]
    fn refreshed_local_terminal_preserves_the_pane_grok_override() {
        let mut options = pebrel_terminal::tty::Options {
            env: [("grok_force_legacy_console".to_owned(), "1".to_owned())].into_iter().collect(),
            ..Default::default()
        };
        super::prepare_local_pty(&mut options);
        let overrides: Vec<_> = options
            .env
            .iter()
            .filter(|(name, _)| name.eq_ignore_ascii_case(super::GROK_LEGACY_CONSOLE))
            .collect();
        assert_eq!(overrides.len(), 1);
        assert_eq!(overrides[0].1, "1");
    }

    #[cfg(not(windows))]
    #[test]
    fn local_terminal_preparation_preserves_non_windows_environments() {
        let mut options = pebrel_terminal::tty::Options {
            env: [("TERM_PROGRAM".to_owned(), "pebrel".to_owned())].into_iter().collect(),
            ..Default::default()
        };
        let original = options.clone();
        super::prepare_local_pty(&mut options);
        assert_eq!(options, original);
    }

    #[test]
    fn environment_aliases_preserve_legacy_inputs_and_prefer_explicit_pebrel_values() {
        let aliases = super::environment_aliases(
            [
                ("NEBULA_CONFIG_DIR", "legacy"),
                ("PEBREL_CONFIG_DIR", "current"),
                ("NEBULA_PANE_REMOTE", "1"),
                ("OTHER_TOOL", "unchanged"),
            ]
            .into_iter()
            .map(|(name, value)| (name.into(), value.into()))
            .collect(),
        );
        assert_eq!(
            aliases,
            vec![
                ("NEBULA_CONFIG_DIR".to_owned(), "current".into()),
                ("PEBREL_PANE_REMOTE".to_owned(), "1".into()),
            ]
        );
    }

    #[test]
    fn empty_configuration_overrides_fall_back_without_reopening_an_empty_hook_scope() {
        let aliases = super::environment_aliases(
            [
                ("PEBREL_CONFIG_DIR", ""),
                ("NEBULA_CONFIG_DIR", "legacy-config"),
                ("PEBREL_CONFIG_FILE", ""),
                ("NEBULA_CONFIG_FILE", "legacy.toml"),
                ("PEBREL_GPUI_CONFIG", ""),
                ("NEBULA_GPUI_CONFIG", "legacy-gpui.toml"),
                ("PEBREL_NOTIFY_PIPE", ""),
                ("NEBULA_NOTIFY_PIPE", "stale-pipe"),
            ]
            .into_iter()
            .map(|(name, value)| (name.into(), value.into()))
            .collect(),
        );
        assert_eq!(
            aliases,
            vec![
                ("PEBREL_CONFIG_DIR".to_owned(), "legacy-config".into()),
                ("PEBREL_CONFIG_FILE".to_owned(), "legacy.toml".into()),
                ("PEBREL_GPUI_CONFIG".to_owned(), "legacy-gpui.toml".into()),
                ("NEBULA_NOTIFY_PIPE".to_owned(), "".into()),
            ]
        );
    }
}
