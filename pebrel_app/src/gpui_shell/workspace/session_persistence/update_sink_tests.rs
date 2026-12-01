//! Automatic workspace durability and scheduled-update retry have distinct outcomes.
use super::{SaveReason, SessionPersistence};
use crate::session::{Session, TabSession};
use std::io;

fn snapshot(label: &str) -> Session {
    Session::new(0, vec![TabSession::single(label.into(), None, None)])
}

fn state() -> SessionPersistence {
    SessionPersistence { isolated: true, ..SessionPersistence::default() }
}

fn fail(message: &str) -> io::Error {
    io::Error::other(message)
}

#[test]
fn failed_update_checkpoint_does_not_block_automatic_workspace_or_its_retry() {
    let mut state = state();
    let mut durable = None;
    state
        .save_with_sinks(
            Some(snapshot("old")),
            SaveReason::Checkpoint,
            |value| {
                durable = Some(value.clone());
                Ok(())
            },
            |_| Ok(true),
        )
        .unwrap();
    let changed = snapshot("new-tabs");
    let error = state
        .save_with_sinks(
            Some(changed.clone()),
            SaveReason::Checkpoint,
            |value| {
                durable = Some(value.clone());
                Ok(())
            },
            |_| Err(fail("update unavailable")),
        )
        .unwrap_err();
    assert!(error.to_string().contains("update unavailable"));
    assert_eq!(durable.as_ref(), Some(&changed));
    assert_eq!(state.saved.as_ref(), Some(&changed));
    assert!(!state.update_checkpoint_is_current());
    assert!(!state.quitting);

    assert!(
        state
            .save_with_sinks(
                None,
                SaveReason::Checkpoint,
                |_| panic!("successful automatic snapshot was rewritten"),
                |_| Err(fail("still unavailable"))
            )
            .is_err()
    );
    let mut updated = None;
    state
        .save_with_sinks(
            None,
            SaveReason::Checkpoint,
            |_| panic!("successful automatic snapshot was rewritten"),
            |value| {
                updated = Some(value.clone());
                Ok(true)
            },
        )
        .unwrap();
    assert_eq!(updated.as_ref(), Some(&changed));
    assert!(state.update_checkpoint_is_current());
    state
        .save_with_sinks(
            Some(changed),
            SaveReason::Checkpoint,
            |_| panic!("unchanged automatic snapshot"),
            |_| panic!("unchanged update snapshot"),
        )
        .unwrap();
}

#[test]
fn failed_automatic_workspace_does_not_block_update_or_repeat_its_successful_write() {
    let mut state = state();
    let expected = snapshot("latest");
    let mut updated = None;
    assert!(
        state
            .save_with_sinks(
                Some(expected.clone()),
                SaveReason::Checkpoint,
                |_| Err(fail("automatic unavailable")),
                |value| {
                    updated = Some(value.clone());
                    Ok(true)
                }
            )
            .is_err()
    );
    assert_eq!(updated.as_ref(), Some(&expected));
    assert!(state.saved.is_none());
    assert!(state.update_checkpoint_is_current());
    assert!(!state.quitting);
    let mut durable = None;
    state
        .save_with_sinks(
            None,
            SaveReason::Checkpoint,
            |value| {
                durable = Some(value.clone());
                Ok(())
            },
            |_| panic!("successful update checkpoint was rewritten"),
        )
        .unwrap();
    assert_eq!(durable.as_ref(), Some(&expected));
    assert_eq!(state.saved.as_ref(), Some(&expected));
}

#[test]
fn failed_final_update_preserves_clean_snapshot_without_latching_quit() {
    let mut state = state();
    let mut expected = snapshot("final");
    let mut durable = None;
    assert!(
        state
            .save_with_sinks(
                Some(expected.clone()),
                SaveReason::Quit,
                |value| {
                    durable = Some(value.clone());
                    Ok(())
                },
                |_| Err(fail("update unavailable"))
            )
            .is_err()
    );
    expected.clean_exit = true;
    assert_eq!(durable.as_ref(), Some(&expected));
    assert!(!state.quitting);
    state
        .save_with_sinks(
            None,
            SaveReason::Quit,
            |_| panic!("clean automatic snapshot already saved"),
            |_| Ok(true),
        )
        .unwrap();
    assert!(state.quitting);
}

