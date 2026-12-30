use std::thread::{Builder, JoinHandle};

/// Like `thread::spawn`, but with a `name` argument.
pub fn spawn_named<F, T, S>(name: S, f: F) -> JoinHandle<T>
where
    F: FnOnce() -> T + Send + 'static,
    T: Send + 'static,
    S: Into<String>,
{
    try_spawn_named(name, f).expect("thread spawn works")
}

/// PTY setup is fallible: a refused OS thread must not abort other panes.
pub(crate) fn try_spawn_named<F, T, S>(name: S, f: F) -> std::io::Result<JoinHandle<T>>
where
    F: FnOnce() -> T + Send + 'static,
    T: Send + 'static,
    S: Into<String>,
{
    let name = name.into();
    #[cfg(test)]
    if REFUSE_NEXT.with(|target| target.get() == Some(name.as_str())) {
        REFUSE_NEXT.set(None);
        return Err(std::io::ErrorKind::OutOfMemory.into());
    }
    Builder::new().name(name).spawn(f)
}

#[cfg(test)]
thread_local! {
    pub(crate) static REFUSE_NEXT: std::cell::Cell<Option<&'static str>> = const { std::cell::Cell::new(None) };
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn refused_thread_releases_captured_resources_and_allows_a_retry() {
        let owner = std::sync::Arc::new(());
        let resource = owner.clone();
        REFUSE_NEXT.set(Some("test worker"));
        let result = try_spawn_named("test worker", move || drop(resource));
        assert_eq!(result.unwrap_err().kind(), std::io::ErrorKind::OutOfMemory);
        assert_eq!(std::sync::Arc::strong_count(&owner), 1);
        assert_eq!(try_spawn_named("test worker", || 7).unwrap().join().unwrap(), 7);
    }
}
