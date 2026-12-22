//! A fixed listener belongs to the participating panes, not to the connection pool.
//! Only the listener owner is shared; no pane can obtain another pane's shell handle here.

use std::sync::{Arc, Mutex, Weak};

use tokio::sync::watch;

use super::super::SshDestination;
use super::RemoteForwardSpec;

#[derive(PartialEq, Eq)]
struct Scope {
    route: String,
    // Include the entire ordered configuration, even dynamic rules. The pool key
    // alone deliberately does not distinguish different forwarding configurations.
    destination: SshDestination,
}

pub(super) struct Reservation<T> {
    scope: Arc<Scope>,
    index: usize,
    ready: watch::Sender<Weak<T>>,
}

pub(super) struct Registry<T>(Mutex<Vec<Weak<Reservation<T>>>>);

enum Access<T> {
    Bind(Arc<Reservation<T>>),
    Join(Arc<T>),
    Wait(watch::Receiver<Weak<T>>),
}

impl<T> Registry<T> {
    pub(super) const fn new() -> Self {
        Self(Mutex::new(Vec::new()))
    }

    fn access(&self, scope: &Arc<Scope>, index: usize, closed: fn(&T) -> bool) -> Access<T> {
        let mut entries = self.0.lock().unwrap_or_else(|e| e.into_inner());
        entries.retain(|entry| entry.strong_count() != 0);
        for entry in entries.iter().filter_map(Weak::upgrade) {
            if entry.index != index || entry.scope != *scope {
                continue;
            }
            let mut signal = entry.ready.subscribe();
            let owner = signal.borrow_and_update().upgrade();
            match owner {
                Some(owner) if closed(&owner) => continue,
                Some(owner) => return Access::Join(owner),
                // Binding or cancelling. The reservation is retained through cleanup;
                // a failed or abandoned bind drops its sender and permits a retry.
                None => return Access::Wait(signal),
            }
        }
        let entry = Arc::new(Reservation {
            scope: scope.clone(),
            index,
            ready: watch::channel(Weak::new()).0,
        });
        entries.push(Arc::downgrade(&entry));
        Access::Bind(entry)
    }

    pub(super) async fn acquire<F: Future<Output = Option<T>>>(
        &self,
        route: &str,
        destination: &SshDestination,
        closed: fn(&T) -> bool,
        bind: impl Fn(RemoteForwardSpec, Option<Arc<Reservation<T>>>) -> F,
    ) -> Vec<Arc<T>> {
        let scope = Arc::new(Scope { route: route.to_owned(), destination: destination.clone() });
        let mut leases = Vec::new();
        for (index, spec) in destination.remote_forwards.iter().enumerate() {
            if spec.bind_port == 0 {
                leases.extend(bind(spec.clone(), None).await.map(Arc::new));
                continue;
            }
            loop {
                match self.access(&scope, index, closed) {
                    Access::Join(owner) => {
                        leases.push(owner);
                        break;
                    },
                    Access::Bind(entry) => {
                        let bound = bind(spec.clone(), Some(entry.clone())).await;
                        if let Some(listener) = bound {
                            let owner = Arc::new(listener);
                            entry.ready.send_replace(Arc::downgrade(&owner));
                            leases.push(owner);
                        }
                        break;
                    },
                    Access::Wait(mut signal) => {
                        let _ = signal.changed().await;
                    },
                }
            }
        }
        leases
    }
}

#[cfg(test)]
mod tests;
