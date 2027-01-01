use crate::session::Session;
pub(super) use crate::session::combine_sessions;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum SaveReason {
    Checkpoint,
    WindowClose,
    TabsClosed,
    Quit,
}

pub(super) struct SessionPersistence {
    latest: Option<Session>,
    saved: Option<Session>,
    quitting: bool,
    isolated: bool,
    transient: bool,
    latest_revision: u64,
    /// Last snapshot revision either persisted to an armed update or checked unarmed.
    update_checkpoint_revision: Option<u64>,
}

impl Default for SessionPersistence {
    fn default() -> Self {
        Self {
            latest: None,
            saved: None,
            quitting: false,
            isolated: crate::platform::startup::instance::is_private(),
            transient: crate::platform::startup::instance::explicitly_requested(),
            latest_revision: 0,
            update_checkpoint_revision: None,
        }
    }
}

impl SessionPersistence {
    /// A private --new-instance never acquires the shared workspace, even
    /// when it successfully starts a private Runtime for its own child panes.
    pub(super) fn bind_owner(&mut self, owns_workspace: bool) {
        self.transient |= !owns_workspace;
    }

    pub(super) fn owns_workspace(&self) -> bool {
        !self.transient
    }

    pub(super) fn has_durable_current_snapshot(&self) -> bool {
        self.saved.is_some() && self.saved == self.latest
    }

    #[cfg(test)]
    pub(super) fn ordinary_for_test() -> Self {
        Self { isolated: false, ..Self::default() }
    }

    pub(super) fn update_windows(&self) -> std::io::Result<Vec<Session>> {
        // An explicit administrator update can use the current process snapshot before
        // its first successful automatic checkpoint. Ordinary updates use saved state.
        (if self.isolated { &self.latest } else { &self.saved })
            .clone()
            .ok_or_else(|| std::io::Error::other("No durable workspace snapshot"))?
            .into_update_windows()
    }

    fn update_checkpoint_is_current(&self) -> bool {
        !self.isolated || self.update_checkpoint_revision == Some(self.latest_revision)
    }

    pub(super) fn cancel_quit(&mut self) {
        self.quitting = false;
    }

    pub(super) fn save(
        &mut self,
        current: Option<Session>,
        reason: SaveReason,
    ) -> std::io::Result<()> {
        self.save_with(current, reason, crate::session::try_save)
    }

    fn save_with(
        &mut self,
        current: Option<Session>,
        reason: SaveReason,
        write: impl FnOnce(&Session) -> std::io::Result<()>,
    ) -> std::io::Result<()> {
        self.save_with_sinks(
            current,
            reason,
            write,
            crate::update_download::handoff::checkpoint_scheduled,
        )
    }

    fn save_with_sinks(
        &mut self,
        current: Option<Session>,
        reason: SaveReason,
        write: impl FnOnce(&Session) -> std::io::Result<()>,
        update_checkpoint: impl FnOnce(&Session) -> std::io::Result<bool>,
    ) -> std::io::Result<()> {
        let retry_checkpoint = reason == SaveReason::Checkpoint
            && current.as_ref().is_none_or(|session| session.tabs.is_empty());
        let system_ending = crate::platform::session_end::is_pending();
        let candidate = if system_ending {
            // System teardown can end PTYs before the UI exits. Keep the last
            // complete workspace, not the progressively removed tabs/AI targets.
            self.latest.clone().or_else(|| current.filter(|session| !session.tabs.is_empty()))
        } else if self.quitting {
            if reason != SaveReason::Quit {
                return Ok(());
            }
            self.latest.clone()
        } else {
            match reason {
                SaveReason::Checkpoint => {
                    current.filter(|session| !session.tabs.is_empty()).or_else(|| {
                        self.latest
                            .as_ref()
                            .filter(|latest| {
                                self.saved.as_ref() != Some(latest)
                                    || !self.update_checkpoint_is_current()
                            })
                            .cloned()
                    })
                },
                SaveReason::WindowClose | SaveReason::TabsClosed => current,
                SaveReason::Quit => current
                    .filter(|session| !session.tabs.is_empty())
                    .or_else(|| self.latest.clone()),
            }
        };
        let Some(mut session) = candidate else { return Ok(()) };
        if !retry_checkpoint {
            session.clean_exit = matches!(reason, SaveReason::WindowClose | SaveReason::Quit);
        }
        if self.latest.as_ref() != Some(&session) {
            self.latest_revision = self.latest_revision.wrapping_add(1);
            if self.latest_revision == 0 {
                self.update_checkpoint_revision = None;
            }
        }
        self.latest = Some(session.clone());
        if self.saved.as_ref() == Some(&session) && self.update_checkpoint_is_current() {
            self.quitting |= reason == SaveReason::Quit && !system_ending;
            return Ok(());
        }
        if self.transient {
            self.quitting |= reason == SaveReason::Quit && !system_ending;
            return Ok(());
        }
        // A failed final write is cancellable: windows stay live and subsequent
        // checkpoints must still be able to save newly confirmed identities.
        let update_result = if !self.update_checkpoint_is_current() {
            let result = update_checkpoint(&session);
            if result.is_ok() {
                self.update_checkpoint_revision = Some(self.latest_revision);
            }
            result.map(|_| ())
        } else {
            Ok(())
        };
        // An update transaction cannot prevent a valid automatic checkpoint.
        // Remember each successful sink so retrying the other does not rewrite it.
        let write_result =
            if self.saved.as_ref() == Some(&session) { Ok(()) } else { write(&session) };
        if write_result.is_ok() {
            self.saved = Some(session);
        }
        match (write_result, update_result) {
            (Err(workspace), Err(update)) => {
                return Err(std::io::Error::new(
                    workspace.kind(),
                    format!(
                        "Workspace save failed: {workspace}; update checkpoint failed: {update}"
                    ),
                ));
            },
            (Err(error), _) | (_, Err(error)) => return Err(error),
            (Ok(()), Ok(())) => {},
        }
        self.quitting |= reason == SaveReason::Quit && !system_ending;
        Ok(())
    }
}

