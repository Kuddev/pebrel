//! Reserve an incarnation before starting its shell. Inventory must see the
//! reservation (never cold-launch it again), but only that pane waits for spawn.
use std::collections::BTreeMap;
use std::collections::btree_map::Entry;
use std::io;
use std::num::NonZeroU32;
use std::sync::{Arc, Condvar, Mutex};
use std::time::Duration;

use super::publisher::Pane;

pub(super) type Shared = Arc<Mutex<Registry>>;

#[derive(Default)]
pub(super) struct Registry {
    slots: BTreeMap<u64, Arc<Slot>>,
    // A retired pane is no longer discoverable, but the host must not exit
    // halfway through native teardown if the idle deadline happens to fire.
    workers: usize,
    pub(super) connections: usize,
}

struct Slot {
    identity: String,
    gui_pid: Option<NonZeroU32>,
    state: Mutex<Phase>,
    changed: Condvar,
}

enum Phase {
    Starting,
    Live(Arc<Pane>),
    Retired,
}

impl Registry {
    pub(super) fn empty(&self) -> bool {
        self.workers == 0 && self.connections == 0
    }

    pub(super) fn list(&self) -> (Vec<(u64, String)>, super::ProcessScopes) {
        self.slots
            .iter()
            .map(|(&id, slot)| ((id, slot.identity.clone()), (id, slot.gui_pid)))
            .unzip()
    }

    pub(super) fn live(&self, id: u64) -> Option<Arc<Pane>> {
        match &*self.slots.get(&id)?.state.lock().unwrap() {
            Phase::Live(pane) => Some(pane.clone()),
            _ => None,
        }
    }

    pub(super) fn close(sessions: &Shared, id: u64, pane: &Arc<Pane>) {
        Self::retire(
            sessions,
            id,
            |slot| matches!(&*slot.state.lock().unwrap(), Phase::Live(current) if Arc::ptr_eq(pane, current)),
        );
    }

    // Close and the reaper can arrive in either order. An old reaper must never
    // remove a new incarnation that happens to reuse the same numeric ID.
    fn retire(sessions: &Shared, id: u64, matches: impl FnOnce(&Arc<Slot>) -> bool) {
        let mut registry = sessions.lock().unwrap();
        let Entry::Occupied(entry) = registry.slots.entry(id) else { return };
        if !matches(entry.get()) {
            return;
        }
        let slot = entry.remove();
        let previous = std::mem::replace(&mut *slot.state.lock().unwrap(), Phase::Retired);
        drop(registry);
        slot.changed.notify_all();
        if let Phase::Live(pane) = previous {
            pane.publisher.finish();
        }
    }

    pub(super) fn attach(sessions: &Shared, id: u64, identity: &str) -> io::Result<Arc<Pane>> {
        let slot = sessions
            .lock()
            .unwrap()
            .slots
            .get(&id)
            .filter(|slot| slot.identity == identity)
            .cloned()
            .ok_or(io::ErrorKind::NotFound)?;
        // Never wait with the registry locked. Stay inside the client's Ready deadline.
        let (state, _) = slot
            .changed
            .wait_timeout_while(slot.state.lock().unwrap(), Duration::from_secs(10), |s| {
                matches!(s, Phase::Starting)
            })
            .unwrap();
        match &*state {
            Phase::Live(pane) => Ok(pane.clone()),
            Phase::Retired => Err(io::ErrorKind::NotFound.into()),
            Phase::Starting => Err(io::ErrorKind::TimedOut.into()),
        }
    }
}

/// Moves from the launcher to the reaper. An early return releases the slot
/// and wakes pending attachments without ever reusing the failed request.
pub(super) struct Registration {
    sessions: Shared,
    id: u64,
    slot: Arc<Slot>,
}

