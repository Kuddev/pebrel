//! One decoded source and playback clock serve every window that paints the wallpaper.
use super::implementation;
use crate::gpui_shell::wallpaper::{
    VisualEffects, WallpaperLayout, image_corners, media_bounds, refresh_surface_opacity,
    show_media_error,
};
use crate::platform::background_media;
use gpui::{App, AppContext, Bounds, Entity, Pixels, Window, point, px};
use pebrel_settings::{BackgroundMediaKind, RuntimeSettings};

#[path = "../playback.rs"]
mod playback;
use playback::Playback;

#[derive(Default)]
pub(in crate::gpui_shell::wallpaper) struct Sources {
    current: Option<Entity<Playback>>,
    previous: Option<Entity<Playback>>,
}

pub(in crate::gpui_shell::wallpaper) fn source_failed(cx: &App) -> bool {
    cx.global::<VisualEffects>().scene_media.current.as_ref().is_some_and(|s| s.read(cx).failed())
        || implementation::source_failed(cx)
}

pub(in crate::gpui_shell::wallpaper) fn configure(
    rt: &RuntimeSettings,
    changed: bool,
    cx: &mut App,
) {
    let decodes = background_media::decodes(rt.background_media_kind);
    // A decoded GIF also clears a previous native underlay and updates shader settings.
    implementation::configure(rt, changed && !decodes, cx);
    if !decodes {
        cx.global_mut::<VisualEffects>().scene_media = Sources::default();
        return;
    }
    if changed {
        restart(cx);
    }
    refresh_visibility(cx);
}

pub(super) fn refresh_visibility(cx: &mut App) {
    let Some(effects) = cx.try_global::<VisualEffects>() else { return };
    let enabled = effects.layout.opacity > 0.0 && !implementation::shader_ready(cx);
    if let Some(source) = effects.scene_media.current.clone() {
        source.update(cx, |state, cx| state.set_enabled(enabled, cx));
    }
}

fn restart(cx: &mut App) {
    let effects = cx.global_mut::<VisualEffects>();
    let path = effects.wallpaper.as_ref().map(|wp| wp.path.clone());
    let kind = effects.kind;
    if let Some(old) = effects.scene_media.current.take() {
        let ready = old.read(cx).has_front();
        old.update(cx, |state, _| state.freeze());
        if ready {
            cx.global_mut::<VisualEffects>().scene_media.previous = Some(old);
        }
    }
    if path.is_none() {
        cx.global_mut::<VisualEffects>().scene_media.previous.take();
    }
    let next = path.map(|path| cx.new(|cx| Playback::new(path, kind, cx)));
    cx.global_mut::<VisualEffects>().scene_media.current = next;
}

pub(in crate::gpui_shell::wallpaper) fn reload_media(cx: &mut App) {
    if cx.try_global::<VisualEffects>().is_some_and(|e| background_media::decodes(e.kind)) {
        restart(cx);
        refresh_visibility(cx);
        cx.refresh_windows();
    } else {
        implementation::reload_media(cx);
    }
}

pub(in crate::gpui_shell::wallpaper) fn video_available() -> bool {
    background_media::decodes(BackgroundMediaKind::Video) || implementation::video_available()
}

pub(in crate::gpui_shell::wallpaper) fn media_available(kind: BackgroundMediaKind) -> bool {
    background_media::decodes(kind) || implementation::media_available(kind)
}

pub(in crate::gpui_shell::wallpaper) fn media_ready(cx: &App) -> bool {
    let sources = &cx.global::<VisualEffects>().scene_media;
    sources.current.iter().chain(&sources.previous).any(|source| source.read(cx).has_front())
        || implementation::media_ready(cx)
}

pub(in crate::gpui_shell::wallpaper) fn paint(
    bounds: Bounds<Pixels>,
    under_chrome: bool,
    layout: WallpaperLayout,
    window: &mut Window,
    cx: &mut App,
) -> bool {
    if implementation::paint(bounds, under_chrome, layout, window, cx) {
        return true;
    }
    let effects = cx.global::<VisualEffects>();
    if !background_media::decodes(effects.kind) || effects.wallpaper.is_none() {
        return false;
    }
    let sources = &effects.scene_media;
    let current = sources.current.clone();
    let previous = sources.previous.clone();
    let Some((actor, (front, stream))) = current.into_iter().chain(previous).find_map(|actor| {
        actor.update(cx, |s, cx| s.touch(window, cx)).map(|frame| (actor, frame))
    }) else {
        return false;
    };
    let anchor = if layout.cover_chrome {
        Bounds::new(point(px(0.0), px(0.0)), window.viewport_size())
    } else {
        bounds
    };
    let dimensions = front.image.size(0);
    let target = media_bounds(
        (dimensions.width.0 as u32, dimensions.height.0 as u32),
        layout,
        anchor,
        window.scale_factor().max(0.5),
    );
    let radius = if under_chrome { px(0.0) } else { crate::gpui_shell::theme::card_radius(cx) };
    let corners = image_corners(bounds, target, radius);
    let result = if let Some(stream) = stream {
        let frame = gpui::StreamImageFrame {
            sequence: front.sequence,
            size: dimensions,
            row_stride: dimensions.width.0 as usize * 4,
            pixels: front.image.as_bytes(0).unwrap(),
        };
        window
            .paint_stream_image(bounds, target, corners, &stream, &frame, false)
            .map(|update| (update.tile.is_some(), update.completion))
    } else {
        window
            .paint_image(bounds, target, corners, front.image.clone(), 0, false)
            .map(|()| (true, None))
    };
    let id = window.window_handle().window_id();
    match result {
        Ok((ready, completion)) => {
            actor.update(cx, |state, cx| {
                if ready {
                    state.mark_presentable(id, front.sequence, cx);
                }
                if let Some(completion) = completion {
                    state.wait_for_gpu(id, completion, cx);
                }
            });
            ready
        },
        Err(error) => {
            log::warn!("wallpaper frame presentation failed: {error:#}");
            actor.update(cx, |state, cx| state.fail(cx));
            false
        },
    }
}
