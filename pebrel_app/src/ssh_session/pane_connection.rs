//! Pane-scoped authenticated transport for transcripts, completion and explicit local file intake.
//! It never resolves a changed alias or reauthenticates after its pane ends.
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Weak};
use std::time::Duration;

use tokio::sync::watch;

use super::{ClientSession, SessionError, SharedSession, exec};

#[derive(Clone)]
pub struct PaneConnection {
    session: Weak<ClientSession>,
    closed: watch::Receiver<bool>,
    generation: u64,
}

pub(super) struct PaneConnectionScope(watch::Sender<bool>);

impl PaneConnectionScope {
    pub(super) fn new(session: &SharedSession) -> (Self, PaneConnection) {
        Self::from_weak(Arc::downgrade(session))
    }

    fn from_weak(session: Weak<ClientSession>) -> (Self, PaneConnection) {
        // A new pane scope must never reuse a previous metadata snapshot, even on a shared transport.
        static NEXT: AtomicU64 = AtomicU64::new(1);
        let generation = NEXT.fetch_add(1, Ordering::Relaxed);
        let (sender, closed) = watch::channel(false);
        (Self(sender), PaneConnection { session, closed, generation })
    }
}

impl Drop for PaneConnectionScope {
    fn drop(&mut self) {
        self.0.send_replace(true);
    }
}

impl PaneConnection {
    #[cfg(test)]
    pub(crate) fn detached_for_test() -> (impl Drop, Self) {
        PaneConnectionScope::from_weak(Weak::new())
    }

    pub(super) fn generation(&self) -> u64 {
        self.generation
    }

    pub(super) fn completion_session(&self) -> Option<SharedSession> {
        self.session.upgrade().filter(|session| !self.scope_closed() && !session.is_closed())
    }

    pub(crate) fn same_scope(&self, other: &Self) -> bool {
        self.closed.same_channel(&other.closed)
    }

    pub(crate) fn scope_closed(&self) -> bool {
        *self.closed.borrow() || self.closed.has_changed().is_err()
    }

    pub(crate) async fn closed(&self) {
        let mut closed = self.closed.clone();
        while !*closed.borrow_and_update() {
            if closed.changed().await.is_err() {
                break;
            }
        }
    }

    pub(crate) async fn open_sftp(&self) -> Result<russh_sftp::client::SftpSession, SessionError> {
        let session = self
            .session
            .upgrade()
            .filter(|session| !session.is_closed())
            .ok_or("SSH pane connection closed")?;
        tokio::select! {
            biased;
            _ = self.closed() => Err("SSH pane owner closed".into()),
            result = tokio::time::timeout(Duration::from_secs(30), super::sftp_on_session(&session)) => {
                result.map_err(|_| "SSH file channel timed out")?
            },
        }
    }

    pub(crate) async fn capture(&self, script: &[u8]) -> Result<String, SessionError> {
        if *self.closed.borrow() {
            return Err("SSH transcript owner closed".into());
        }
        let session = self
            .session
            .upgrade()
            .filter(|session| !session.is_closed())
            .ok_or("SSH transcript connection closed")?;
        let mut closed = self.closed.clone();
        let budget = Duration::from_secs(5);
        // 只借用原 pane 的认证连接；换网/重连/关页后不去连接池寻找替代主机。
        tokio::select! {
            biased;
            _ = closed.changed() => Err("SSH transcript owner closed".into()),
            result = tokio::time::timeout(budget, async {
                let channel = session.channel_open_session().await?;
                exec::capture(channel, "python3 -", script, budget, "native transcript").await
            }) => result.map_err(|_| "SSH transcript read timed out")?,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ended_or_missing_owner_cannot_open_a_replacement_connection() {
        let (owner, reader) = PaneConnection::detached_for_test();
        let runtime = tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap();
        assert!(runtime.block_on(reader.capture(b"unreachable")).is_err());
        assert!(runtime.block_on(reader.open_sftp()).is_err());
        drop(owner);
        assert!(runtime.block_on(reader.capture(b"unreachable")).is_err());
        assert!(runtime.block_on(reader.open_sftp()).is_err());
    }
}
