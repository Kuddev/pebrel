//! A hosted pane can be listed before the host publishes its shell PID.
//! Defer only that read, never the entire window or a user's next command.
use std::sync::{Arc, Weak};
use std::time::Duration;

use gpui::{App, Context};
use pebrel_terminal::Term;
use pebrel_terminal::sync::FairMutex;

use super::{ApiError, NebulaWorkspace, RuntimeCommand, RuntimeDispatch, WorkspaceTab};
use crate::gpui_shell::terminal::session::EventProxy;

// Fit inside the normal five-second process-query client timeout, leaving
// time for the bounded native process table read. No idle polling task.
const STARTUP_LIMIT: Duration = Duration::from_secs(3);

type SessionId = Weak<FairMutex<Term<EventProxy>>>;

fn gone() -> ApiError {
    ApiError::new("target_not_found", "the requested terminal was closed, moved or replaced")
}

impl NebulaWorkspace {
    fn process_target(&self, pane_id: u64, cx: &App) -> Result<(SessionId, Option<u32>), ApiError> {
        let view = self
            .tabs
            .iter()
            .find_map(|tab| match tab {
                WorkspaceTab::Terminal { panes, .. } => {
                    panes.iter().find(|p| p.id == pane_id).map(|p| p.view.read(cx))
                },
                _ => None,
            })
            .ok_or_else(gone)?;
        let session = view.runtime_process_session()?;
        Ok((Arc::downgrade(&session.term), session.process_pid()))
    }

    pub(in crate::gpui_shell::workspace) fn dispatch_processes(
        &self,
        dispatch: &Arc<RuntimeDispatch>,
        cx: &mut Context<Self>,
    ) {
        let RuntimeCommand::Procs { window_id, pane_id } = dispatch.command else { unreachable!() };
        let prepared = self
            .runtime_window_requested(window_id)
            .and_then(|()| self.process_target(pane_id, cx));
        let (target, mut pid) = match prepared {
            Ok(source) => source,
            Err(error) => return dispatch.respond(Err(error)),
        };
        let window = self.runtime_window_id;
        let dispatch = dispatch.clone();
        let executor = cx.background_executor().clone();
        let deadline = executor.now() + STARTUP_LIMIT;
        cx.spawn(async move |workspace, cx| {
            let current = |cx: &mut gpui::AsyncApp| {
                workspace
                    .update(cx, |workspace, cx| {
                        let (term, pid) = workspace.process_target(pane_id, cx)?;
                        if !term.ptr_eq(&target) || workspace.runtime_window_id != window {
                            return Err(gone());
                        }
                        Ok(pid)
                    })
                    .map_err(|_| gone())?
            };
            let result = async {
                let mut delay = Duration::from_millis(8);
                while pid.is_none() {
                    let remaining = deadline.saturating_duration_since(executor.now());
                    if remaining.is_zero() {
                        return Err(ApiError::new(
                            "runtime_timeout",
                            "the hosted shell is still starting",
                        ));
                    }
                    executor.timer(delay.min(remaining)).await;
                    delay = (delay * 2).min(Duration::from_millis(100));
                    pid = current(cx)?;
                }
                let root = pid.expect("ready process");
                let result = executor
                    .spawn(async move {
                        let processes =
                            crate::runtime_api::capture_process_tree(window, pane_id, root)?;
                        serde_json::to_value(processes).map_err(|error| {
                            ApiError::new("serialization_failed", error.to_string())
                        })
                    })
                    .await;
                // A replacement can reuse the pane ID and even the numeric PID.
                if current(cx)? != Some(root) {
                    return Err(gone());
                }
                result
            }
            .await;
            dispatch.respond(result);
        })
        .detach();
    }
}
