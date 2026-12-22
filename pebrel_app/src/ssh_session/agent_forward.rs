//! Forward a user-selected system agent only during a dedicated interactive shell.
//! A server-created agent channel has no originating shell identifier.

use std::io;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use russh::{Channel, ChannelOpenFailure, client};
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt};
use tokio::sync::watch;
use tokio::task::JoinSet;

use crate::platform::ssh_agent;

const MAX_CHANNELS: usize = 16;
const MAX_FRAME: usize = 256 * 1024;
const CONNECT_TIMEOUT: Duration = Duration::from_secs(2);
const IDLE_TIMEOUT: Duration = Duration::from_secs(120);
const REQUEST_TIMEOUT: Duration = Duration::from_secs(120);

/// Only `ShellChannel` holds the sender. Dropping it also cancels connections
/// already in progress, even if a pane-local file operation retains the handle.
#[derive(Clone, Default)]
pub(super) struct Gate(Arc<Mutex<Option<watch::Receiver<()>>>>);

impl Gate {
    pub(super) fn enable(&self) -> watch::Sender<()> {
        let (owner, lease) = watch::channel(());
        *self.0.lock().unwrap() = Some(lease);
        owner
    }

    fn active(&self) -> Option<watch::Receiver<()>> {
        let lease = self.0.lock().ok()?.clone()?;
        lease.has_changed().ok()?;
        Some(lease)
    }
}

/// Agent traffic has its own concurrency budget, independent of RemoteForward.
/// Dropping this transport-owned set aborts all outstanding channel tasks.
pub(super) struct Channels {
    gate: Gate,
    tasks: JoinSet<()>,
}

impl Channels {
    pub(super) fn new(gate: &Gate) -> Self {
        Self { gate: gate.clone(), tasks: JoinSet::new() }
    }

    pub(super) fn open(&mut self, channel: Channel<client::Msg>, reply: client::ChannelOpenHandle) {
        while self.tasks.try_join_next().is_some() {}
        // Dropping the handle is russh's nonblocking refusal. Waiting for space
        // on its bounded reply queue inside the packet handler can deadlock it.
        let Some(mut lease) = self.gate.active() else { return };
        if self.tasks.len() >= MAX_CHANNELS {
            return;
        }
        let Some(endpoint) = ssh_agent::ENDPOINTS
            .iter()
            .copied()
            .find(|endpoint| *endpoint != ssh_agent::Endpoint::Pageant)
        else {
            return;
        };
        self.tasks.spawn(async move {
            let connection = tokio::select! {
                biased;
                _ = lease.changed() => None,
                result = tokio::time::timeout(CONNECT_TIMEOUT, ssh_agent::connect(endpoint)) => {
                    result.ok().and_then(Result::ok)
                },
            };
            // Once started, complete the reply even if the shell closes while
            // it is queued. The lease is checked again before relaying any data.
            let Some(agent) = connection else {
                reply.reject(ChannelOpenFailure::ConnectFailed).await;
                return;
            };
            reply.accept().await;
            let _ = relay_scoped(lease, channel.into_stream(), agent.into_inner()).await;
        });
    }
}

async fn relay_scoped(
    mut lease: watch::Receiver<()>,
    remote: impl AsyncRead + AsyncWrite + Unpin,
    local: impl AsyncRead + AsyncWrite + Unpin,
) -> io::Result<()> {
    tokio::select! {
        biased;
        _ = lease.changed() => Ok(()),
        outcome = relay(remote, local) => outcome,
    }
}

// Relay bounded SSH agent frames in request/reply order. The local agent is
// still responsible for identity selection, approval and signing. Never accept
// remote requests to add, remove, lock or otherwise administer local keys.
async fn relay(
    mut remote: impl AsyncRead + AsyncWrite + Unpin,
    mut local: impl AsyncRead + AsyncWrite + Unpin,
) -> io::Result<()> {
    const REQUEST_IDENTITIES: u8 = 11;
    const SIGN_REQUEST: u8 = 13;
    const FAILURE: u8 = 5;
    let mut frame = Vec::new();
    loop {
        tokio::time::timeout(IDLE_TIMEOUT, read_frame(&mut remote, &mut frame)).await??;
        // Waiting for a request must not consume an interactive approval's budget.
        tokio::time::timeout(REQUEST_TIMEOUT, async {
            if matches!(frame[0], REQUEST_IDENTITIES | SIGN_REQUEST) {
                write_frame(&mut local, &frame).await?;
                read_frame(&mut local, &mut frame).await?;
                write_frame(&mut remote, &frame).await
            } else {
                write_frame(&mut remote, &[FAILURE]).await
            }
        })
        .await??;
    }
}

async fn read_frame(stream: &mut (impl AsyncRead + Unpin), frame: &mut Vec<u8>) -> io::Result<()> {
    let size = stream.read_u32().await? as usize;
    if !(1..=MAX_FRAME).contains(&size) {
        return Err(io::ErrorKind::InvalidData.into());
    }
    frame.resize(size, 0);
    stream.read_exact(frame).await?;
    Ok(())
}

async fn write_frame(stream: &mut (impl AsyncWrite + Unpin), frame: &[u8]) -> io::Result<()> {
    stream.write_u32(frame.len() as u32).await?;
    stream.write_all(frame).await?;
    stream.flush().await
}

#[cfg(test)]
mod tests;
