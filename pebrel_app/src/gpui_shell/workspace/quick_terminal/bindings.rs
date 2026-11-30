//! Register-before-replace transactions keep the last working shortcut on failure.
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
    persist: impl FnOnce() -> Result<(), String>,
) -> Result<(), String> {
    if previous == next {
        return persist();
    }
    if let Some(next) = next {
        registry.register(next)?;
    }
    if let Some(previous) = previous {
        if let Err(error) = registry.unregister(previous) {
            if let Some(next) = next {
                registry.unregister(next)?;
            }
            return Err(error);
        }
    }
    if let Err(error) = persist() {
        let removed = next.map(|key| registry.unregister(key)).transpose();
        let restored = previous.map(|key| registry.register(key)).transpose();
        removed?;
        restored?;
        return Err(error);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;
    #[derive(Default)]
    struct Fake {
        keys: RefCell<Vec<HotKey>>,
        reject: Option<HotKey>,
    }
    impl Registry for Fake {
        fn register(&self, key: HotKey) -> Result<(), String> {
            if self.reject == Some(key) {
                return Err("occupied".into());
            }
            self.keys.borrow_mut().push(key);
            Ok(())
        }
        fn unregister(&self, key: HotKey) -> Result<(), String> {
            self.keys.borrow_mut().retain(|existing| *existing != key);
            Ok(())
        }
    }
    #[test]
    fn rejected_registration_and_failed_save_keep_the_previous_binding() {
        let old = "ctrl+alt+p".parse().unwrap();
        let new = "ctrl+shift+p".parse().unwrap();
        let registry = Fake { keys: RefCell::new(vec![old]), reject: Some(new) };
        assert!(
            replace(&registry, Some(old), Some(new), || panic!("cannot save a rejected key"))
                .is_err()
        );
        assert_eq!(*registry.keys.borrow(), vec![old]);
        let registry = Fake { keys: RefCell::new(vec![old]), reject: None };
        assert!(replace(&registry, Some(old), Some(new), || Err("disk full".into())).is_err());
        assert_eq!(*registry.keys.borrow(), vec![old]);
        assert!(replace(&registry, Some(old), None, || Err("disk full".into())).is_err());
        assert_eq!(*registry.keys.borrow(), vec![old]);
        replace(&registry, Some(old), None, || Ok(())).unwrap();
        assert!(registry.keys.borrow().is_empty());
    }
}
