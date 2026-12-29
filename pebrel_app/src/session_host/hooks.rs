//! One native hook listener per local PTY host, independent of UI attachment.
use std::collections::HashMap;
use std::io;
use std::path::Path;
use std::sync::{OnceLock, mpsc};

use pebrel_terminal::tty;

use crate::ai_hook::{
    self, AiHookEvent, HOOK_EXE_ENV, LEGACY_HOOK_EXE_ENV, LEGACY_PIPE_ENV, PIPE_ENV,
};

const LEGACY_TOKEN: &str = "NEBULA_REMOTE_HOOK_TOKEN";
const HELPERS: [&str; 2] = [HOOK_EXE_ENV, LEGACY_HOOK_EXE_ENV];
const PIPES: [&str; 2] = [PIPE_ENV, LEGACY_PIPE_ENV];

struct Listener {
    pipe: String,
    helper: String,
    inherited_token_hash: Option<String>,
}

static HOST: OnceLock<Listener> = OnceLock::new();

/// Called once on the host main thread before transport or PTY workers start.
pub(super) fn start() -> io::Result<mpsc::Receiver<AiHookEvent>> {
    if HOST.get().is_some() {
        return Err(io::ErrorKind::AlreadyExists.into());
    }
    // A refreshed Windows environment can include the same outer token in Create.
    let inherited_token_hash =
        std::env::var(ai_hook::remote::TOKEN_ENV).ok().map(|s| ai_hook::remote::digest(&s));
    for name in [PIPE_ENV, LEGACY_PIPE_ENV, ai_hook::remote::TOKEN_ENV, LEGACY_TOKEN] {
        // SAFETY: the host is still single-threaded.
        unsafe { std::env::remove_var(name) };
    }
    let events = ai_hook::spawn_gpui_server();
    // A failed bind drops the sender. No pane exists yet to send a valid hook.
    if let Err(mpsc::TryRecvError::Disconnected) = events.try_recv() {
        return Err(io::ErrorKind::AddrNotAvailable.into());
    }
    let mut env = HashMap::new();
    ai_hook::apply_child_environment(&mut env);
    // Windows publishes process variables. Prefer an explicit child value,
    // even if empty, over an endpoint inherited by a nested launch.
    for key in [PIPE_ENV, HOOK_EXE_ENV] {
        env.entry(key.into()).or_insert_with(|| std::env::var(key).unwrap_or_default());
    }
    let pipe = env.remove(PIPE_ENV).filter(|s| !s.is_empty()).ok_or(io::ErrorKind::NotConnected)?;
    let helper = env.remove(HOOK_EXE_ENV).unwrap_or_default();
    HOST.set(Listener { pipe, helper, inherited_token_hash })
        .map_err(|_| io::ErrorKind::AlreadyExists)?;
    Ok(events)
}

pub(super) fn apply(options: &mut tty::Options) -> io::Result<()> {
    let host = HOST.get().ok_or(io::ErrorKind::NotConnected)?;
    host.configure(&mut options.env, crate::platform::environment::names_case_insensitive());
    Ok(())
}

impl Listener {
    fn configure(&self, env: &mut HashMap<String, String>, windows: bool) {
        let matches = |k: &str, name: &str| k == name || windows && k.eq_ignore_ascii_case(name);
        // A Windows host runs from a private copy without the installed helper.
        // Prefer the launching UI's executable, including the stable AppImage path.
        let helper = HELPERS
            .iter()
            .filter_map(|name| {
                env.get(*name).or_else(|| env.iter().find(|(k, _)| matches(k, name)).map(|p| p.1))
            })
            .chain([&self.helper])
            .find(|value| Path::new(value).is_absolute() && Path::new(value).is_file())
            .cloned()
            .unwrap_or_default();
        env.retain(|k, value| {
            if matches(k, ai_hook::remote::TOKEN_ENV) {
                return windows
                    && k == ai_hook::remote::TOKEN_ENV
                    && self
                        .inherited_token_hash
                        .as_ref()
                        .is_none_or(|hash| *hash != ai_hook::remote::digest(value));
            }
            !matches(k, LEGACY_TOKEN) && !PIPES.into_iter().chain(HELPERS).any(|n| matches(k, n))
        });
        for key in PIPES {
            env.insert(key.into(), self.pipe.clone());
        }
        for key in HELPERS {
            env.insert(key.into(), helper.clone());
        }
    }
}

