use std::fs::{self, OpenOptions};
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

const RESET_KEYS: &[&str] = &[
    "scrollback_lines",
    "scroll_speed",
    "scrollbar_visibility",
    "language",
    "theme",
    "app_icon",
    "follow_system_theme",
    "font_family",
    "font_family_cjk",
    "ui_font_family",
    "ui_font_size",
    "font_size",
    "ctrl_wheel_font_zoom",
    "automatic_command_views",
    "ligatures",
    crate::TextAntialiasing::KEY,
    "cursor_shape",
    "cursor_blink",
    "cursor_motion",
    "copy_on_select",
    "focus_follows_mouse",
    "dim_inactive_panes",
    "multiline_paste_confirm",
    "tab_close_visible",
    "static_tab_titles",
    "terminal_proxy",
    "refresh_environment",
    "powerline",
    "powershell_native_prompt",
    "shell",
    "executor",
    "startup_directory",
    "ghost",
    "accept",
    "completion_style",
    crate::command_history::COMMAND_HISTORY_PERSIST,
    "prompt_suggestions_enabled",
    "prompt_suggestions_provider_id",
    "prompt_suggestions_model",
    "cjk_bold_regular",
    "tabs_position",
    "tab_reveal",
    "density",
    "new_tab_position",
    "windowing_behavior",
    "cell_width_mode",
    "vcs_display",
    "bell",
    "ai_toasts",
    "notification_duration",
    "fetch",
    "auto_check_updates",
    "auto_download_updates",
    "keep_session",
    "tab_sleep_minutes",
    "restore_session",
    "resume_ai",
    "tray",
    "silent_start",
    "blur",
    "opacity",
    "settings_follow_opacity",
    "tab_bar_opacity",
    "tab_bar_blur",
    "background",
    "theme_foreground",
    "custom_theme",
    "background_image",
    "background_media_kind",
    "background_image_opacity",
    "background_image_fit",
    "background_image_alignment",
    "background_image_cover_chrome",
    "background_effect_grain",
    "background_effect_neon_vortex",
    "background_effect_aurora_ribbons",
    "background_effect_liquid_silk",
    "background_wgsl_enabled",
    "background_wgsl_path",
    "background_shader_speed",
    "background_shader_frame_rate",
    "background_shader_parameter",
    "terminal_effect_enabled",
    "terminal_effect_path",
    "terminal_effect_path_2",
    "terminal_effect_path_3",
    "terminal_effect_path_4",
    "terminal_effect_path_5",
    "terminal_effect_path_6",
    "terminal_effect_path_7",
    "terminal_effect_path_8",
    "terminal_effect_animation",
    "terminal_effect_speed",
    "terminal_effect_frame_rate",
    "terminal_effect_parameter_1",
    "terminal_effect_parameter_2",
    "terminal_effect_parameter_3",
    "terminal_effect_parameter_4",
    "panel_resize",
    "sidebar_w",
    "ssh_proxy_mode",
    "ssh_proxy_url",
    "ssh_proxy_no_proxy",
    "quick_terminal_hotkey",
    "window_toggle_hotkey",
    "quick_terminal_mode",
    "quick_terminal_width",
    "quick_terminal_height",
    "pane_card_radius",
    "pane_card_gutter",
    "pane_card_shadow",
    "pane_card_divider",
    "keybind",
];

static RESET_SEQUENCE: AtomicU64 = AtomicU64::new(0);

pub fn restore_default_settings() -> io::Result<Option<PathBuf>> {
    restore_defaults_at(&super::settings_path())
}

fn default_settings_text(text: &str) -> String {
    text.split_inclusive('\n')
        .filter(|line| {
            !line.split_once('=').is_some_and(|(key, _)| {
                RESET_KEYS.iter().any(|known| key.trim().eq_ignore_ascii_case(known))
            })
        })
        .collect()
}

