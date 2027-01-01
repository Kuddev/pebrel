use super::*;
use gpui::TestAppContext;
use pebrel_terminal::event::Event;
use std::sync::atomic::Ordering;
use std::sync::mpsc::{Receiver, TryRecvError};
use std::time::Duration;

use crate::gpui_shell::terminal::view::TerminalView;
use crate::session_host::Attachment;

struct Fixture {
    id: u64,
    pane: u64,
    view: Entity<TerminalView>,
    pending: Arc<Attachment>,
}

impl Fixture {
    fn open(cx: &mut TestAppContext) -> Self {
        transfer_tests::initialize_test(cx);
        cx.update(|cx| {
            let (id, workspace) = transfer_tests::open_test_window(cx, 1);
            let view = workspace.read(cx).tabs[0].focused_view().unwrap().clone();
            let (pane, pending) = view.update(cx, |view, _| {
                let _ = view.install_completion_test_session();
                (view.pane_id, view.session.as_mut().unwrap().test_pending_host_pid())
            });
            Self { id, pane, view, pending }
        })
    }

    fn query(&self, cx: &mut TestAppContext) -> Receiver<Result<serde_json::Value, ApiError>> {
        let (dispatch, reply) = RuntimeDispatch::test(RuntimeCommand::Procs {
            window_id: Some(self.id),
            pane_id: self.pane,
        });
        cx.update(|cx| dispatch_runtime(dispatch, cx));
        cx.run_until_parked();
        reply
    }
}

#[gpui::test]
fn early_process_query_waits_for_the_same_host_without_consuming_the_ui_handoff(
    cx: &mut TestAppContext,
) {
    let fixture = Fixture::open(cx);
    let first = fixture.query(cx);
    let second = fixture.query(cx);
    assert!(matches!(first.try_recv(), Err(TryRecvError::Empty)));
    // Other requests remain responsive before the mirror reader publishes a PID.
    let (snapshot, response) = RuntimeDispatch::test(RuntimeCommand::Snapshot);
    cx.update(|cx| dispatch_runtime(snapshot, cx));
    assert!(response.try_recv().unwrap().is_ok());
    let pid = std::process::id();
    fixture.pending.pid.store(pid, Ordering::Release);
    cx.background_executor.advance_clock(Duration::from_millis(20));
    cx.run_until_parked();
    for result in [first, second] {
        let tree = result.try_recv().unwrap().unwrap();
        assert_eq!(tree["pane_id"], fixture.pane);
        assert_eq!(tree["root_pid"], pid);
        assert_eq!(tree["processes"][0]["depth"], 0);
        assert!(matches!(result.try_recv(), Err(TryRecvError::Disconnected)));
    }
    fixture.view.update(cx, |view, cx| {
        assert_eq!(view.session.as_ref().unwrap().shell_pid, 0);
        view.remote_files_test_event(Event::Wakeup, cx);
        assert_eq!(view.session.as_ref().unwrap().shell_pid, pid);
    });
    assert_eq!(fixture.query(cx).try_recv().unwrap().unwrap()["root_pid"], pid);
}

#[gpui::test]
fn pending_process_query_rejects_reused_pane_and_late_pid(cx: &mut TestAppContext) {
    let fixture = Fixture::open(cx);
    let reply = fixture.query(cx);
    fixture.view.update(cx, |view, _| {
        let _ = view.install_completion_test_session();
        view.session.as_mut().unwrap().shell_pid = std::process::id();
    });
    fixture.pending.pid.store(std::process::id(), Ordering::Release);
    cx.background_executor.advance_clock(Duration::from_millis(20));
    cx.run_until_parked();
    assert_eq!(reply.try_recv().unwrap().unwrap_err().code, "target_not_found");
}

#[gpui::test]
fn pending_process_query_stops_on_failure_and_preserves_ssh_refusal(cx: &mut TestAppContext) {
    let fixture = Fixture::open(cx);
    let reply = fixture.query(cx);
    fixture.view.update(cx, |view, cx| {
        view.remote_files_test_event(Event::PtyFailure("fixture".into()), cx);
    });
    cx.background_executor.advance_clock(Duration::from_millis(20));
    cx.run_until_parked();
    assert_eq!(reply.try_recv().unwrap().unwrap_err().code, "runtime_unavailable");
    fixture.view.update(cx, |view, _| view.ssh_destination = Some("fixture".into()));
    assert_eq!(
        fixture.query(cx).try_recv().unwrap().unwrap_err().code,
        "remote_process_unavailable"
    );
}

#[gpui::test]
fn pending_process_query_expires_without_sampling_pid_zero(cx: &mut TestAppContext) {
    let fixture = Fixture::open(cx);
    let reply = fixture.query(cx);
    cx.background_executor.advance_clock(Duration::from_secs(4));
    cx.run_until_parked();
    assert_eq!(reply.try_recv().unwrap().unwrap_err().code, "runtime_timeout");
}
