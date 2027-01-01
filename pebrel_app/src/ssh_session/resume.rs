//! Pane-owned remote recovery. Probes use separate exec channels, never interactive input.
use std::sync::{Arc, Mutex, OnceLock, Weak};
use std::time::Duration;

use serde::{Deserialize, Serialize};
use tokio::sync::Semaphore;

use super::{ClientSession, SharedSession, SshEventHost, exec};

mod identity;
pub(super) use identity::{IdentityInput, PtyIdentity};
mod activity;
pub use activity::TmuxActivity;
mod local;
pub(crate) use local::{LocalProbeOutcome, probe_local};

const BUDGET: Duration = Duration::from_secs(3);
const POLL: Duration = Duration::from_secs(2);
const MAX_POLL_BACKOFF: Duration = Duration::from_secs(30);
const CLIENT_FORMAT: &str =
    "#{client_tty}\t#{session_id}\t#{session_created}:#{pid}\t#{window_id}\t#{pane_id}";

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
struct Endpoint {
    executable: String,
    socket: String,
}

impl Default for Endpoint {
    fn default() -> Self {
        Self { executable: "tmux".into(), socket: String::new() }
    }
}

impl Endpoint {
    fn is_valid(&self) -> bool {
        (self.executable == "tmux" || valid_path(&self.executable))
            && (self.socket.is_empty() || valid_path(&self.socket))
    }

    fn is_valid_tmux_executable(&self) -> bool {
        self.executable == "tmux"
            || (valid_path(&self.executable) && self.executable.rsplit('/').next() == Some("tmux"))
    }

    fn command(&self) -> String {
        let mut command = format!("{} -u", quote(&self.executable));
        if !self.socket.is_empty() {
            command.push_str(&format!(" -S {}", quote(&self.socket)));
        }
        command
    }

    /// Launch command for persisted recovery targets: always resolve `tmux`
    /// from the trusted environment rather than executing a saved path.
    fn trusted_command(&self) -> String {
        let mut command = "tmux -u".to_owned();
        if !self.socket.is_empty() {
            command.push_str(&format!(" -S {}", quote(&self.socket)));
        }
        command
    }

    fn parse(text: &str) -> Vec<Self> {
        let mut endpoints = Vec::new();
        for line in text.lines().take(64) {
            let Some((executable, socket)) = line.split_once('\t') else { continue };
            if valid_path(executable) && valid_path(socket) {
                let endpoint = Self { executable: executable.into(), socket: socket.into() };
                if !endpoints.contains(&endpoint) {
                    endpoints.push(endpoint);
                }
            }
            if endpoints.len() == 32 {
                break;
            }
        }
        endpoints
    }
}

/// Validated metadata from this pane's PTY; persists per-pane for cold recovery.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ResumeTarget {
    endpoint: Endpoint,
    session: String,
    identity: String,
    window: String,
    pane: String,
}

impl ResumeTarget {
    pub(crate) fn is_valid(&self) -> bool {
        let Some((created, pid)) = self.identity.split_once(':') else { return false };
        self.endpoint.is_valid()
            && id(&self.session, '$')
            && digits(created)
            && digits(pid)
            && id(&self.window, '@')
            && id(&self.pane, '%')
    }

    /// Stricter validation for persisted targets restored from disk: requires
    /// the executable basename to be `tmux`.
    pub(crate) fn is_valid_persisted(&self) -> bool {
        self.is_valid() && self.endpoint.is_valid_tmux_executable()
    }

    fn parse(output: &str, tty: &str, endpoint: &Endpoint) -> Option<Self> {
        let mut matching = output.lines().filter_map(|line| {
            let fields: Vec<_> = line.trim_end_matches('\r').split('\t').collect();
            if fields.len() != 5 || fields[0] != tty {
                return None;
            }
            let (created, pid) = fields[2].split_once(':')?;
            if !id(fields[1], '$')
                || !digits(created)
                || !digits(pid)
                || !id(fields[3], '@')
                || !id(fields[4], '%')
            {
                return None;
            }
            Some(Self {
                endpoint: endpoint.clone(),
                session: fields[1].into(),
                identity: fields[2].into(),
                window: fields[3].into(),
                pane: fields[4].into(),
            })
        });
        let target = matching.next()?;
        matching.next().is_none().then_some(target)
    }

    pub(crate) fn attach_command(&self) -> Option<String> {
        if !self.is_valid_persisted() {
            return None;
        }
        Some(self.build_attach_command(&self.endpoint.trusted_command()))
    }