fn restore_defaults_at(path: &Path) -> io::Result<Option<PathBuf>> {
    let original = match fs::read_to_string(path) {
        Ok(text) => Some(text),
        Err(error) if error.kind() == io::ErrorKind::NotFound => None,
        Err(error) => return Err(error),
    };
    let restored = default_settings_text(original.as_deref().unwrap_or_default());
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    let timestamp = SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_nanos();
    let sequence = RESET_SEQUENCE.fetch_add(1, Ordering::Relaxed);
    let suffix = format!("{timestamp}-{}-{sequence}", std::process::id());
    let backup =
        original.as_ref().map(|_| path.with_extension(format!("before-reset-{suffix}.bak")));
    if let (Some(text), Some(backup)) = (&original, &backup) {
        let mut file = OpenOptions::new().write(true).create_new(true).open(backup)?;
        file.write_all(text.as_bytes())?;
        file.sync_all()?;
    }
    let temporary = path.with_extension(format!("reset-{suffix}.tmp"));
    let mut file = OpenOptions::new().write(true).create_new(true).open(&temporary)?;
    let written = file.write_all(restored.as_bytes()).and_then(|_| file.sync_all());
    drop(file);
    let result = written.and_then(|_| fs::rename(&temporary, path));
    if result.is_err() {
        let _ = fs::remove_file(&temporary);
    }
    result.map(|_| backup)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{RawSettings, RuntimeSettings};

    #[test]
    fn reset_removes_the_global_window_shortcut() {
        let reset = default_settings_text("window_toggle_hotkey=ctrl+alt+p\ncustom=keep\n");
        assert_eq!(reset, "custom=keep\n");
        assert!(
            RuntimeSettings::from_raw(&RawSettings::from_text(&reset))
                .window_toggle_hotkey
                .is_empty()
        );
    }

    #[test]
    fn reset_turns_off_automatic_tab_sleep() {
        let text = default_settings_text("tab_sleep_minutes=15\ncustom=keep\n");
        let runtime = RuntimeSettings::from_raw(&RawSettings::from_text(&text));
        assert_eq!(runtime.tab_sleep, crate::TabSleep::Off);
        assert!(text.contains("custom=keep"));
    }

    #[test]
    fn reset_restores_auto_scrollbar_visibility() {
        let text = default_settings_text("scrollbar_visibility=always\ncustom=keep\n");
        assert_eq!(
            RuntimeSettings::from_raw(&RawSettings::from_text(&text)).scrollbar_visibility,
            crate::ScrollbarVisibility::Auto,
        );
        assert!(text.contains("custom=keep"));
    }

    #[test]
    fn reset_preserves_explicit_hook_authorization_and_opt_out() {
        let text = "ai_hooks=0\nai_hooks_claude=0\nai_hooks_codex=1\nai_hooks_grok=1\n";
        let restored = RawSettings::from_text(&default_settings_text(text));
        let original = RawSettings::from_text(text);
        for agent in crate::AgentHook::ALL {
            assert_eq!(agent.enabled(&original), agent.enabled(&restored));
        }
    }

    #[test]
    fn reset_restores_scrolling_defaults_and_preserves_unknown_keys() {
        let restored =
            default_settings_text("scrollback_lines=100000\nscroll_speed=4.00\ncustom=keep\n");
        assert_eq!(restored, "custom=keep\n");
        let runtime = RuntimeSettings::from_raw(&RawSettings::from_text(&restored));
        assert_eq!(runtime.scrollback_lines, 10_000);
        assert_eq!(runtime.scroll_speed, 1.0);
    }

    #[test]
    fn native_powershell_prompt_round_trips_and_resets_to_the_managed_prompt() {
        let enabled = |text: &str| {
            RuntimeSettings::from_raw(&RawSettings::from_text(text)).powershell_native_prompt
        };
        assert!(!enabled("powershell_native_prompt=invalid"));
        let original = "powerline=0\n";
        let saved = crate::apply_updates(original, &[("powershell_native_prompt", "1".into())]);
        assert!(enabled(&saved));
        assert!(!enabled(&crate::apply_updates(
            &saved,
            &[("powershell_native_prompt", "0".into())]
        )));
        let reset = default_settings_text(&saved);
        assert!(!enabled(&reset));
    }

    #[test]
    fn static_tab_titles_round_trip_and_reset_without_erasing_other_settings() {
        for text in ["", "static_tab_titles=\n", "static_tab_titles=invalid\n"] {
            assert!(!RuntimeSettings::from_raw(&RawSettings::from_text(text)).static_tab_titles);
        }
        let original = "custom=keep\n";
        let enabled = crate::apply_updates(original, &[("static_tab_titles", "1".into())]);
        assert!(RuntimeSettings::from_raw(&RawSettings::from_text(&enabled)).static_tab_titles);
        let disabled = crate::apply_updates(&enabled, &[("static_tab_titles", "0".into())]);
        assert!(!RuntimeSettings::from_raw(&RawSettings::from_text(&disabled)).static_tab_titles);
        let restored = default_settings_text(&enabled);
        assert_eq!(restored, original);
        assert!(!RuntimeSettings::from_raw(&RawSettings::from_text(&restored)).static_tab_titles);
    }

    #[test]
    fn reset_restores_split_dimming_and_removes_mouse_override() {
        let restored =
            default_settings_text("focus_follows_mouse=1\ndim_inactive_panes=0\ncustom=keep\n");
        assert_eq!(restored, "custom=keep\n");
        let settings = RuntimeSettings::from_raw(&RawSettings::from_text(&restored));
        assert_eq!(settings.focus_follows_mouse, None);
        assert!(settings.dim_inactive_panes);
    }

    #[test]
    fn resetting_preferences_reenables_ai_toasts_without_erasing_other_data() {
        let original = "ai_toasts=0\ncustom_data=keep\n";
        assert!(!RuntimeSettings::from_raw(&RawSettings::from_text(original)).ai_toasts);
        let restored = default_settings_text(original);
        assert_eq!(restored, "custom_data=keep\n");
        assert!(RuntimeSettings::from_raw(&RawSettings::from_text(&restored)).ai_toasts);
    }

    #[test]
    fn resetting_preferences_reenables_ctrl_wheel_font_zoom_without_erasing_other_data() {
        let original = "ctrl_wheel_font_zoom=0\ncustom_data=keep\n";
        assert!(!RuntimeSettings::from_raw(&RawSettings::from_text(original)).ctrl_wheel_font_zoom);
        let restored = default_settings_text(original);
        assert_eq!(restored, "custom_data=keep\n");
        assert!(RuntimeSettings::from_raw(&RawSettings::from_text(&restored)).ctrl_wheel_font_zoom);
    }

    #[test]
    fn resetting_preferences_restores_the_default_notification_duration() {
        let original = "notification_duration=persistent\ncustom_data=keep\n";
        let restored = default_settings_text(original);
        let runtime = RuntimeSettings::from_raw(&RawSettings::from_text(&restored));
        assert_eq!(runtime.notification_duration, crate::NotificationDuration::Default);
        assert!(restored.contains("custom_data=keep"));
        assert!(!restored.contains("notification_duration="));
    }

    #[test]
    fn resetting_preferences_disables_cursor_motion_and_preserves_unrelated_data() {
        let restored = default_settings_text("cursor_motion=smooth\ncustom_data=keep\n");
        let runtime = crate::RuntimeSettings::from_raw(&crate::RawSettings::from_text(&restored));
        assert_eq!(runtime.cursor_motion, crate::CursorMotion::Off);
        assert!(!restored.contains("cursor_motion="));
        assert!(restored.contains("custom_data=keep"));
    }

    #[test]
    fn automatic_command_views_preserve_existing_settings_and_restore_the_default() {
        use crate::{RawSettings, RuntimeSettings, apply_updates};

        let existing = "automatic_command_views=invalid\ncustom=keep\n";
        assert!(
            RuntimeSettings::from_raw(&RawSettings::from_text(existing)).automatic_command_views
        );
        let saved = apply_updates(existing, &[("automatic_command_views", "0".into())]);
        assert!(
            !RuntimeSettings::from_raw(&RawSettings::from_text(&saved)).automatic_command_views
        );
        let restored = default_settings_text(&saved);
        assert!(
            RuntimeSettings::from_raw(&RawSettings::from_text(&restored)).automatic_command_views
        );
        assert!(!restored.contains("automatic_command_views="));
        assert!(restored.contains("custom=keep"));
    }

    #[test]
    fn reset_enables_ligatures_even_after_following_a_theme() {
        for value in ["off", "theme"] {
            let restored = default_settings_text(&format!("ligatures={value}\ncustom=keep\n"));
            assert_eq!(restored, "custom=keep\n");
            let runtime = RuntimeSettings::from_raw(&RawSettings::from_text(&restored));
            assert_eq!(runtime.ligatures, crate::Ligatures::On);
            assert!(runtime.ligatures.enabled(Some(false)));
        }
    }

    #[test]
    fn reset_restores_inline_completion_and_preserves_unrelated_data() {
        for mode in crate::CompletionStyleName::VALUES {
            let restored =
                default_settings_text(&format!("completion_style={mode}\ncustom=keep\n"));
            assert_eq!(restored, "custom=keep\n");
            let runtime = RuntimeSettings::from_raw(&RawSettings::from_text(&restored));
            assert_eq!(runtime.completion_style, crate::CompletionStyleName::Inline);
        }
    }

    #[test]
    fn reset_restores_inherited_tab_material_and_keeps_unknown_keys() {
        let restored = default_settings_text(
            "tab_bar_opacity=0.6\n TAB_BAR_BLUR = acrylic\nfuture_setting=keep\n",
        );
        assert_eq!(restored, "future_setting=keep\n");
        let runtime = RuntimeSettings::from_raw(&RawSettings::from_text(&restored));
        assert_eq!(runtime.tab_bar_material, crate::TabBarMaterial::default());
    }

    #[test]
    fn settings_surface_opacity_is_opt_in_and_round_trips_before_reset() {
        use crate::{RawSettings, RuntimeSettings, apply_updates};

        for value in ["", "invalid", "0", "false", "off", "no"] {
            let text = format!("opacity=0.3\nsettings_follow_opacity={value}\n");
            assert!(
                !RuntimeSettings::from_raw(&RawSettings::from_text(&text)).settings_follow_opacity
            );
        }
        assert!(!RuntimeSettings::from_raw(&RawSettings::default()).settings_follow_opacity);
        for value in ["1", "true", "on", "yes"] {
            let saved = apply_updates(
                "opacity=0.3\ncustom=keep\n",
                &[("settings_follow_opacity", value.into())],
            );
            let settings = RuntimeSettings::from_raw(&RawSettings::from_text(&saved));
            assert!(settings.settings_follow_opacity);
            assert_eq!(settings.opacity, 0.3);
            let disabled = apply_updates(&saved, &[("settings_follow_opacity", "0".into())]);
            assert!(
                !RuntimeSettings::from_raw(&RawSettings::from_text(&disabled))
                    .settings_follow_opacity
            );
            let reset = default_settings_text(&saved);
            assert_eq!(reset, "custom=keep\n");
            assert!(
                !RuntimeSettings::from_raw(&RawSettings::from_text(&reset)).settings_follow_opacity
            );
        }
    }

    #[test]
    fn reset_removes_all_overrides_and_keeps_user_data() {
        let text = "# preferences\r\n THEME = Nord\r\ncopy_on_select=1\nkeybind=ctrl+x:Copy\nFONT_SIZE=30\nexecutor=custom\nblur=acrylic\nopacity=0.65\nbackground=#101216\ntheme_foreground=#d6dae6\ncustom_theme=my-night\nssh_hosts=saved-host\nai_provider=custom\nfuture_setting=keep\n";
        let result = default_settings_text(text);
        assert_eq!(
            result,
            "# preferences\r\nssh_hosts=saved-host\nai_provider=custom\nfuture_setting=keep\n"
        );
        let runtime = RuntimeSettings::from_raw(&RawSettings::from_text(&result));
        let defaults = RuntimeSettings::from_raw(&RawSettings::default());
        assert_eq!(runtime.theme, defaults.theme);
        assert_eq!(runtime.copy_on_select, defaults.copy_on_select);
        assert_eq!(runtime.blur, crate::BlurModeName::None);
        assert_eq!(runtime.opacity, 1.0);
        assert!(runtime.font_size_px.is_none());
        assert!(runtime.shell.is_none());
        assert!(crate::keybind_pairs_from_text(&result).is_empty());
    }

    #[test]
    fn reset_restores_environment_refresh_without_changing_private_settings() {
        let restored = default_settings_text("refresh_environment=0\nprivate_key=keep\n");
        assert_eq!(restored, "private_key=keep\n");
        assert!(RuntimeSettings::from_raw(&RawSettings::from_text(&restored)).refresh_environment);
    }

    #[test]
    fn command_history_persistence_defaults_on_round_trips_and_resets() {
        let persist = |text: &str| {
            RuntimeSettings::from_raw(&RawSettings::from_text(text)).command_history_persist
        };
        for text in ["", "command_history_persist=\n", "command_history_persist=invalid\n"] {
            assert!(persist(text));
        }
        let original = "theme=Nord\ncommand_history_persist=1\nprivate_key=keep\n";
        let disabled = crate::apply_updates(original, &[("command_history_persist", "0".into())]);
        assert!(!persist(&disabled));
        let enabled = crate::apply_updates(&disabled, &[("command_history_persist", "1".into())]);
        assert_eq!(enabled, original);
        let restored = default_settings_text(&disabled);
        assert_eq!(restored, "private_key=keep\n");
        assert!(persist(&restored));
    }

    #[test]
    fn duplicate_keys_and_legacy_aliases_cannot_override_the_reset() {
        let text = "theme=Nord\nTHEME=Paper\nshell=pwsh\nexecutor=cmd\nkeybind=ctrl+a:Copy\nkeybind=ctrl+b:Paste\n";
        assert_eq!(default_settings_text(text), "");
    }

    #[test]
    fn reset_removes_theme_overrides_but_keeps_unknown_theme_data() {
        let text =
            "theme_foreground=#d6dae6\ncustom_theme=my-night\ncustom_theme_file=theme.json\n";
        assert_eq!(default_settings_text(text), "custom_theme_file=theme.json\n");
    }

    #[test]
    fn reset_covers_every_runtime_settings_key() {
        let source = include_str!("lib.rs");
        let reader = source.split("pub fn from_raw(raw: &RawSettings) -> Self").nth(1).unwrap();
        let reader: String = reader
            .split("/// 解析")
            .next()
            .unwrap()
            .chars()
            .filter(|character| !character.is_whitespace())
            .collect();
        for accessor in ["raw.value(\"", "raw.f32(\"", "raw.bool_on(\""] {
            for expression in reader.split(accessor).skip(1) {
                let key = expression.split('"').next().unwrap();
                assert!(RESET_KEYS.contains(&key), "missing reset key: {key}");
            }
        }
    }

    #[test]
    fn reset_disables_predictions_without_erasing_provider_or_cli_data() {
        let text = "prompt_suggestions_enabled=1\nprompt_suggestions_provider_id=one\nprompt_suggestions_model=sol\nprovider_metadata=keep\ncli_model=keep\n";
        let saved = default_settings_text(text);
        assert_eq!(saved, "provider_metadata=keep\ncli_model=keep\n");
        assert_eq!(
            crate::RuntimeSettings::from_raw(&crate::RawSettings::from_text(&saved))
                .prompt_suggestions,
            crate::PromptSuggestions::default()
        );
    }

    #[test]
    fn reset_removes_video_kind_and_path_but_keeps_unknown_keys() {
        let reset = default_settings_text(
            "background_media_kind=video\nbackground_image=clip.mp4\nfuture_key=keep\n",
        );
        assert_eq!(reset, "future_key=keep\n");
        let settings = crate::RuntimeSettings::from_raw(&crate::RawSettings::from_text(&reset));
        assert_eq!(settings.background_media_kind, crate::BackgroundMediaKind::Image);
        assert!(settings.background_image.is_none());
    }

    #[test]
    fn reset_revokes_effects_and_removes_the_source_without_removing_user_files() {
        let text = "background_effect_grain=true\nbackground_effect_neon_vortex=true\nbackground_effect_aurora_ribbons=true\nbackground_effect_liquid_silk=true\nbackground_wgsl_enabled=true\nbackground_wgsl_path=custom.wgsl\nshader_notes=keep\n";
        let restored = default_settings_text(text);
        assert_eq!(restored, "shader_notes=keep\n");
        let settings = RuntimeSettings::from_raw(&RawSettings::from_text(&restored));
        assert_eq!(settings.background_effects, crate::BackgroundEffects::default());
        for key in crate::BackgroundEffects::KEYS {
            assert!(RESET_KEYS.contains(key));
        }
    }

    #[test]
    fn reset_clears_every_terminal_effect_source_slot() {
        let mut text = String::from(
            "terminal_effect_enabled=true\nterminal_effect_animation=always\ncustom=keep\n",
        );
        for key in crate::TerminalEffects::PATH_KEYS {
            assert!(RESET_KEYS.contains(&key));
            text.push_str(&format!("{key}=effect.wgsl\n"));
        }
        let restored = default_settings_text(&text);
        assert_eq!(restored, "custom=keep\n");
        assert_eq!(
            crate::TerminalEffects::from_raw(&RawSettings::from_text(&restored)),
            crate::TerminalEffects::default(),
        );
    }

    #[test]
    fn reset_backs_up_the_original_without_touching_adjacent_files() {
        let directory = std::env::temp_dir().join(format!(
            "nebula-reset-test-{}-{}",
            std::process::id(),
            RESET_SEQUENCE.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir_all(&directory).unwrap();
        let path = directory.join("nebula_settings.txt");
        let hosts = directory.join("ssh_hosts.json");
        fs::write(&path, "theme=Nord\nssh_hosts=keep\n").unwrap();
        fs::write(&hosts, "user data").unwrap();
        let backup = restore_defaults_at(&path).unwrap().unwrap();
        assert_eq!(fs::read_to_string(&backup).unwrap(), "theme=Nord\nssh_hosts=keep\n");
        assert_eq!(fs::read_to_string(&path).unwrap(), "ssh_hosts=keep\n");
        assert_eq!(fs::read_to_string(&hosts).unwrap(), "user data");
        let next_backup = restore_defaults_at(&path).unwrap().unwrap();
        assert_ne!(backup, next_backup);
        assert_eq!(fs::read_to_string(&backup).unwrap(), "theme=Nord\nssh_hosts=keep\n");
        fs::remove_dir_all(directory).unwrap();
    }

    #[test]
    fn invalid_settings_file_is_not_overwritten() {
        let directory = std::env::temp_dir().join(format!(
            "nebula-reset-invalid-{}-{}",
            std::process::id(),
            RESET_SEQUENCE.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir_all(&directory).unwrap();
        let path = directory.join("nebula_settings.txt");
        fs::write(&path, [0xff, 0xfe, 0x80]).unwrap();
        assert!(restore_defaults_at(&path).is_err());
        assert_eq!(fs::read(&path).unwrap(), [0xff, 0xfe, 0x80]);
        fs::remove_dir_all(directory).unwrap();
    }
}
