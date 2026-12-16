//! Mirror the desktop Settings portal's motion preference into the GPUI application.
use ashpd::desktop::settings::{APPEARANCE_NAMESPACE, REDUCED_MOTION_KEY, ReducedMotion, Settings};
use futures::StreamExt as _;
use gpui::{App, AsyncApp, Global, Task};

const GNOME_INTERFACE: &str = "org.gnome.desktop.interface";
const GNOME_ANIMATIONS: &str = "enable-animations";

struct Registration {
    _updates: Task<()>,
}

impl Global for Registration {}

pub(crate) fn observe(cx: &mut App) {
    // Keep the initial frame while the session bus resolves the desktop's preference.
    cx.set_reduce_motion(true);
    let updates = cx.spawn(async move |cx| {
        if let Err(error) = watch(cx).await {
            log::debug!("Desktop motion preference unavailable: {error}");
            cx.update(|app| app.set_reduce_motion(false));
        }
    });
    cx.set_global(Registration { _updates: updates });
}

async fn watch(cx: &AsyncApp) -> ashpd::Result<()> {
    let settings = Settings::new().await?;
    let mut updates = settings.receive_setting_changed().await?;
    let initial = current(&settings).await.unwrap_or_default();
    cx.update(|app| app.set_reduce_motion(initial));
    while let Some(update) = updates.next().await {
        if matches!(
            (update.namespace(), update.key()),
            (APPEARANCE_NAMESPACE, REDUCED_MOTION_KEY) | (GNOME_INTERFACE, GNOME_ANIMATIONS)
        ) && let Ok(reduced) = current(&settings).await
        {
            cx.update(|app| app.set_reduce_motion(reduced));
        }
    }
    Ok(())
}

async fn current(settings: &Settings) -> ashpd::Result<bool> {
    if let Ok(motion) = settings.reduced_motion().await {
        return Ok(motion == ReducedMotion::ReducedMotion);
    }
    // Older GNOME and GTK portals export the GSettings key with inverse polarity.
    settings.read::<bool>(GNOME_INTERFACE, GNOME_ANIMATIONS).await.map(|enabled| !enabled)
}

#[cfg(all(test, feature = "gpui-test-support"))]
#[gpui::test]
fn the_first_render_waits_for_the_desktop_preference(cx: &mut gpui::TestAppContext) {
    cx.update(|app| {
        app.set_reduce_motion(false);
        crate::platform::observe_reduced_motion(app);
        assert!(app.reduce_motion());
        app.remove_global::<Registration>();
    });
}
