//! Registration transactions retain the accepted key until persistence succeeds.
use global_hotkey::GlobalHotKeyManager;
use global_hotkey::hotkey::HotKey;

pub(super) trait Registry {
    fn register(&self, key: HotKey) -> Result<(), String>;
    fn unregister(&self, key: HotKey) -> Result<(), String>;
}
impl Registry for GlobalHotKeyManager {
    fn register(&self, key: HotKey) -> Result<(), String> {
        self.register(key).map_err(|error| error.to_string())
    }
    fn unregister(&self, key: HotKey) -> Result<(), String> {
        self.unregister(key).map_err(|error| error.to_string())
    }
}

pub(super) fn replace(
    registry: &impl Registry,
    previous: Option<HotKey>,
    next: Option<HotKey>,
    mut persist: impl FnMut(bool) -> Result<(), String>,
) -> Result<(), String> {
    if previous == next {
        return persist(true);
    }
    if let Some(next) = next {
        registry.register(next)?;
    }
    // A disk failure must never require reacquiring the old system shortcut.
    if let Err(error) = persist(true) {
        return rollback_new(registry, next, error);
    }
    if let Some(previous) = previous {
        if let Err(error) = registry.unregister(previous) {
            let restored = persist(false);
            let error = match restored {
                Ok(()) => error,
                Err(restore) => format!("{error}; could not restore the saved shortcut: {restore}"),
            };
            return rollback_new(registry, next, error);
        }
    }
    Ok(())
}

fn rollback_new(
    registry: &impl Registry,
    next: Option<HotKey>,
    error: String,
) -> Result<(), String> {
    if let Some(next) = next
        && let Err(cleanup) = registry.unregister(next)
    {
        return Err(format!("{error}; could not release the rejected shortcut: {cleanup}"));
    }
    Err(error)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;
    #[derive(Default)]
    struct Fake {
        keys: RefCell<Vec<HotKey>>,
        reject_register: Option<HotKey>,
        reject_unregister: Option<HotKey>,
    }
    impl Registry for Fake {
        fn register(&self, key: HotKey) -> Result<(), String> {
            if self.reject_register == Some(key) {
                return Err("occupied".into());
            }
            self.keys.borrow_mut().push(key);
            Ok(())
        }
        fn unregister(&self, key: HotKey) -> Result<(), String> {
            if self.reject_unregister == Some(key) {
                return Err("unregister failed".into());
            }
            self.keys.borrow_mut().retain(|existing| *existing != key);
            Ok(())
        }
    }
    #[test]
    fn rejected_registration_and_failed_save_keep_the_previous_binding() {
        let old = "ctrl+alt+p".parse().unwrap();
        let new = "ctrl+shift+p".parse().unwrap();
        let registry = Fake {
            keys: RefCell::new(vec![old]),
            reject_register: Some(new),
            ..Default::default()
        };
        assert!(
            replace(&registry, Some(old), Some(new), |_| panic!("cannot save a rejected key"))
                .is_err()
        );
        assert_eq!(*registry.keys.borrow(), vec![old]);
        // Reacquiring old would fail; a failed save must not release it at all.
        let registry = Fake {
            keys: RefCell::new(vec![old]),
            reject_register: Some(old),
            ..Default::default()
        };
        assert!(replace(&registry, Some(old), Some(new), |_| Err("disk full".into())).is_err());
        assert_eq!(*registry.keys.borrow(), vec![old]);
        assert!(replace(&registry, Some(old), None, |_| Err("disk full".into())).is_err());
        assert_eq!(*registry.keys.borrow(), vec![old]);
        replace(&registry, Some(old), None, |_| Ok(())).unwrap();
        assert!(registry.keys.borrow().is_empty());
    }
    #[test]
    fn unregister_failure_restores_saved_selection_and_keeps_the_old_key() {
        let old = "ctrl+alt+p".parse().unwrap();
        let new = "ctrl+shift+p".parse().unwrap();
        let registry = Fake {
            keys: RefCell::new(vec![old]),
            reject_unregister: Some(old),
            ..Default::default()
        };
        let mut writes = Vec::new();
        assert!(
            replace(&registry, Some(old), Some(new), |replacement| {
                writes.push(replacement);
                Ok(())
            })
            .is_err()
        );
        assert_eq!(writes, [true, false]);
        assert_eq!(*registry.keys.borrow(), vec![old]);
        let error = replace(&registry, Some(old), Some(new), |replacement| {
            if replacement { Ok(()) } else { Err("disk full".into()) }
        })
        .unwrap_err();
        assert!(error.contains("restore the saved shortcut"));
        assert_eq!(*registry.keys.borrow(), vec![old]);
    }
}
