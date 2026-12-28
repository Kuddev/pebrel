//! Window boundaries share the same atomic document as the compatible flat tabs.
use super::{Session, SidebarTabLayoutSession, WindowState};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct WindowLayout {
    tab_count: usize,
    active_tab: usize,
    active: bool,
    window: Option<WindowState>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "super::deserialize_optional_sidebar_layout"
    )]
    sidebar_tab_layout: Option<SidebarTabLayoutSession>,
}

pub(crate) fn combine_sessions(
    sessions: impl IntoIterator<Item = (bool, Session)>,
) -> Option<Session> {
    let mut combined = None;
    for (active, session) in sessions {
        let combined = combined.get_or_insert_with(|| Session::new(0, Vec::new()));
        if active {
            combined.active_tab = combined.tabs.len().saturating_add(session.active_tab);
            combined.sidebar_tab_layout = session.sidebar_tab_layout.clone();
        }
        combined.window_layout.push(WindowLayout {
            tab_count: session.tabs.len(),
            active_tab: session.active_tab,
            active,
            window: session.window,
            sidebar_tab_layout: session.sidebar_tab_layout,
        });
        combined.boot_attempts = combined.boot_attempts.max(session.boot_attempts);
        combined.tabs.extend(session.tabs);
    }
    if let Some(session) = combined.as_mut() {
        session.active_tab = session.active_tab.min(session.tabs.len().saturating_sub(1));
    }
    combined
}

impl Session {
    pub(crate) fn startup_window_state(&self) -> Option<WindowState> {
        if self.boot_attempts >= super::MAX_BOOT_ATTEMPTS {
            return None;
        }
        self.window
            .or_else(|| {
                self.window_layout
                    .iter()
                    .find(|layout| layout.active)
                    .and_then(|layout| layout.window)
            })
            .or_else(|| self.window_layout.first().and_then(|layout| layout.window))
            .filter(|window| window.width > 0 && window.height > 0)
    }

