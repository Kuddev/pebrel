//! A versioned palette selection prevents a late settings read from undoing local edits.

use std::sync::atomic::{AtomicU64, Ordering};

pub(super) struct Selection(AtomicU64);

impl Selection {
    pub(super) fn new(value: u8) -> Self {
        Self(AtomicU64::new(u64::from(value)))
    }

    pub(super) fn snapshot(&self) -> u64 {
        self.0.load(Ordering::Acquire)
    }

    pub(super) fn value(&self) -> u8 {
        self.snapshot() as u8
    }

    pub(super) fn set(&self, value: u8) -> bool {
        self.0
            .fetch_update(Ordering::AcqRel, Ordering::Acquire, |current| {
                (current as u8 != value)
                    .then(|| (current & !0xff).wrapping_add(0x100) | u64::from(value))
            })
            .is_ok()
    }

    pub(super) fn accepts(&self, observed: u64) -> bool {
        self.snapshot() == observed
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_pending_read_cannot_undo_a_newer_local_selection() {
        let selection = Selection::new(3);
        let before_read = selection.snapshot();
        assert!(selection.accepts(before_read));
        assert!(selection.set(0));
        assert!(!selection.accepts(before_read));
        assert_eq!(selection.value(), 0);
    }

    #[test]
    fn changing_away_and_back_still_invalidates_the_old_read() {
        let selection = Selection::new(3);
        let before_read = selection.snapshot();
        assert!(selection.set(0));
        assert!(selection.set(3));
        assert_eq!(selection.value(), 3);
        assert!(!selection.accepts(before_read));
    }

    #[test]
    fn reapplying_the_same_value_keeps_a_current_read_valid() {
        let selection = Selection::new(3);
        let before_read = selection.snapshot();
        assert!(!selection.set(3));
        assert!(selection.accepts(before_read));
    }
}
