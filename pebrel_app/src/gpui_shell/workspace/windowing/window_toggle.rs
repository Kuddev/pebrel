//! Global recall owns visibility only; windows, tabs and PTYs keep their identity.
use super::*;
use std::collections::HashSet;

#[derive(Default)]
struct ShortcutHidden(HashSet<u64>);
impl Global for ShortcutHidden {}

pub(crate) fn toggle_regular_window(cx: &mut App, token: Option<&str>) {
    if !cx.has_global::<WindowRegistry>() {
        return;
    }
    let Some(entry) = entries_by_mru(cx).into_iter().next() else { return };
    if !cx.has_global::<ShortcutHidden>() {
        cx.set_global(ShortcutHidden::default());
    }
    let hide = entry
        .handle
        .update(cx, |_, window, cx| {
            entry.workspace.upgrade().is_some_and(|workspace| {
                !workspace.read(cx).window_hidden && window.is_window_active()
            })
        })
        .unwrap_or(false);
    if hide {
        let hidden = entry
            .handle
            .update(cx, |_, window, cx| {
                if !crate::gpui_shell::hide_native_window(window) {
                    return false;
                }
                let _ = entry.workspace.update(cx, |workspace, cx| {
                    workspace.window_hidden = true;
                    cx.notify();
                });
                true
            })
            .unwrap_or(false);
        if hidden {
            cx.global_mut::<ShortcutHidden>().0.insert(entry.runtime_window_id);
        }
    } else {
        // This shared native recall restores minimized HWNDs and preserves pane focus.
        let _ = entry.handle.update(cx, |_, window, _| {
            crate::gpui_shell::reveal_native_window(window);
        });
        focus_notification(None, cx);
        cx.global_mut::<ShortcutHidden>().0.remove(&entry.runtime_window_id);
        if let Some(token) = token {
            let _ =
                entry.handle.update(cx, |_, window, _| window.activate_window_with_token(token));
        }
    }
    publish_runtime_snapshot(cx);
}

/// Changing or disabling the shortcut cannot strand one of its hidden windows.
pub(crate) fn reveal_shortcut_hidden_windows(cx: &mut App) {
    if !cx.has_global::<ShortcutHidden>() || !cx.has_global::<WindowRegistry>() {
        return;
    }
    let hidden = std::mem::take(&mut cx.global_mut::<ShortcutHidden>().0);
    for entry in entries_by_mru(cx) {
        if hidden.contains(&entry.runtime_window_id) {
            focus_entry(&entry, None, cx);
        }
    }
    publish_runtime_snapshot(cx);
}