    /// Open the previously active window last so native activation restores it.
    /// Invalid boundaries are an error, never permission to drop or duplicate tabs.
    pub(crate) fn into_update_windows(self) -> std::io::Result<Vec<Session>> {
        if self.window_layout.is_empty() {
            return Ok(vec![self]);
        }
        let total = self
            .window_layout
            .iter()
            .try_fold(0usize, |count, layout| count.checked_add(layout.tab_count));
        if total != Some(self.tabs.len())
            || self.window_layout.len() > 32
            || self.window_layout.iter().filter(|layout| layout.active).count() > 1
            || self
                .window_layout
                .iter()
                .any(|layout| layout.active_tab > layout.tab_count.saturating_sub(1))
        {
            return Err(std::io::Error::new(
                std::io::ErrorKind::InvalidData,
                "Invalid saved window boundaries",
            ));
        }
        let mut tabs = self.tabs.into_iter();
        let mut windows = Vec::new();
        let mut active = None;
        for layout in self.window_layout {
            let mut window =
                Session::new(layout.active_tab, tabs.by_ref().take(layout.tab_count).collect());
            window.boot_attempts = self.boot_attempts;
            window.clean_exit = self.clean_exit;
            window.window = layout.window;
            window.sidebar_tab_layout = layout.sidebar_tab_layout;
            if layout.active {
                active = Some(window);
            } else {
                windows.push(window);
            }
        }
        windows.extend(active);
        Ok(windows)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::session::TabSession;

    fn window(cwds: &[&str], active: usize) -> Session {
        Session::new(
            active,
            cwds.iter().map(|cwd| TabSession::single((*cwd).into(), None, None)).collect(),
        )
    }

    #[test]
    fn startup_geometry_survives_atomic_empty_and_multiwindow_roundtrips() {
        let first = WindowState {
            width: 1300,
            height: 800,
            position: Some((-1500, 120)),
            display: Some([7; 16]),
            ..Default::default()
        };
        let active =
            WindowState { width: 1100, height: 700, maximized: true, ..Default::default() };
        let mut left = window(&["/first"], 0);
        left.window = Some(first);
        let mut right = window(&[], 0);
        right.window = Some(active);
        let combined = combine_sessions([(false, left), (true, right)]).unwrap();
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("session.json");
        crate::session::save_to(&path, &combined).unwrap();
        let mut loaded = crate::session::load_from(&path).unwrap();
        assert_eq!(loaded.startup_window_state(), Some(active));
        assert_eq!(loaded.clone().into_update_windows().unwrap()[0].window, Some(first));
        loaded.boot_attempts = super::super::MAX_BOOT_ATTEMPTS;
        assert_eq!(loaded.startup_window_state(), None);
        let legacy: WindowState =
            serde_json::from_str(r#"{"width":900,"height":650,"maximized":false}"#).unwrap();
        assert_eq!(legacy.position, None);
        assert_eq!(legacy.display, None);
    }

    #[test]
    fn saved_workspace_retains_window_boundaries_and_active_tabs_for_update() {
        let first = window(&["/first", "/second"], 1);
        let second = window(&["/third"], 0);
        let combined = combine_sessions([(true, first.clone()), (false, second.clone())]).unwrap();
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("session.json");
        crate::session::save_to(&path, &combined).unwrap();
        let loaded = crate::session::load_from(&path).unwrap();
        assert_eq!(loaded.tabs.len(), 3, "the flat workspace remains compatible");
        assert_eq!(loaded.active_tab, 1);
        assert_eq!(loaded.into_update_windows().unwrap(), vec![second, first]);
    }

    #[test]
    fn moving_tabs_between_windows_changes_the_snapshot_even_if_flat_tabs_match() {
        let before = combine_sessions([
            (false, window(&["/first"], 0)),
            (true, window(&["/second", "/third"], 0)),
        ])
        .unwrap();
        let after = combine_sessions([
            (false, window(&["/first", "/second"], 0)),
            (true, window(&["/third"], 0)),
        ])
        .unwrap();
        assert_eq!(before.tabs, after.tabs);
        assert_ne!(before.window_layout, after.window_layout);
        assert_ne!(before, after, "autosave must persist window-only changes");
    }

    #[test]
    fn legacy_session_is_one_window_and_explicit_empty_session_stays_empty() {
        for legacy in [window(&["/old"], 0), window(&[], 0)] {
            assert_eq!(legacy.clone().into_update_windows().unwrap(), vec![legacy]);
        }
    }

    #[test]
    fn damaged_boundaries_cannot_silently_discard_tabs() {
        let original = combine_sessions([(true, window(&["/first"], 0))]).unwrap();
        for count in [0, 2, usize::MAX] {
            let mut damaged = original.clone();
            damaged.window_layout[0].tab_count = count;
            assert!(damaged.into_update_windows().is_err());
        }
        let mut damaged = original;
        damaged.window_layout[0].active_tab = 1;
        assert!(damaged.into_update_windows().is_err());
    }

    #[test]
    fn distinct_window_sidebar_layouts_survive_combine_and_split() {
        use super::super::{
            SidebarGroupingSession, SidebarTabLayoutSession, SidebarTabOrderSession,
            TabGroupSession,
        };

        let mut first = window(&["/a", "/b"], 0);
        first.sidebar_tab_layout = Some(SidebarTabLayoutSession {
            grouping: SidebarGroupingSession::Project,
            order: SidebarTabOrderSession::Manual,
            collapsed: vec![TabGroupSession::Directory { path: "/b".into(), distro: None }],
            recent_order: Vec::new(),
        });

        let mut second = window(&["/c", "/d", "/e"], 1);
        second.sidebar_tab_layout = Some(SidebarTabLayoutSession {
            grouping: SidebarGroupingSession::Shell,
            order: SidebarTabOrderSession::Recent,
            collapsed: vec![TabGroupSession::Shell { name: "BASH".into() }],
            recent_order: vec![1, 0, 2],
        });

        let combined = combine_sessions([(false, first.clone()), (true, second.clone())]).unwrap();
        let json = serde_json::to_string(&combined).unwrap();
        let loaded = crate::session::parse(&json).unwrap();
        assert_eq!(loaded.sidebar_tab_layout, second.sidebar_tab_layout);
        let windows = loaded.into_update_windows().unwrap();
        assert_eq!(windows.len(), 2);
        assert_eq!(windows[0].sidebar_tab_layout, first.sidebar_tab_layout);
        assert_eq!(windows[1].sidebar_tab_layout, second.sidebar_tab_layout);

        let corrupted_window_json =
            json.replace(r#""grouping":"project""#, r#""grouping":"unknown_future_variant""#);
        let recovered = crate::session::parse(&corrupted_window_json)
            .expect("corrupted window sidebar layout must not drop tabs");
        let recovered_windows = recovered.into_update_windows().unwrap();
        assert_eq!(recovered_windows[0].tabs.len(), 2);
        assert!(recovered_windows[0].sidebar_tab_layout.is_none());
        assert_eq!(recovered_windows[1].sidebar_tab_layout, second.sidebar_tab_layout);
    }
}
