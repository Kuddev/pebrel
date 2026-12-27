//! A Finder Open event can precede applicationDidFinishLaunching. Keep just the
//! launch batch until the first foreground dispatch; later events are warm opens.
use std::path::PathBuf;

pub(super) struct LaunchUrls(Option<Vec<String>>);

impl LaunchUrls {
    pub(super) fn new(collect: bool) -> Self {
        Self(collect.then(Vec::new))
    }

    pub(super) fn receive(&mut self, urls: Vec<String>) -> Option<Vec<String>> {
        if let Some(batch) = self.0.as_mut() {
            batch.extend(urls);
            None
        } else {
            Some(urls)
        }
    }

    pub(super) fn finish(&mut self, resolve: impl Fn(&str) -> Option<PathBuf>) -> Vec<PathBuf> {
        self.0.take().unwrap_or_default().iter().filter_map(|url| resolve(url)).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn resolve(url: &str) -> Option<PathBuf> {
        url.strip_prefix("file://").map(PathBuf::from)
    }

    #[test]
    fn queued_and_first_dispatch_folders_are_delivered_once_in_order() {
        let mut launch = LaunchUrls::new(true);
        assert!(launch.receive(vec!["invalid".into(), "file:///first".into()]).is_none());
        assert!(launch.receive(vec!["file:///second".into()]).is_none());
        assert_eq!(launch.finish(resolve), [PathBuf::from("/first"), PathBuf::from("/second")]);
        assert!(launch.finish(resolve).is_empty());
        let warm = vec!["file:///first".to_owned()];
        assert_eq!(launch.receive(warm.clone()), Some(warm));
    }

    #[test]
    fn explicit_launch_and_invalid_urls_do_not_steal_the_initial_window() {
        let mut launch = LaunchUrls::new(false);
        let urls = vec!["file:///folder".to_owned()];
        assert_eq!(launch.receive(urls.clone()), Some(urls));
        assert!(launch.finish(resolve).is_empty());
        let mut launch = LaunchUrls::new(true);
        assert!(launch.receive(vec!["invalid".into()]).is_none());
        assert!(launch.finish(resolve).is_empty());
        assert_eq!(launch.receive(vec![]), Some(vec![]));
    }
}