#[cfg(test)]
#[path = "session_persistence/update_sink_tests.rs"]
mod update_sink_tests;

#[cfg(test)]
#[path = "session_persistence/scope_native_tests.rs"]
mod scope_native_tests;

#[cfg(test)]
#[path = "session_persistence/shutdown_tests.rs"]
mod shutdown_tests;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn secondary_command_never_replays_or_overwrites_the_owners_session() {
        let mut state = SessionPersistence { transient: false, ..SessionPersistence::default() };
        state.bind_owner(false);
        assert!(!state.owns_workspace());
        for reason in [SaveReason::Checkpoint, SaveReason::WindowClose, SaveReason::Quit] {
            state
                .save_with_sinks(
                    Some(sample_session()),
                    reason,
                    |_| panic!("secondary command wrote the resident session"),
                    |_| panic!("secondary command replaced the scheduled update"),
                )
                .unwrap();
        }
        assert!(!state.has_durable_current_snapshot());
        let mut independent =
            SessionPersistence { transient: true, ..SessionPersistence::default() };
        independent.bind_owner(true);
        assert!(!independent.owns_workspace());
        let mut primary = SessionPersistence { transient: false, ..SessionPersistence::default() };
        primary.bind_owner(true);
        assert!(primary.owns_workspace());
    }

    #[test]
    fn explicit_independent_instances_remain_unsaved_in_both_privilege_scopes() {
        for isolated in [false, true] {
            let mut state =
                SessionPersistence { isolated, transient: true, ..SessionPersistence::default() };
            let expected = sample_session();
            for reason in [SaveReason::Checkpoint, SaveReason::WindowClose, SaveReason::Quit] {
                state
                    .save_with(Some(expected.clone()), reason, |_| {
                        panic!("independent instance wrote an automatic workspace")
                    })
                    .unwrap();
            }
            assert!(state.saved.is_none());
            assert_eq!(state.latest.as_ref().unwrap().tabs, expected.tabs);
        }
    }

    #[test]
    fn administrator_checkpoints_write_the_selected_store_without_an_armed_update() {
        let mut state = SessionPersistence { isolated: true, ..SessionPersistence::default() };
        let expected = sample_session();
        let mut writes = Vec::new();
        state
            .save_with(Some(expected.clone()), SaveReason::Checkpoint, |session| {
                writes.push(session.clone());
                Ok(())
            })
            .unwrap();
        assert_eq!(writes, [expected.clone()]);
        assert_eq!(state.saved, Some(expected.clone()));
        assert_eq!(state.update_windows().unwrap()[0].tabs, expected.tabs);
    }

    #[test]
    fn both_privilege_scopes_restore_their_own_tabs_in_either_close_order() {
        for administrator_first in [false, true] {
            let directory = tempfile::tempdir().unwrap();
            let ordinary_path = directory.path().join("ordinary/session.json");
            let administrator_path = directory.path().join("administrator/session.json");
            let ordinary = sample_session();
            let mut administrator = ordinary.clone();
            administrator.tabs[0].cwd = "D:/admin-only".into();
            administrator.tabs[0].custom_name = Some("Administrator".into());
            let mut ordinary_state = ordinary_window();
            let mut administrator_state =
                SessionPersistence { isolated: true, ..SessionPersistence::default() };
            save_to(
                &mut ordinary_state,
                &ordinary_path,
                Some(ordinary.clone()),
                SaveReason::Checkpoint,
            );
            save_to(
                &mut administrator_state,
                &administrator_path,
                Some(administrator.clone()),
                SaveReason::Checkpoint,
            );
            // A process killed before Quit must already have a complete snapshot.
            assert_eq!(crate::session::load_from(&ordinary_path).unwrap().tabs, ordinary.tabs);
            assert_eq!(
                crate::session::load_from(&administrator_path).unwrap().tabs,
                administrator.tabs
            );
            if administrator_first {
                save_to(&mut administrator_state, &administrator_path, None, SaveReason::Quit);
                save_to(&mut ordinary_state, &ordinary_path, None, SaveReason::Quit);
            } else {
                save_to(&mut ordinary_state, &ordinary_path, None, SaveReason::Quit);
                save_to(&mut administrator_state, &administrator_path, None, SaveReason::Quit);
            }
            let ordinary_saved = crate::session::load_from(&ordinary_path).unwrap();
            let administrator_saved = crate::session::load_from(&administrator_path).unwrap();
            assert_eq!(ordinary_saved.tabs, ordinary.tabs);
            assert_eq!(administrator_saved.tabs, administrator.tabs);
            assert!(ordinary_saved.clean_exit && administrator_saved.clean_exit);
        }
    }
    use crate::session::{AgentSession, LayoutSession, TabSession};

    fn ordinary_window() -> SessionPersistence {
        // Hosted Windows runners can be elevated. These tests exercise ordinary
        // window persistence; privileged isolation has its own negative test.
        SessionPersistence::ordinary_for_test()
    }

    fn sample_session() -> Session {
        let mut tab = TabSession::single("D:/work".into(), Some("Workspace".into()), None);
        tab.layout = Some(LayoutSession::Pane {
            pane_id: None,
            pty_identity: None,
            custom_name: None,
            launch: None,
            cwd: tab.cwd.clone(),
            agent: Some(AgentSession {
                launch_options: None,
                codex_profile: None,
                permission_mode: None,
                session_file: None,
                source: "claude".into(),
                session_id: Some("saved-42".into()),
            }),
        });
        Session::new(0, vec![tab])
    }

    fn save_to(
        state: &mut SessionPersistence,
        path: &std::path::Path,
        current: Option<Session>,
        reason: SaveReason,
    ) {
        let _ = state.save_with(current, reason, |session| crate::session::save_to(path, session));
    }

    #[test]
    fn closing_last_window_then_quitting_preserves_tabs_and_ai_identity() {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("session.json");
        let expected = sample_session();
        let mut state = ordinary_window();
        save_to(&mut state, &path, Some(expected.clone()), SaveReason::WindowClose);
        save_to(&mut state, &path, None, SaveReason::Checkpoint);
        save_to(&mut state, &path, None, SaveReason::Quit);
        let restored = crate::session::load_from(&path).unwrap();
        assert!(crate::session::should_restore(&restored));
        assert!(restored.clean_exit);
        assert_eq!(restored.tabs, expected.tabs);
    }

    #[test]
    fn process_kill_restores_the_last_checkpoint_without_an_exit_callback() {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("session.json");
        let expected = sample_session();
        let mut state = ordinary_window();
        save_to(&mut state, &path, Some(expected.clone()), SaveReason::Checkpoint);
        drop(state);
        let restored = crate::session::load_from(&path).unwrap();
        assert!(crate::session::should_restore(&restored));
        assert!(crate::session::was_crash(&restored));
        assert_eq!(restored.tabs, expected.tabs);
    }

    #[test]
    fn teardown_events_cannot_overwrite_the_final_snapshot() {
        let mut state = ordinary_window();
        let expected = sample_session();
        let _ = state.save_with(Some(expected.clone()), SaveReason::Quit, |_| Ok(()));
        for reason in [SaveReason::Checkpoint, SaveReason::TabsClosed, SaveReason::WindowClose] {
            let _ = state.save_with(Some(Session::new(0, vec![])), reason, |_| {
                panic!("teardown must not write a second snapshot")
            });
        }
        let _ = state.save_with(Some(Session::new(0, vec![])), SaveReason::Quit, |_| {
            panic!("repeated quit must retain the frozen snapshot")
        });
        assert_eq!(state.saved.unwrap().tabs, expected.tabs);
    }

    #[test]
    fn explicitly_closing_all_tabs_does_not_resurrect_them() {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("session.json");
        let expected = sample_session();
        let mut state = ordinary_window();
        save_to(&mut state, &path, Some(expected.clone()), SaveReason::Checkpoint);
        save_to(&mut state, &path, Some(Session::new(0, vec![])), SaveReason::Checkpoint);
        assert_eq!(crate::session::load_from(&path).unwrap().tabs, expected.tabs);
        save_to(&mut state, &path, Some(Session::new(0, vec![])), SaveReason::TabsClosed);
        assert!(crate::session::load_from(&path).unwrap().tabs.is_empty());
        save_to(&mut state, &path, Some(Session::new(0, vec![])), SaveReason::Checkpoint);
        save_to(&mut state, &path, None, SaveReason::Quit);
        let saved = crate::session::load_from(&path).unwrap();
        assert!(saved.tabs.is_empty());
        assert!(!crate::session::should_restore(&saved));
        assert!(saved.clean_exit);
    }

    #[test]
    fn an_empty_startup_or_auxiliary_window_cannot_erase_a_saved_session() {
        let mut state = ordinary_window();
        for current in [None, Some(Session::new(0, vec![]))] {
            let _ = state.save_with(current, SaveReason::Checkpoint, |_| {
                panic!("initial empty state must not reach storage")
            });
        }
        let _ = state.save_with(None, SaveReason::Quit, |_| panic!("no snapshot to write"));
    }

    #[test]
    fn failed_checkpoint_and_final_writes_are_retried() {
        let mut state = ordinary_window();
        let session = sample_session();
        let fail = |_: &Session| Err(std::io::Error::other("storage unavailable"));
        let _ = state.save_with(Some(session.clone()), SaveReason::Checkpoint, fail);
        assert!(state.saved.is_none());
        let _ = state.save_with(Some(session.clone()), SaveReason::Checkpoint, |_| Ok(()));
        assert_eq!(state.saved.as_ref(), Some(&session));
        let _ = state.save_with(Some(session.clone()), SaveReason::Quit, fail);
        let _ = state.save_with(None, SaveReason::Quit, |_| Ok(()));
        let saved = state.saved.unwrap();
        assert_eq!(saved.tabs, session.tabs);
        assert!(saved.clean_exit);
    }

    #[test]
    fn failed_quit_reports_error_and_does_not_freeze_later_changes() {
        let mut state = ordinary_window();
        let original = sample_session();
        state.save_with(Some(original.clone()), SaveReason::Checkpoint, |_| Ok(())).unwrap();
        assert!(
            state
                .save_with(Some(original.clone()), SaveReason::Quit, |_| {
                    Err(std::io::Error::new(std::io::ErrorKind::StorageFull, "disk full"))
                })
                .is_err()
        );
        assert!(!state.quitting);
        let mut changed = original;
        changed.tabs[0].cwd = "D:/after-cancel".into();
        state.save_with(Some(changed.clone()), SaveReason::Checkpoint, |_| Ok(())).unwrap();
        assert_eq!(state.saved.as_ref(), Some(&changed));
        state.save_with(Some(changed), SaveReason::Quit, |_| Ok(())).unwrap();
        assert!(state.quitting);
    }

    #[test]
    fn unchanged_checkpoints_do_not_rewrite_storage() {
        let mut state = ordinary_window();
        let _ = state.save_with(Some(sample_session()), SaveReason::Checkpoint, |_| Ok(()));
        let _ = state.save_with(Some(sample_session()), SaveReason::Checkpoint, |_| {
            panic!("unchanged checkpoint must not write")
        });
    }

    #[test]
    fn failed_window_close_is_retried_even_without_remaining_windows() {
        let mut state = ordinary_window();
        let _ = state.save_with(Some(sample_session()), SaveReason::WindowClose, |_| {
            Err(std::io::Error::other("temporary write failure"))
        });
        let _ = state.save_with(None, SaveReason::Checkpoint, |session| {
            assert!(session.clean_exit);
            assert_eq!(session.tabs, sample_session().tabs);
            Ok(())
        });
        assert!(state.saved.unwrap().clean_exit);
    }

    #[test]
    fn failed_explicit_empty_snapshot_is_retried_without_resurrecting_tabs() {
        let mut state = ordinary_window();
        let _ = state.save_with(Some(sample_session()), SaveReason::Checkpoint, |_| Ok(()));
        let _ = state.save_with(Some(Session::new(0, vec![])), SaveReason::WindowClose, |_| {
            Err(std::io::Error::other("temporary write failure"))
        });
        let _ = state.save_with(None, SaveReason::Checkpoint, |session| {
            assert!(session.tabs.is_empty());
            Ok(())
        });
        assert!(state.saved.unwrap().tabs.is_empty());
    }

    #[test]
    fn all_windows_are_combined_with_the_active_tab_offset() {
        let first = sample_session();
        let mut second = sample_session();
        second.tabs.push(TabSession::single("D:/other".into(), None, None));
        second.active_tab = 1;
        second.boot_attempts = 2;
        let combined = combine_sessions([(false, first), (true, second)]).unwrap();
        assert_eq!(combined.tabs.len(), 3);
        assert_eq!(combined.active_tab, 2);
        assert_eq!(
            combined.boot_attempts, 2,
            "pending recovery in any window preserves the crash guard"
        );
        assert!(combine_sessions([]).is_none());
    }
}
