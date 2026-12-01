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
    assert!(state.update_checkpoint_pending);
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
    assert!(!state.update_checkpoint_pending);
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
    assert!(state.update_checkpoint_saved);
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
    assert!(state.saved.is_none() && state.update_checkpoint_pending);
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
