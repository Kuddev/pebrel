//! 有原生播放后端时的动画状态和替换生命周期。
use super::super::{
    VisualEffects, WallpaperLayout, image_corners, refresh_surface_opacity, show_shader_error,
};
use crate::renderer::image::wallpaper_rect;
use gpui::{App, AppContext, Bounds, Pixels, Window, point, px, size};
#[cfg(feature = "shader-background")]
#[path = "../shader.rs"]
mod shader;

#[derive(Default)]
pub(in crate::gpui_shell::wallpaper) struct Animated {
    effect_config: pebrel_settings::BackgroundEffects,
    #[cfg(feature = "shader-background")]
    shader: Option<gpui::Entity<shader::Shader>>,
}
pub(in crate::gpui_shell::wallpaper) fn source_failed(_: &App) -> bool {
    false
}
pub(in crate::gpui_shell::wallpaper) fn configure(
    rt: &pebrel_settings::RuntimeSettings,
    _: bool,
    cx: &mut App,
) {
    refresh_shader(rt, cx);
}
pub(in crate::gpui_shell::wallpaper) fn reload_media(_: &mut App) {}
pub(in crate::gpui_shell::wallpaper) fn reload_shader(cx: &mut App) {
    #[cfg(feature = "shader-background")]
    if let Some(actor) =
        cx.try_global::<VisualEffects>().and_then(|effects| effects.animated.shader.clone())
    {
        actor.update(cx, |state, cx| state.reload(cx));
    }
    #[cfg(not(feature = "shader-background"))]
    show_shader_error(cx);
}

fn refresh_shader(rt: &pebrel_settings::RuntimeSettings, cx: &mut App) {
    #[cfg(not(feature = "shader-background"))]
    let changed = cx.global::<VisualEffects>().animated.effect_config != rt.background_effects;
    cx.global_mut::<VisualEffects>().animated.effect_config = rt.background_effects.clone();
    #[cfg(feature = "shader-background")]
    {
        if rt.background_effects.preset() == "off" {
            cx.global_mut::<VisualEffects>().animated.shader.take();
        } else {
            let actor = cx.global::<VisualEffects>().animated.shader.clone().unwrap_or_else(|| {
                cx.new(|cx| shader::Shader::new(rt.background_effects.clone(), cx))
            });
            actor.update(cx, |state, cx| {
                state.configure(
                    rt.background_effects.clone(),
                    rt.background_image_opacity > 0.0,
                    cx,
                )
            });
            cx.global_mut::<VisualEffects>().animated.shader = Some(actor);
        }
    }
    #[cfg(not(feature = "shader-background"))]
    if changed && rt.background_effects.preset() != "off" {
        show_shader_error(cx);
    }
}

pub(in crate::gpui_shell::wallpaper) fn shader_ready(cx: &App) -> bool {
    #[cfg(feature = "shader-background")]
    {
        return cx
            .try_global::<VisualEffects>()
            .and_then(|effects| effects.animated.shader.as_ref())
            .is_some_and(|actor| actor.read(cx).has_front());
    }
    #[cfg(not(feature = "shader-background"))]
    {
        let _ = cx;
        false
    }
}

#[cfg(feature = "shader-background")]
pub(in crate::gpui_shell::wallpaper) fn refresh_video_visibility(cx: &mut App) {
    super::scene::refresh_visibility(cx);
}

#[cfg(feature = "shader-background")]
fn paint_shader(
    bounds: Bounds<Pixels>,
    under_chrome: bool,
    layout: WallpaperLayout,
    window: &mut Window,
    cx: &mut App,
) -> bool {
    let Some(actor) = cx.global::<VisualEffects>().animated.shader.clone() else { return false };
    let Some(frame) = actor.update(cx, |state, cx| state.touch(window, cx)) else { return false };
    let native = frame.native();
    let anchor = if layout.cover_chrome {
        Bounds::new(point(px(0.0), px(0.0)), window.viewport_size())
    } else {
        bounds
    };
    let scale = window.scale_factor().max(0.5);
    let (x, y, width, height) = wallpaper_rect(
        f32::from(anchor.size.width) * scale,
        f32::from(anchor.size.height) * scale,
        native.size.width.0 as f32,
        native.size.height.0 as f32,
        layout.fit,
        layout.alignment,
    );
    let target = Bounds::new(
        anchor.origin + point(px(x / scale), px(y / scale)),
        size(px(width / scale), px(height / scale)),
    );
    let radius = if under_chrome { px(0.0) } else { crate::gpui_shell::theme::card_radius(cx) };
    match window.paint_background_shader_image(
        bounds,
        target,
        image_corners(bounds, target, radius),
        &frame.owner,
        &native,
    ) {
        Ok(update) => {
            let ready = update.tile.is_some();
            if ready {
                actor.update(cx, |state, cx| state.mark_presentable(cx));
            }
            if let Some(completion) = update.completion {
                let id = window.window_handle().window_id();
                actor.update(cx, |state, cx| state.wait_for_gpu(id, completion, cx));
            }
            ready
        },
        Err(error) => {
            actor.update(cx, |state, cx| state.fail(&error, cx));
            false
        },
    }
}

pub(in crate::gpui_shell::wallpaper) fn paint(
    bounds: Bounds<Pixels>,
    under_chrome: bool,
    layout: WallpaperLayout,
    window: &mut Window,
    cx: &mut App,
) -> bool {
    #[cfg(feature = "shader-background")]
    if paint_shader(bounds, under_chrome, layout, window, cx) {
        return true;
    }
    false
}

pub(in crate::gpui_shell::wallpaper) fn media_ready(_: &App) -> bool {
    false
}

/// Backends that paint into the GPUI scene never sit below translucent surfaces.
pub(in crate::gpui_shell::wallpaper) fn underlay_ready(_: &App) -> bool {
    false
}
pub(in crate::gpui_shell::wallpaper) fn video_available() -> bool {
    true
}

pub(in crate::gpui_shell::wallpaper) fn shader_available() -> bool {
    cfg!(feature = "shader-background")
}

pub(in crate::gpui_shell::wallpaper) fn media_available(
    kind: pebrel_settings::BackgroundMediaKind,
) -> bool {
    match kind {
        pebrel_settings::BackgroundMediaKind::Image
        | pebrel_settings::BackgroundMediaKind::Video => true,
        pebrel_settings::BackgroundMediaKind::Gif => cfg!(feature = "gif-background"),
    }
}