impl Registration {
    pub(super) fn reserve(
        sessions: &Shared,
        id: u64,
        identity: String,
        gui_pid: Option<NonZeroU32>,
    ) -> io::Result<Self> {
        let mut registry = sessions.lock().unwrap();
        let Entry::Vacant(entry) = registry.slots.entry(id) else {
            return Err(io::ErrorKind::AlreadyExists.into());
        };
        let slot = Arc::new(Slot {
            identity,
            gui_pid,
            state: Mutex::new(Phase::Starting),
            changed: Condvar::new(),
        });
        entry.insert(slot.clone());
        registry.workers += 1;
        Ok(Self { sessions: sessions.clone(), id, slot })
    }

    pub(super) fn retire(&self) {
        Registry::retire(&self.sessions, self.id, |current| Arc::ptr_eq(current, &self.slot));
    }

    pub(super) fn publish(&self, pane: Arc<Pane>) {
        *self.slot.state.lock().unwrap() = Phase::Live(pane);
        self.slot.changed.notify_all();
    }
}

impl Drop for Registration {
    fn drop(&mut self) {
        self.retire();
        self.sessions.lock().unwrap().workers -= 1;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::session_host::publisher::Publisher;
    use pebrel_terminal::Term;
    use pebrel_terminal::event::WindowSize;
    use pebrel_terminal::sync::FairMutex;

    fn pane() -> Arc<Pane> {
        let size = WindowSize { num_cols: 16, num_lines: 2, cell_width: 8, cell_height: 16 };
        let publisher = Publisher::new(size);
        let term =
            Arc::new(FairMutex::new(Term::new(Default::default(), &size, publisher.clone())));
        Arc::new(Pane { pid: 42, term, publisher })
    }

    #[test]
    fn explicit_close_precedes_child_cleanup_and_late_reaper_cannot_retire_replacement() {
        use super::super::publisher::Subscription;
        let sessions = Shared::default();
        let old = Registration::reserve(&sessions, 9, "old".into(), None).unwrap();
        let old_pane = pane();
        old.publish(old_pane.clone());
        let observer = Subscription::subscribe(old_pane.clone(), 7, true).unwrap();
        Registry::close(&sessions, 9, &old_pane);
        assert!(sessions.lock().unwrap().list().0.is_empty());
        assert!(!sessions.lock().unwrap().empty(), "host exited while still reaping");
        assert!(Registry::attach(&sessions, 9, "old").is_err());
        assert!(Subscription::subscribe(old_pane.clone(), 8, false).is_err());
        let new = Registration::reserve(&sessions, 9, "new".into(), None).unwrap();
        let replacement = pane();
        new.publish(replacement.clone());
        drop(observer);
        Registry::close(&sessions, 9, &old_pane);
        drop(old);
        assert!(Arc::ptr_eq(&Registry::attach(&sessions, 9, "new").unwrap(), &replacement));
    }

    #[test]
    fn stalled_open_does_not_hide_other_sessions_or_permit_duplicate_launch() {
        let sessions = Shared::default();
        let first = Registration::reserve(&sessions, 1, "first".into(), None).unwrap();
        first.publish(pane());
        let pending =
            Registration::reserve(&sessions, 2, "second".into(), NonZeroU32::new(71)).unwrap();
        let (ids, scopes) = sessions.try_lock().unwrap().list();
        assert_eq!(ids, [(1, "first".into()), (2, "second".into())]);
        assert_eq!(scopes[&2], NonZeroU32::new(71));
        assert!(sessions.lock().unwrap().live(2).is_none());
        assert_eq!(Registry::attach(&sessions, 1, "first").unwrap().pid, 42);
        assert!(Registry::attach(&sessions, 2, "stale").is_err());
        assert!(Registration::reserve(&sessions, 2, "other".into(), None).is_err());
        drop(pending);
        assert!(Registry::attach(&sessions, 2, "second").is_err());
        let next = Registration::reserve(&sessions, 2, "third".into(), None).unwrap();
        next.publish(pane());
        assert!(Registry::attach(&sessions, 2, "second").is_err());
        drop(first);
        assert_eq!(sessions.lock().unwrap().list().0, [(2, "third".into())]);
        drop(next);
        assert!(sessions.lock().unwrap().empty());
    }
}