    fn build_attach_command(&self, command: &str) -> String {
        let session = quote(&self.session);
        let window = quote(&format!("{}:{}", self.session, self.window));
        let pane = quote(&format!("{}:{}.{}", self.session, self.window, self.pane));
        format!(
            "if [ \"$({command} display-message -p -t {session} '#{{session_created}}:#{{pid}}' 2>/dev/null)\" = {} ] && \
             {command} select-window -t {window} 2>/dev/null && \
             {command} select-pane -t {pane} 2>/dev/null; then \
             {command} attach-session -t {session}; fi",
            quote(&self.identity)
        )
    }

    fn attach(&self) -> String {
        format!("{}; ", self.build_attach_command(&self.endpoint.command()))
    }
}

#[cfg(test)]
impl ResumeTarget {
    /// A positively identified remote pane for consumer tests.
    pub(crate) fn sample() -> Self {
        Self::parse("/dev/pts/3\t$1\t100:200\t@3\t%4", "/dev/pts/3", &Endpoint::default())
            .expect("valid sample target")
    }
}

fn digits(value: &str) -> bool {
    !value.is_empty() && value.len() <= 20 && value.bytes().all(|byte| byte.is_ascii_digit())
}

fn id(value: &str, prefix: char) -> bool {
    value.strip_prefix(prefix).is_some_and(digits)
}

fn valid_path(value: &str) -> bool {
    value.starts_with('/') && value.len() <= 4096 && !value.chars().any(char::is_control)
}

fn quote(value: &str) -> String {
    format!("'{}'", value.replace('\'', "'\"'\"'"))
}

fn posix(script: &str) -> String {
    format!("sh -c {}", quote(script))
}

pub(super) const PROBE_REPLY: &str = "PEBREL_POSIX_2:'\"$\\ spaced";

