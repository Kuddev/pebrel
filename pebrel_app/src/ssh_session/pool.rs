//! Cache authenticated transports which are available for additional SSH channels.

use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, OnceLock};

use tokio::sync::Mutex;

use super::{AcquiredSession, SharedSession};

/// Soft cap on concurrent interactive shells per pooled transport.
///
/// OpenSSH defaults to `MaxSessions 10`; keeping at most 6 shells on one transport
/// leaves headroom for serialized resume monitoring, SFTP, completion, and capability probes.
pub(super) const MAX_POOLED_SHELLS: usize = 6;

pub(super) struct ShellLease {
    active_shells: Arc<AtomicUsize>,
}

impl Drop for ShellLease {
    fn drop(&mut self) {
        self.active_shells.fetch_sub(1, Ordering::AcqRel);
    }
}

pub(super) struct PooledSession {
    pub(super) session: SharedSession,
    pub(super) destination: String,
    pub(super) id: u64,
    active_shells: Arc<AtomicUsize>,
    saturated: Arc<AtomicBool>,
}

impl PooledSession {
    pub(super) fn new(session: SharedSession, destination: String) -> Self {
        Self::with_counter(session, destination, Arc::new(AtomicUsize::new(0)))
    }

    fn with_counter(
        session: SharedSession,
        destination: String,
        active_shells: Arc<AtomicUsize>,
    ) -> Self {
        static NEXT: AtomicU64 = AtomicU64::new(1);
        Self {
            session,
            destination,
            id: NEXT.fetch_add(1, Ordering::Relaxed),
            active_shells,
            saturated: Arc::new(AtomicBool::new(false)),
        }
    }

    fn is_reusable(&self) -> bool {
        !self.session.is_closed() && !self.saturated.load(Ordering::Acquire)
    }

    fn has_shell_capacity(&self) -> bool {
        self.is_reusable() && self.active_shells.load(Ordering::Acquire) < MAX_POOLED_SHELLS
    }

    fn acquire(&self, key: &str) -> AcquiredSession {
        AcquiredSession {
            key: key.to_owned(),
            session: self.session.clone(),
            reused: true,
            agent_forward: None,
            jump_sessions: Vec::new(),
            _remote_listeners: Vec::new(),
            lease: None,
        }
    }

    fn try_acquire_shell(&self, key: &str) -> Option<AcquiredSession> {
        if !self.is_reusable() {
            return None;
        }
        let mut current = self.active_shells.load(Ordering::Acquire);
        loop {
            if current >= MAX_POOLED_SHELLS {
                return None;
            }
            match self.active_shells.compare_exchange_weak(
                current,
                current + 1,
                Ordering::AcqRel,
                Ordering::Acquire,
            ) {
                Ok(_) => {
                    return Some(AcquiredSession {
                        key: key.to_owned(),
                        session: self.session.clone(),
                        reused: true,
                        jump_sessions: Vec::new(),
                        agent_forward: None,
                        _remote_listeners: Vec::new(),
                        lease: Some(ShellLease { active_shells: self.active_shells.clone() }),
                    });
                },
                Err(observed) => current = observed,
            }
        }
    }
}

pub(super) fn connection_pool() -> &'static Mutex<HashMap<String, PooledSession>> {
    static POOL: OnceLock<Mutex<HashMap<String, PooledSession>>> = OnceLock::new();
    POOL.get_or_init(|| Mutex::new(HashMap::new()))
}

pub(super) async fn cached(key: &str) -> Option<AcquiredSession> {
    let mut pool = connection_pool().lock().await;
    let entry = pool.get(key)?;
    if entry.session.is_closed() {
        pool.remove(key);
        return None;
    }
    if !entry.is_reusable() {
        return None;
    }
    log::info!("复用已认证 SSH 连接: {key}");
    Some(entry.acquire(key))
}

/// Acquire a pooled transport for a new interactive shell while reserving one shell slot.
pub(super) async fn cached_for_shell(key: &str) -> Option<AcquiredSession> {
    let mut pool = connection_pool().lock().await;
    let entry = pool.get(key)?;
    if entry.session.is_closed() {
        pool.remove(key);
        return None;
    }
    let acquired = entry.try_acquire_shell(key)?;
    log::info!("复用已认证 SSH 连接: {key}");
    Some(acquired)
}

/// Return the live owner if another connection published the route first.
pub(super) async fn publish(fresh: &AcquiredSession, destination: &str) -> Option<AcquiredSession> {
    let mut pool = connection_pool().lock().await;
    if let Some(entry) = pool.get(&fresh.key).filter(|entry| entry.is_reusable()) {
        return Some(entry.acquire(&fresh.key));
    }
    pool.insert(
        fresh.key.clone(),
        PooledSession::new(fresh.session.clone(), destination.to_owned()),
    );
    None
}

/// Publish a freshly opened interactive shell transport, replacing any closed,
/// saturated, or full pooled owner while keeping a healthy concurrent owner intact.
pub(super) async fn publish_for_shell(fresh: &mut AcquiredSession, destination: &str) {
    let active_shells = match &fresh.lease {
        Some(lease) => lease.active_shells.clone(),
        None => {
            let counter = Arc::new(AtomicUsize::new(1));
            fresh.lease = Some(ShellLease { active_shells: counter.clone() });
            counter
        },
    };
    let mut pool = connection_pool().lock().await;
    if pool.get(&fresh.key).is_some_and(PooledSession::has_shell_capacity) {
        return;
    }
    pool.insert(
        fresh.key.clone(),
        PooledSession::with_counter(fresh.session.clone(), destination.to_owned(), active_shells),
    );
}

/// Mark a pooled transport as saturated so subsequent tabs/probes open a fresh transport
/// instead of competing for exhausted `MaxSessions` slots.
pub(super) async fn mark_saturated(session: &SharedSession) {
    let pool = connection_pool().lock().await;
    for entry in pool.values() {
        if Arc::ptr_eq(&entry.session, session) {
            entry.saturated.store(true, Ordering::Release);
        }
    }
}

pub(super) async fn evict_pooled_session(key: &str, session: &SharedSession) -> bool {
    let mut pool = connection_pool().lock().await;
    let matches = pool.get(key).is_some_and(|pooled| Arc::ptr_eq(&pooled.session, session));
    if matches {
        pool.remove(key);
    }
    matches
}
