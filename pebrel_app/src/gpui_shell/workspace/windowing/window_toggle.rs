//! Global recall owns visibility only; windows, tabs and PTYs keep their identity.
use super::*;

#[derive(Default)]
struct ShortcutHidden(Option<u64>);
impl Global for ShortcutHidden {}

pub(crate) fn toggle_regular_window(cx: &mut App, token: Option<&str>) {
    if !cx.has_global::<WindowRegistry>() {
        return;
    }
    let entries = entries_by_mru(cx);
    if !cx.has_global::<ShortcutHidden>() {
        cx.set_global(ShortcutHidden::default());
    }
    // Hiding a window can let the OS activate another workspace. Recall the
    // window this shortcut hid before consulting the resulting MRU order.
    let hidden = cx.global::<ShortcutHidden>().0.and_then(|id| {
        entries
            .iter()
            .find(|entry| {
                entry.runtime_window_id == id
                    && entry
                        .workspace
                        .upgrade()
                        .is_some_and(|workspace| workspace.read(cx).window_hidden)
            })
            .cloned()
    });
    // Closed or externally revealed windows no longer belong to this action.
    cx.global_mut::<ShortcutHidden>().0 = hidden.as_ref().map(|entry| entry.runtime_window_id);
    let Some(entry) = hidden.or_else(|| entries.into_iter().next()) else { return };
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
                    workspace.set_window_hidden(true, cx);
                    cx.notify();
                });
                true
            })
            .unwrap_or(false);
        if hidden {
            cx.global_mut::<ShortcutHidden>().0 = Some(entry.runtime_window_id);
        }
    } else if reveal_entry(&entry, token, cx) {
        cx.global_mut::<ShortcutHidden>().0 = None;
    }
    publish_runtime_snapshot(cx);
}

fn reveal_entry(entry: &WindowEntry, token: Option<&str>, cx: &mut App) -> bool {
    let revealed = entry
        .handle
        .update(cx, |_, window, cx| {
            if !crate::gpui_shell::reveal_native_window(window) {
                return false;
            }
            entry.workspace.update(cx, |workspace, _| workspace.window_hidden = false).is_ok()
        })
        .unwrap_or(false);
    if !revealed {
        return false;
    }
    // Focus this entry directly; notification selection can choose a different
    // active window after the native visibility change.
    focus_entry(entry, None, cx);
    if let Some(token) = token {
        let _ = entry.handle.update(cx, |_, window, _| window.activate_window_with_token(token));
    }
    true
}

/// Changing or disabling the shortcut restores the window it owns.
pub(crate) fn reveal_shortcut_hidden_windows(cx: &mut App) {
    if !cx.has_global::<ShortcutHidden>() || !cx.has_global::<WindowRegistry>() {
        return;
    }
    let Some(hidden) = cx.global_mut::<ShortcutHidden>().0.take() else { return };
    if let Some(entry) =
        entries_by_mru(cx).into_iter().find(|entry| entry.runtime_window_id == hidden)
        && !reveal_entry(&entry, None, cx)
    {
        cx.global_mut::<ShortcutHidden>().0 = Some(hidden);
    }
    publish_runtime_snapshot(cx);
}