fn validate(event: &AiHookEvent, pane: u64) -> io::Result<()> {
    if pane == 0
        || event.pane != Some(pane)
        || event.attention.as_ref().is_some_and(|a| a.pane_id != Some(pane))
    {
        return Err(io::ErrorKind::InvalidData.into());
    }
    Ok(())
}

pub(super) fn encode(event: &AiHookEvent) -> io::Result<Vec<u8>> {
    validate(event, event.pane.ok_or(io::ErrorKind::InvalidInput)?)?;
    serde_json::to_vec(event).map_err(|_| io::ErrorKind::InvalidData.into())
}

pub(super) fn decode(bytes: &[u8], pane_id: u64) -> io::Result<AiHookEvent> {
    let event = serde_json::from_slice(bytes).map_err(|_| io::ErrorKind::InvalidData)?;
    validate(&event, pane_id)?;
    Ok(event)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_addressed_native_facts_cross_the_link() {
        let mut event = ai_hook::parse_remote_envelope(
            br#"pebrel-hook/1 source=codex codex_hooks=full process=remote
{"hook_event_name":"PermissionRequest","session_id":"thread","bridge_sequence":9,"token":"private"}"#,
            Some(7),
        ).unwrap();
        event.client_pid = Some(11);
        event.agent_pid = Some(12);
        event.remote_context = Some("private".into());
        event.truncated_output = Some("private".into());
        event.received_sequence = u64::MAX;
        let bytes = encode(&event).unwrap();
        let text = std::str::from_utf8(&bytes).unwrap();
        assert!(!text.contains("private") && !text.contains("received_sequence"));
        assert!(text.contains("[redacted]"));
        assert!(decode(&bytes, 8).is_err());
        let mut injected: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
        injected["received_sequence"] = u64::MAX.into();
        injected["remote_process"] = "foreign".into();
        let decoded = decode(&serde_json::to_vec(&injected).unwrap(), 7).unwrap();
        assert_eq!((decoded.client_pid, decoded.agent_pid), (Some(11), Some(12)));
        assert_eq!(decoded.codex_hooks, event.codex_hooks);
        assert_eq!(decoded.session_id, event.session_id);
        assert_eq!(decoded.bridge_sequence, Some(9));
        assert!(decoded.remote_process.is_none() && decoded.remote_context.is_none());
        assert!(decoded.truncated_output.is_none());
        assert!(decoded.received_sequence < decode(&bytes, 7).unwrap().received_sequence);
        event.attention.as_mut().unwrap().pane_id = Some(8);
        assert!(encode(&event).is_err());
        assert!(decode(&serde_json::to_vec(&event).unwrap(), 7).is_err());
        event.pane = None;
        assert!(encode(&event).is_err());
    }

    #[test]
    fn hosted_aliases_keep_the_installed_helper_and_isolate_the_pipe() {
        let installed = std::env::current_exe().unwrap().display().to_string();
        for windows in [false, true] {
            let mut host = Listener {
                pipe: "host".into(),
                helper: String::new(),
                inherited_token_hash: Some(ai_hook::remote::digest("outer")),
            };
            let mut env = HashMap::from([
                (PIPE_ENV.into(), "ui".into()),
                ("nebula_notify_pipe".into(), "outer".into()),
                (LEGACY_HOOK_EXE_ENV.into(), installed.clone()),
                (LEGACY_TOKEN.into(), "outer".into()),
                (ai_hook::remote::TOKEN_ENV.into(), "pane".into()),
            ]);
            host.configure(&mut env, windows);
            assert!(PIPES.iter().all(|k| env[*k] == "host"));
            assert_eq!(env.contains_key("nebula_notify_pipe"), !windows);
            assert!(!env.contains_key(LEGACY_TOKEN));
            assert_eq!(env.contains_key(ai_hook::remote::TOKEN_ENV), windows);
            assert!(HELPERS.iter().all(|k| env[*k] == installed));
            host.helper = installed.clone();
            env.insert(ai_hook::remote::TOKEN_ENV.into(), "outer".into());
            env.insert(HOOK_EXE_ENV.into(), format!("{installed}.missing"));
            env.remove(LEGACY_HOOK_EXE_ENV);
            host.configure(&mut env, windows);
            assert!(!env.contains_key(ai_hook::remote::TOKEN_ENV));
            assert!(HELPERS.iter().all(|k| env[*k] == installed));
        }
    }
}
