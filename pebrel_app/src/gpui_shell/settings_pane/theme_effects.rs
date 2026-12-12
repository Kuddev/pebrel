//! Custom theme effect cleanup and appearance control synchronization.
use super::*;

/// Build preference updates that revert wallpaper/material overrides injected by
/// a custom theme. Only fields matching the theme's own declared overrides are
/// reset, so unrelated user preferences stay intact.
pub(super) fn custom_theme_effect_reset_updates(
    runtime: &RuntimeSettings,
    effects: &pebrel_settings::ThemeEffects,
    clear_image: bool,
) -> Vec<(&'static str, String)> {
    let mut updates = Vec::new();
    let bundled_image = effects.background_image.as_deref().filter(|path| !path.trim().is_empty());
    if clear_image
        && bundled_image.is_some()
        && runtime.background_image.as_deref() == bundled_image
    {
        updates.push(("background_image", String::new()));
    }
    if effects.opacity.is_some_and(|opacity| opacity < 1.0)
        && (runtime.opacity < 1.0)
        && (effects.opacity.is_some_and(|opacity| (runtime.opacity - opacity).abs() < 0.015)
            || !clear_image)
    {
        updates.push(("opacity", "1.00".to_owned()));
    }
    if effects.background_image_cover_chrome == Some(true) && runtime.background_image_cover_chrome
    {
        updates.push(("background_image_cover_chrome", "0".to_owned()));
    }
    if effects
        .blur
        .is_some_and(|blur| blur != pebrel_settings::BlurModeName::None && blur == runtime.blur)
    {
        updates.push(("blur", pebrel_settings::BlurModeName::None.settings_value().to_owned()));
    }
    updates
}

/// Merge preference updates without duplicate keys; later entries in `overrides`
/// win over entries in `base` so `pebrel_settings::apply_updates` never writes
/// duplicate lines for the same key.
pub(super) fn merge_preference_updates(
    base: Vec<(&'static str, String)>,
    overrides: Vec<(&'static str, String)>,
) -> Vec<(&'static str, String)> {
    let mut merged: Vec<(&'static str, String)> = Vec::with_capacity(base.len() + overrides.len());
    for (key, value) in base.into_iter().chain(overrides) {
        if let Some(existing) = merged.iter_mut().find(|(existing_key, _)| *existing_key == key) {
            existing.1 = value;
        } else {
            merged.push((key, value));
        }
    }
    merged
}

impl SettingsPane {
    /// Compute reset updates for effects injected by the currently active custom
    /// theme, if any.
    pub(super) fn active_custom_theme_effect_reset_updates(
        &self,
        clear_image: bool,
        cx: &App,
    ) -> Vec<(&'static str, String)> {
        if !self.runtime.custom_theme.as_deref().is_some_and(|id| !id.trim().is_empty()) {
            return Vec::new();
        }
        let resolved = crate::gpui_shell::theme::resolved_theme(cx);
        let Some(effects) = resolved.effects() else {
            return Vec::new();
        };
        custom_theme_effect_reset_updates(&self.runtime, effects, clear_image)
    }

    /// Keep slider thumbs and dropdown selections synchronized with `self.runtime`
    /// after theme changes, background resets, or settings reloads.
    pub(super) fn sync_appearance_controls(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let opacity = self.runtime.opacity;
        self.opacity_slider.update(cx, |slider, cx| slider.set_value(opacity, window, cx));
        let wallpaper_opacity = self.runtime.background_image_opacity;
        self.wallpaper_opacity_slider
            .update(cx, |slider, cx| slider.set_value(wallpaper_opacity, window, cx));
        self.sync_select("blur", self.runtime.blur.settings_value(), window, cx);
        self.sync_select(
            "background_media_kind",
            self.runtime.background_media_kind.settings_value(),
            window,
            cx,
        );
        let fit = crate::renderer::image::BackgroundImageFit::parse(
            self.runtime.background_image_fit.as_deref().unwrap_or(""),
        )
        .unwrap_or_default()
        .settings_value();
        self.sync_select("background_image_fit", fit, window, cx);
        let alignment = crate::renderer::image::BackgroundImageAlignment::parse(
            self.runtime.background_image_alignment.as_deref().unwrap_or(""),
        )
        .unwrap_or_default()
        .settings_value();
        self.sync_select("background_image_alignment", alignment, window, cx);
        self.sync_select(
            "cursor_shape",
            self.runtime.cursor_shape.map_or("", |shape| shape.settings_value()),
            window,
            cx,
        );
    }

    pub(super) fn clear_background_image(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.slider_persist = None;
        self.media_picker_generation = self.media_picker_generation.wrapping_add(1);
        self.media_picker.take();
        let mut updates = vec![("background_image", String::new())];
        let resolved = crate::gpui_shell::theme::resolved_theme(cx);
        if let Some(effects) = resolved.effects() {
            let bundled_image =
                effects.background_image.as_deref().is_some_and(|path| !path.trim().is_empty());
            if bundled_image {
                updates.extend(custom_theme_effect_reset_updates(&self.runtime, effects, false));
            }
        }
        self.persist(&updates, cx);
        self.sync_appearance_controls(window, cx);
    }
}
