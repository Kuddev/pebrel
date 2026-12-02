//! Keep the process's native icons aligned with preferences saved by another instance.

use gpui::{App, Global, Task};
use std::time::Duration;

struct SettingsObservation {
    _task: Task<()>,
}

impl Global for SettingsObservation {}

pub(crate) fn observe_settings(cx: &mut App) {
    if cx.has_global::<SettingsObservation>() {
        return;
    }
    let executor = cx.background_executor().clone();
    let task = cx.spawn(async move |cx| {
        loop {
            executor.timer(Duration::from_secs(1)).await;
            let before_read = super::selection().snapshot();
            // Use the shared loader's configured defaults and path semantics. A
            // failed read retains the current icon instead of applying defaults.
            let icon = executor
                .spawn(async {
                    nebula_settings::RawSettings::try_load()
                        .map(|raw| nebula_settings::RuntimeSettings::from_raw(&raw).app_icon)
                })
                .await;
            if let Ok(icon) = icon {
                cx.update(|cx| {
                    if super::selection().accepts(before_read) {
                        crate::gpui_shell::apply_app_icon(icon, cx);
                    }
                });
            }
        }
    });
    // The task belongs to the app, including while all windows are hidden. Its
    // removal cancels the timer/read loop; no thread or detached poller is added.
    cx.set_global(SettingsObservation { _task: task });
}