#[test]
fn both_sink_errors_are_reported_and_both_can_retry_the_same_snapshot() {
    let mut state = state();
    let expected = snapshot("both");
    let error = state
        .save_with_sinks(
            Some(expected.clone()),
            SaveReason::Checkpoint,
            |_| Err(fail("automatic problem")),
            |_| Err(fail("update problem")),
        )
        .unwrap_err();
    assert!(error.to_string().contains("automatic problem"));
    assert!(error.to_string().contains("update problem"));
    assert!(state.saved.is_none() && !state.update_checkpoint_is_current());
    let (mut written, mut updated) = (None, None);
    state
        .save_with_sinks(
            None,
            SaveReason::Checkpoint,
            |value| {
                written = Some(value.clone());
                Ok(())
            },
            |value| {
                updated = Some(value.clone());
                Ok(true)
            },
        )
        .unwrap();
    assert_eq!(written.as_ref(), Some(&expected));
    assert_eq!(updated.as_ref(), Some(&expected));
}

#[test]
fn reverting_to_saved_workspace_also_reverts_the_armed_update_snapshot() {
    let mut state = state();
    let (a, b) = (snapshot("A"), snapshot("B"));
    let (mut automatic, mut update) = (None, None);
    state
        .save_with_sinks(
            Some(a.clone()),
            SaveReason::Checkpoint,
            |value| {
                automatic = Some(value.clone());
                Ok(())
            },
            |value| {
                update = Some(value.clone());
                Ok(true)
            },
        )
        .unwrap();
    assert!(
        state
            .save_with_sinks(
                Some(b.clone()),
                SaveReason::Checkpoint,
                |_| Err(fail("automatic unavailable")),
                |value| {
                    update = Some(value.clone());
                    Ok(true)
                }
            )
            .is_err()
    );
    assert_eq!(automatic.as_ref(), Some(&a));
    assert_eq!(update.as_ref(), Some(&b));
    state
        .save_with_sinks(
            Some(a.clone()),
            SaveReason::Checkpoint,
            |_| panic!("automatic already contains A"),
            |value| {
                update = Some(value.clone());
                Ok(true)
            },
        )
        .unwrap();
    assert_eq!(automatic.as_ref(), Some(&a));
    assert_eq!(update.as_ref(), Some(&a));
    state
        .save_with_sinks(
            Some(a),
            SaveReason::Checkpoint,
            |_| panic!("automatic repeated"),
            |_| panic!("update repeated"),
        )
        .unwrap();
}

#[test]
fn unarmed_and_ordinary_unchanged_workspaces_keep_their_zero_write_path() {
    for isolated in [false, true] {
        let mut state = SessionPersistence { isolated, ..SessionPersistence::default() };
        let expected = snapshot("unchanged");
        let (mut automatic_calls, mut update_calls) = (0, 0);
        state
            .save_with_sinks(
                Some(expected.clone()),
                SaveReason::Checkpoint,
                |_| {
                    automatic_calls += 1;
                    Ok(())
                },
                |_| {
                    update_calls += 1;
                    Ok(false)
                },
            )
            .unwrap();
        for current in [Some(expected), None] {
            state
                .save_with_sinks(
                    current,
                    SaveReason::Checkpoint,
                    |_| panic!("unchanged automatic write"),
                    |_| panic!("unchanged unarmed update check"),
                )
                .unwrap();
        }
        assert_eq!(automatic_calls, 1);
        assert_eq!(update_calls, usize::from(isolated));
    }
}

#[test]
fn arbitrary_snapshot_reversions_and_independent_failures_reach_both_latest_values() {
    // Four steps cover all A/B changes, A/B/A reversions and all paired failures.
    // Each successful report must reflect both durable stores, and a final retry
    // must converge even when the caller supplies no new snapshot.
    for sequence in 0u32..4096 {
        let mut state = state();
        let (mut automatic, mut update) = (None, None);
        let mut latest = None;
        for step in 0..4 {
            let choices = (sequence >> (step * 3)) & 7;
            let wanted = snapshot(if choices & 1 == 0 { "A" } else { "B" });
            let result = state.save_with_sinks(
                Some(wanted.clone()),
                SaveReason::Checkpoint,
                |value| {
                    if choices & 2 == 0 {
                        automatic = Some(value.clone());
                        Ok(())
                    } else {
                        Err(fail("automatic"))
                    }
                },
                |value| {
                    if choices & 4 == 0 {
                        update = Some(value.clone());
                        Ok(true)
                    } else {
                        Err(fail("update"))
                    }
                },
            );
            if result.is_ok() {
                assert_eq!(automatic.as_ref(), Some(&wanted), "sequence {sequence} step {step}");
                assert_eq!(update.as_ref(), Some(&wanted), "sequence {sequence} step {step}");
            }
            latest = Some(wanted);
        }
        state
            .save_with_sinks(
                None,
                SaveReason::Checkpoint,
                |value| {
                    automatic = Some(value.clone());
                    Ok(())
                },
                |value| {
                    update = Some(value.clone());
                    Ok(true)
                },
            )
            .unwrap();
        assert_eq!(automatic, latest, "automatic sequence {sequence}");
        assert_eq!(update, latest, "update sequence {sequence}");
    }
}
