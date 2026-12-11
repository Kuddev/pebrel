//! Custom theme cleanup, deletion, and appearance control synchronization.
use super::appearance_picker::AppearanceSelection;
use super::*;
use crate::i18n::Message;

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

impl SettingsPane {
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
        let fit = self.runtime.background_image_fit.clone().unwrap_or_default();
        self.sync_select("background_image_fit", &fit, window, cx);
        let alignment = self.runtime.background_image_alignment.clone().unwrap_or_default();
        self.sync_select("background_image_alignment", &alignment, window, cx);
        self.sync_select(
            "cursor_shape",
            self.runtime.cursor_shape.map_or("", |shape| shape.settings_value()),
            window,
            cx,
        );
    }

    pub(super) fn clear_background_image(&mut self, window: &mut Window, cx: &mut Context<Self>) {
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

    pub(super) fn confirm_delete_custom_theme(
        &mut self,
        index: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(picker) = self.appearance_picker.as_ref() else { return };
        if picker.apply_busy || picker.custom_loading {
            return;
        }
        let Some(document) = picker.custom_themes.get(index) else { return };
        if document.is_builtin() {
            return;
        }
        let name = document.name().to_owned();
        let session_seq = picker.custom_load_seq;
        let language = crate::gpui_shell::config::ui_language(cx);
        let body = language.format(Message::ThemePickerDeleteBody, &[("name", &name)]);
        let pane = cx.entity().downgrade();
        window.open_dialog(cx, move |dialog, window, _cx| {
            let pane = pane.clone();
            confirm_dialog(
                dialog,
                window,
                language.text(Message::ThemePickerDeleteTitle),
                body.clone(),
                language.text(Message::CommonDelete),
                language.text(Message::CommonCancel),
                ButtonVariant::Danger,
            )
            .on_ok(move |_, window, cx| {
                let _ = pane.update(cx, |this, cx| {
                    this.delete_custom_theme(index, session_seq, window, cx);
                });
                true
            })
        });
    }

    fn delete_custom_theme(
        &mut self,
        index: usize,
        session_seq: u64,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(picker) = self.appearance_picker.as_mut() else { return };
        if picker.custom_load_seq != session_seq || picker.apply_busy || picker.custom_loading {
            return;
        }
        let Some(document) = picker.custom_themes.get(index).cloned() else { return };
        let Some(id) = document.id().map(str::to_owned) else { return };
        let name = document.name().to_owned();
        let revision = document.revision();
        let fallback_base = picker
            .custom_definitions
            .get(index)
            .map(|definition| definition.base)
            .unwrap_or(self.runtime.theme);
        let was_active = self.runtime.custom_theme.as_deref() == Some(id.as_str());
        let fallback_updates = if was_active {
            let mut updates =
                crate::gpui_shell::theme::theme_card_persist_updates(fallback_base).to_vec();
            updates.push(("custom_theme", String::new()));
            updates.push(("theme_foreground", String::new()));
            if let Some(definition) = picker.custom_definitions.get(index) {
                updates.extend(custom_theme_effect_reset_updates(
                    &self.runtime,
                    &definition.effects,
                    true,
                ));
            }
            Some(updates)
        } else {
            None
        };
        picker.apply_busy = true;
        picker.error = None;
        let runtime_updates = fallback_updates.clone();
        let executor = cx.background_executor().clone();
        cx.spawn_in(window, async move |this, cx| {
            let result = executor
                .spawn(async move {
                    let store = crate::theme_library::ThemeLibraryStore::default();
                    store.delete(&id, revision).map_err(|error| error.to_string())?;
                    let next_revision = if let Some(updates) = fallback_updates {
                        let pref_rev = crate::theme_library::preferences::load()
                            .map_err(|error| error.to_string())?;
                        crate::theme_library::preferences::save(&pref_rev, &updates)
                            .map_err(|error| error.to_string())?
                    } else {
                        crate::theme_library::preferences::load()
                            .map_err(|error| error.to_string())?
                    };
                    Ok::<_, String>(next_revision)
                })
                .await;
            let _ = this.update_in(cx, |this, window, cx| {
                this.finish_delete_custom_theme(
                    session_seq,
                    index,
                    name,
                    fallback_base,
                    runtime_updates,
                    result,
                    window,
                    cx,
                );
            });
        })
        .detach();
        cx.notify();
    }

    #[allow(clippy::too_many_arguments)]
    fn finish_delete_custom_theme(
        &mut self,
        session_seq: u64,
        index: usize,
        name: String,
        fallback_base: ThemeName,
        runtime_updates: Option<Vec<(&'static str, String)>>,
        result: Result<crate::theme_library::preferences::PreferenceRevision, String>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let current = self
            .appearance_picker
            .as_ref()
            .is_some_and(|picker| picker.custom_load_seq == session_seq);
        if !current {
            return;
        }
        let language = crate::gpui_shell::config::ui_language(cx);
        match result {
            Ok(next_revision) => {
                if let Some(updates) = runtime_updates {
                    self.apply_persisted_runtime(&updates, cx);
                    self.sync_appearance_controls(window, cx);
                    self.sync_background_color_picker(window, cx);
                }
                if let Some(picker) = self.appearance_picker.as_mut() {
                    picker.apply_busy = false;
                    picker.error = None;
                    picker.preference_revision = Ok(next_revision);
                    picker.remove_custom_theme(index, fallback_base, cx);
                }
                crate::gpui_shell::toast::toast(
                    window,
                    cx,
                    crate::gpui_shell::toast::ToastKind::Success,
                    language.format(Message::ThemePickerDeleted, &[("name", &name)]),
                );
            },
            Err(error) => {
                if let Some(picker) = self.appearance_picker.as_mut() {
                    picker.apply_busy = false;
                    picker.error = Some(
                        language.format(Message::ThemePickerDeleteError, &[("error", &error)]),
                    );
                }
            },
        }
        cx.notify();
    }
}
