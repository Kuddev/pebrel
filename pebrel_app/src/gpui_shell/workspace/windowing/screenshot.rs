//! Resolve only a registered Pebrel window. A native capture never activates or reveals it.
use super::{ApiError, App, Arc, RuntimeDispatch, WindowEntry, entries_by_mru, entry_by_id};
use crate::platform::window_capture::{self, Target};
use crate::runtime_api::capture::{self, Request};
use std::io;

fn unavailable() -> ApiError {
    ApiError::new("capture_unavailable", "the Pebrel window is not drawable")
}

fn native_error(error: io::Error) -> ApiError {
    match error.kind() {
        io::ErrorKind::Unsupported => ApiError::new(
            "capture_unsupported",
            "native capture is unavailable for this window or display",
        ),
        io::ErrorKind::TimedOut => ApiError::new("capture_timeout", "native capture timed out"),
        _ => unavailable(),
    }
}

pub(super) fn resolve(id: Option<u64>, cx: &mut App) -> Result<WindowEntry, ApiError> {
    let missing = || ApiError::new("target_not_found", "no matching Pebrel window");
    if let Some(id) = id {
        // In particular, do not fall through to the MRU window on a stale ID.
        return entry_by_id(id, cx).ok_or_else(missing);
    }
    let mut visible = entries_by_mru(cx)
        .into_iter()
        .filter(|entry| entry.workspace.upgrade().is_some_and(|w| !w.read(cx).window_hidden));
    let first = visible.next().ok_or_else(missing)?;
    if visible.next().is_some() {
        return Err(ApiError::new(
            "ambiguous_window",
            "specify window_id when multiple windows exist",
        ));
    }
    Ok(first)
}

fn identity(entry: &WindowEntry, cx: &mut App) -> Result<(Target, String), ApiError> {
    entry
        .handle
        .update(cx, |_, window, cx| {
            let workspace = entry.workspace.upgrade().ok_or_else(unavailable)?;
            let state = workspace.read(cx);
            state.runtime_window_requested(Some(entry.runtime_window_id))?;
            if state.window_hidden {
                return Err(unavailable());
            }
            let tab = state.tab_meta.get(state.active).ok_or_else(unavailable)?;
            Ok((window_capture::target(window).map_err(native_error)?, tab.runtime_id.0.clone()))
        })
        .map_err(|_| unavailable())?
}

pub(super) fn start(
    entry: WindowEntry,
    request: Request,
    dispatch: Arc<RuntimeDispatch>,
    cx: &mut App,
) {
    let expected = match identity(&entry, cx) {
        Ok(value) => value,
        Err(error) => return dispatch.respond(Err(error)),
    };
    let (target, id) = (expected.0, entry.runtime_window_id);
    let work = cx.background_executor().spawn(async move {
        let frame = target.read().map_err(native_error)?;
        capture::render(id, frame, &request)
    });
    cx.spawn(async move |cx| {
        let result = work.await.and_then(|mut result| {
            cx.update(|cx| {
                let live = entry_by_id(id, cx).ok_or_else(unavailable)?;
                if identity(&live, cx)? != expected {
                    return Err(ApiError::new(
                        "capture_changed",
                        "window or active tab changed during capture",
                    ));
                }
                result["tab_id"] = serde_json::Value::String(expected.1);
                Ok(result)
            })
        });
        dispatch.respond(result);
    })
    .detach();
}

#[cfg(all(test, feature = "gpui-test-support"))]
#[gpui::test]
fn never_retargets_an_unknown_window(cx: &mut gpui::TestAppContext) {
    use super::transfer_tests::{initialize_test, open_test_window};
    initialize_test(cx);
    cx.update(|cx| {
        let (one, _first) = open_test_window(cx, 0);
        let (two, _second) = open_test_window(cx, 0);
        assert_eq!(resolve(Some(one), cx).unwrap().runtime_window_id, one);
        assert_eq!(resolve(Some(two), cx).unwrap().runtime_window_id, two);
        assert_eq!(resolve(Some(u64::MAX), cx).err().unwrap().code, "target_not_found");
        assert_eq!(resolve(None, cx).err().unwrap().code, "ambiguous_window");
    });
}
