//! Bounded, in-memory observations of this SSH client's active remote pane.
use std::time::{Duration, Instant};

use serde::Deserialize;
use serde_json::json;

use super::{PtyIdentity, QueryOutcome, ResumeTarget, SharedSession, exec};

#[derive(Clone, Debug, Deserialize)]
pub struct TmuxActivity {
    pub(crate) context: String,
    pub(crate) command: String,
    pub(crate) title: String,
    argv: Vec<String>,
    pub(crate) screen: String,
    #[serde(skip, default = "Instant::now")]
    pub(crate) observed_at: Instant,
}

impl TmuxActivity {
    pub(crate) fn current(&self) -> bool {
        self.observed_at.elapsed() < Duration::from_secs(8)
    }

    pub(crate) fn program(&self) -> Option<String> {
        use crate::ai_agents::AgentKind;
        // Use the shared executable/launcher rules; observing a process does
        // not claim a prompt submission, a completed turn or a Hook identity.
        let command = self.argv.iter().map(|arg| super::quote(arg)).collect::<Vec<_>>().join(" ");
        let agent = AgentKind::parse(&self.command).or_else(|| AgentKind::parse_command(&command));
        agent.map(|agent| agent.slug().to_owned()).or_else(|| {
            (!self.command.is_empty() && !self.command.chars().any(char::is_control))
                .then(|| self.command.clone())
        })
    }
}

pub(super) async fn observe(
    session: &SharedSession,
    identity: &PtyIdentity,
    target: &ResumeTarget,
    helper: &str,
    token: &str,
) -> QueryOutcome<TmuxActivity> {
    let Ok(outcome) = tokio::time::timeout(super::BUDGET, async {
        let Ok(input) = serde_json::to_vec(&json!({
            "token": token,
            "tty": identity.tty,
            "pid": identity.pid,
            "executable": target.endpoint.executable,
            "socket": target.endpoint.socket,
            "session": target.session,
            "identity": target.identity,
            "window": target.window,
            "pane": target.pane,
        })) else {
            return QueryOutcome::Failed;
        };
        let channel = match session.channel_open_session().await {
            Ok(channel) => channel,
            Err(russh::Error::ChannelOpenFailure(_)) => return QueryOutcome::ChannelOpenFailed,
            Err(_) => return QueryOutcome::Failed,
        };
        let Ok(output) = exec::capture_private_input(channel, helper, &input, 256 * 1024).await
        else {
            return QueryOutcome::Failed;
        };
        let Ok(output) = std::str::from_utf8(&output) else {
            return QueryOutcome::Failed;
        };
        let Some(body) = output.lines().find_map(|line| line.strip_prefix("PEBREL_TMUX=")) else {
            return QueryOutcome::Failed;
        };
        let Ok(mut activity) = serde_json::from_str::<TmuxActivity>(body) else {
            return QueryOutcome::Failed;
        };
        if activity.context.len() != 64
            || !activity.context.bytes().all(|byte| byte.is_ascii_hexdigit())
            || activity.command.len() > 1024
            || activity.argv.len() > 3
            || activity.argv.iter().any(|arg| arg.len() > 16 * 1024)
            || activity.title.len() > 16 * 1024
            || activity.screen.len() > 128 * 1024
        {
            return QueryOutcome::Failed;
        }
        activity.observed_at = Instant::now();
        QueryOutcome::Ok(activity)
    })
    .await
    else {
        return QueryOutcome::Failed;
    };
    outcome
}