pub(super) fn probe_command() -> String {
    // Some gateways acknowledge the outer PTY but run exec commands on the
    // asset without one. Check the target descriptors as well as shell quoting.
    posix(&format!(
        "test -t 0 && test -t 1 || exit 1; pebrel_probe={}; printf '%s' \"$pebrel_probe\"",
        quote(PROBE_REPLY)
    ))
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum ShellCapability {
    Posix,
    Ordinary,
    SingleChannel,
}

pub(super) async fn supported(
    session: &SharedSession,
    size: pebrel_terminal::event::WindowSize,
) -> std::io::Result<ShellCapability> {
    let probe = async {
        let channel = super::lifecycle::open_pty(session, size).await?;
        exec::capture_private_on_channel(channel, &probe_command(), &[], 8192).await
    };
    let reply = tokio::time::timeout(BUDGET, probe).await;
    if session.is_closed()
        || matches!(&reply, Ok(Err(error)) if matches!(
            error.downcast_ref::<russh::Error>(), Some(russh::Error::Disconnect | russh::Error::SendError)
        ))
    {
        return Err(std::io::Error::new(
            std::io::ErrorKind::ConnectionReset,
            "SSH connection ended during the shell capability probe",
        ));
    }
    Ok(match reply {
        Ok(Ok(reply)) if reply == PROBE_REPLY.as_bytes() => ShellCapability::Posix,
        Ok(Err(error))
            if matches!(
                error.downcast_ref::<russh::Error>(),
                Some(russh::Error::ChannelOpenFailure(_))
            ) =>
        {
            ShellCapability::SingleChannel
        },
        _ => ShellCapability::Ordinary,
    })
}

pub(super) fn startup(
    token: &str,
    bootstrap: Option<&str>,
    target: Option<&ResumeTarget>,
    cwd: Option<&str>,
) -> String {
    // tty prints "not a tty" when startup has no terminal, as reported for JumpServer direct
    // connections. The filter shows malformed markers verbatim, so send one only on success.
    let mut script = format!(
        "if pebrel_tty=$(tty 2>/dev/null); then \
         printf '\\036PEBREL_PTY_{token}=%s:%s\\037' \"$pebrel_tty\" \"$$\"; fi; "
    );
    if let Some(target) = target {
        script.push_str(&target.attach());
    }
    if let Some(path) = cwd.filter(|path| valid_path(path)) {
        script.push_str(&format!("cd {} 2>/dev/null || :; ", quote(path)));
    }
    script.push_str(&format!(
        "export NEBULA_REMOTE_HOOK_TOKEN={} NEBULA_PANE_REMOTE=1; ",
        quote(token)
    ));
    script.push_str(bootstrap.unwrap_or("exec \"${SHELL:-/bin/sh}\" -l"));
    posix(&script)
}

#[derive(Debug)]
enum QueryOutcome<T> {
    Ok(T),
    ChannelOpenFailed,
    Failed,
}

impl<T> QueryOutcome<T> {
    #[cfg(test)]
    fn into_option(self) -> Option<T> {
        match self {
            Self::Ok(value) => Some(value),
            Self::ChannelOpenFailed | Self::Failed => None,
        }
    }
}

struct SessionMonitorGate {
    session: Weak<ClientSession>,
    gate: Arc<Semaphore>,
}

/// Serialize background resume/tmux probes to at most one concurrent exec channel per
/// SSH transport so pooled panes never stampede OpenSSH's `MaxSessions` limit (#1287).
fn monitor_gate(session: &SharedSession) -> Arc<Semaphore> {
    static GATES: OnceLock<Mutex<Vec<SessionMonitorGate>>> = OnceLock::new();
    let table = GATES.get_or_init(|| Mutex::new(Vec::new()));
    let mut entries = table.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    entries.retain(|entry| entry.session.strong_count() > 0);
    let weak = Arc::downgrade(session);
    if let Some(existing) = entries.iter().find(|entry| Weak::ptr_eq(&entry.session, &weak)) {
        return existing.gate.clone();
    }
    let gate = Arc::new(Semaphore::new(1));
    entries.push(SessionMonitorGate { session: weak, gate: gate.clone() });
    gate
}

fn monitor_sleep_interval(base: Duration, open_failures: u32) -> Duration {
    if open_failures == 0 {
        return base;
    }
    let factor = 1u32 << open_failures.min(16);
    base.saturating_mul(factor).min(MAX_POLL_BACKOFF)
}

async fn query(session: &SharedSession, command: &str) -> QueryOutcome<String> {
    let Ok(outcome) = tokio::time::timeout(BUDGET, async {
        let channel = match session.channel_open_session().await {
            Ok(channel) => channel,
            Err(russh::Error::ChannelOpenFailure(_)) => return QueryOutcome::ChannelOpenFailed,
            Err(_) => return QueryOutcome::Failed,
        };
        let Ok(bytes) = exec::capture_private(channel, command).await else {
            return QueryOutcome::Failed;
        };
        match String::from_utf8(bytes) {
            Ok(text) => QueryOutcome::Ok(text),
            Err(_) => QueryOutcome::Failed,
        }
    })
    .await
    else {
        return QueryOutcome::Failed;
    };
    outcome
}

async fn client_at(
    session: &SharedSession,
    identity: &PtyIdentity,
    endpoint: &Endpoint,
) -> QueryOutcome<Option<ResumeTarget>> {
    let command = format!("{} list-clients -F {}", endpoint.command(), quote(CLIENT_FORMAT));
    match query(session, &posix(&command)).await {
        QueryOutcome::Ok(output) => {
            QueryOutcome::Ok(ResumeTarget::parse(&output, &identity.tty, endpoint))
        },
        QueryOutcome::ChannelOpenFailed => QueryOutcome::ChannelOpenFailed,
        QueryOutcome::Failed => QueryOutcome::Failed,
    }
}

/// What owns the pane's PTY in the foreground.
#[derive(Debug)]
enum Foreground {
    Shell,
    /// `None` when the client's server is outside this account's reach, for
    /// example when it runs under another account reached through sudo.
    Client(Option<ResumeTarget>),
}

async fn checkpoint(
    session: &SharedSession,
    identity: &PtyIdentity,
    endpoint: &Endpoint,
) -> QueryOutcome<Foreground> {
    // The PID and tty are learned on this exact channel, including when the transport is pooled.
    let command = posix(&format!(
        "ps -t {} -o pid= -o tty= -o comm=",
        quote(identity.tty.trim_start_matches("/dev/"))
    ));
    let processes = match query(session, &command).await {
        QueryOutcome::Ok(processes) => processes,
        QueryOutcome::ChannelOpenFailed => return QueryOutcome::ChannelOpenFailed,
        QueryOutcome::Failed => return QueryOutcome::Failed,
    };
    let Some(has_client) = identity.has_client(&processes) else {
        return QueryOutcome::Failed;
    };
    if !has_client {
        return QueryOutcome::Ok(Foreground::Shell);
    }
    match client_at(session, identity, endpoint).await {
        QueryOutcome::Ok(Some(target)) => {
            return QueryOutcome::Ok(Foreground::Client(Some(target)));
        },
        QueryOutcome::ChannelOpenFailed => return QueryOutcome::ChannelOpenFailed,
        QueryOutcome::Ok(None) | QueryOutcome::Failed => {},
    }
    let discovered = match query(session, &posix(include_str!("resume/discover.sh"))).await {
        QueryOutcome::Ok(discovered) => discovered,
        QueryOutcome::ChannelOpenFailed => return QueryOutcome::ChannelOpenFailed,
        QueryOutcome::Failed => return QueryOutcome::Ok(Foreground::Client(None)),
    };
    let mut found = None;
    for candidate in Endpoint::parse(&discovered).into_iter().filter(|value| value != endpoint) {
        match client_at(session, identity, &candidate).await {
            QueryOutcome::Ok(Some(target)) => {
                if found.is_some() {
                    // Two servers claim this client; neither can own the pane.
                    return QueryOutcome::Ok(Foreground::Client(None));
                }
                found = Some(target);
            },
            QueryOutcome::ChannelOpenFailed => return QueryOutcome::ChannelOpenFailed,
            QueryOutcome::Ok(None) | QueryOutcome::Failed => {},
        }
    }
    QueryOutcome::Ok(Foreground::Client(found))
}

pub(super) async fn monitor<H: SshEventHost>(
    session: &SharedSession,
    identity: Arc<Mutex<Option<PtyIdentity>>>,
    initial: Option<&ResumeTarget>,
    tmux_helper: Option<&str>,
    token: &str,
    events: &H,
) -> std::convert::Infallible {
    monitor_with_interval(session, identity, initial, tmux_helper, token, events, POLL).await
}

pub(super) async fn monitor_with_interval<H: SshEventHost>(
    session: &SharedSession,
    identity: Arc<Mutex<Option<PtyIdentity>>>,
    initial: Option<&ResumeTarget>,
    tmux_helper: Option<&str>,
    token: &str,
    events: &H,
    poll_interval: Duration,
) -> std::convert::Infallible {
    let mut endpoint = initial.map(|target| target.endpoint.clone()).unwrap_or_default();
    let mut open_failures = 0u32;
    let gate = monitor_gate(session);
    loop {
        let current = identity.lock().ok().and_then(|value| value.clone());
        if let Some(identity) = current
            && let Ok(Ok(_permit)) =
                tokio::time::timeout(BUDGET, gate.clone().acquire_owned()).await
        {
            match tokio::time::timeout(BUDGET, checkpoint(session, &identity, &endpoint)).await {
                Ok(QueryOutcome::Ok(foreground)) => {
                    events.ssh_multiplexer_client(matches!(foreground, Foreground::Client(_)));
                    // An unreachable server keeps the last positively identified target.
                    let target = match foreground {
                        Foreground::Shell => Some(None),
                        Foreground::Client(target) => target.map(Some),
                    };
                    let mut observed_open_failure = false;
                    if let Some(target) = target {
                        if let Some(target) = &target {
                            endpoint = target.endpoint.clone();
                        }
                        events.ssh_resume_target(target.clone());
                        match (target.as_ref(), tmux_helper) {
                            (Some(target), Some(helper)) => {
                                match activity::observe(session, &identity, target, helper, token)
                                    .await
                                {
                                    QueryOutcome::Ok(activity) => {
                                        events.ssh_tmux_activity(Some(activity));
                                    },
                                    QueryOutcome::ChannelOpenFailed => {
                                        observed_open_failure = true;
                                    },
                                    QueryOutcome::Failed => {},
                                }
                            },
                            _ => events.ssh_tmux_activity(None),
                        }
                    }
                    if observed_open_failure {
                        open_failures = open_failures.saturating_add(1);
                        super::pool::mark_saturated(session).await;
                    } else {
                        open_failures = 0;
                    }
                },
                Ok(QueryOutcome::ChannelOpenFailed) => {
                    open_failures = open_failures.saturating_add(1);
                    super::pool::mark_saturated(session).await;
                },
                Ok(QueryOutcome::Failed) | Err(_) => {},
            }
        }
        tokio::time::sleep(monitor_sleep_interval(poll_interval, open_failures)).await;
    }
}

#[cfg(test)]
mod tests;

#[cfg(test)]
mod acceptance;
