//! Regression coverage for issue #1229: image theme opacity synchronization and
//! opaque restoration on background removal or switching back to built-in themes.
use super::super::appearance_picker::AppearanceSelection;
use super::*;
use crate::theme_library::package::{Author, CheckedPackage, export_package};

fn install_image_theme(dir: &std::path::Path, name: &str) -> ThemeDocument {
    let image = dir.join("wallpaper.png");
    image::RgbaImage::from_pixel(4, 4, image::Rgba([16, 48, 64, 255])).save(&image).unwrap();
    let mut definition = ThemeDefinition::from_builtin(ThemeName::Nord);
    definition.name = name.to_owned();
    definition.effects.opacity = Some(0.45);
    definition.effects.blur = Some(pebrel_settings::BlurModeName::Acrylic);
    definition.effects.background_image = Some(image.to_str().unwrap().to_owned());
    definition.effects.background_image_opacity = Some(1.0);
    definition.effects.background_image_fit = Some("uniform_to_fill".to_owned());
    definition.effects.background_image_alignment = Some("right".to_owned());
    definition.effects.background_image_cover_chrome = Some(true);
    let document = crate::theme_library::from_definition(&definition).unwrap();
    let archive = dir.join("image-theme.pebrel-theme.zip");
    let author = Author { name: "Fixture".into(), github: None };
    export_package(&document, author, "1.0.0".into(), "MIT".into(), &archive, None).unwrap();
    CheckedPackage::open(&archive).unwrap().install(&ThemeLibraryStore::default()).unwrap()
}

#[gpui::test]
fn issue_1229_image_theme_syncs_sliders_and_removing_image_restores_opaque(
    cx: &mut TestAppContext,
) {
    let _fixture_guard = lock_theme_studio();
    let _settings_guard = SettingsBytesGuard::capture();
    std::fs::create_dir_all(pebrel_settings::settings_dir()).unwrap();
    std::fs::write(pebrel_settings::settings_path(), TEST_SETTINGS).unwrap();
    let mut cleanup = CustomThemeCleanup::default();
    let dir = tempfile::tempdir().unwrap();
    let installed =
        install_image_theme(dir.path(), &format!("Image opacity {}", std::process::id()));
    cleanup.track(&installed);
    let id = installed.id().unwrap().to_owned();

    let (pane, mut window) = open_settings(cx);
    click("open-theme-picker", &mut window);
    pane.update(&mut window, |pane, cx| {
        let index = pane
            .appearance_picker
            .as_ref()
            .unwrap()
            .custom_themes
            .iter()
            .position(|doc| doc.id() == Some(id.as_str()))
            .expect("installed image theme in picker");
        pane.appearance_picker.as_mut().unwrap().draft = AppearanceSelection::Custom(index);
        cx.notify();
    });
    draw(&mut window);
    click("apply-appearance-picker", &mut window);

    // Slider thumbs and runtime must stay synchronized after applying an image theme.
    let (runtime_opacity, slider_opacity, wallpaper_slider) =
        pane.read_with(&window, |pane, cx| {
            (
                pane.runtime.opacity,
                pane.opacity_slider.read(cx).value().start(),
                pane.wallpaper_opacity_slider.read(cx).value().start(),
            )
        });
    assert!((runtime_opacity - 0.45).abs() < 1e-3);
    assert!((slider_opacity - 0.45).abs() < 1e-3);
    assert!((wallpaper_slider - 1.0).abs() < 1e-3);

    // Removing the bundled background image restores opaque window material so
    // the workspace does not turn translucent against the desktop.
    pane.update(&mut window, |pane, cx| {
        pane.active_section = 1;
        pane.appearance_section = Some(AppearanceSection::Background);
        cx.notify();
    });
    draw(&mut window);
    let reset = window.read(|cx| {
        format!(
            "setting-reset-{}",
            crate::gpui_shell::config::ui_language(cx).pick("背景图片", "Background image")
        )
    });
    let reset_bounds = window.update(|window, _| window.debug_bounds_for_selector(&reset)).unwrap();
    click_point(reset_bounds.center(), &mut window);

    let after = RuntimeSettings::load();
    assert_eq!(after.background_image, None);
    assert!((after.opacity - 1.0).abs() < 1e-3);
    assert!(!after.background_image_cover_chrome);
    assert_eq!(after.blur, pebrel_settings::BlurModeName::None);
    let synced_slider =
        pane.read_with(&window, |pane, cx| pane.opacity_slider.read(cx).value().start());
    assert!((synced_slider - 1.0).abs() < 1e-3);
}

#[gpui::test]
fn issue_1229_switching_from_image_theme_to_builtin_restores_opaque_surface(
    cx: &mut TestAppContext,
) {
    let _fixture_guard = lock_theme_studio();
    let _settings_guard = SettingsBytesGuard::capture();
    std::fs::create_dir_all(pebrel_settings::settings_dir()).unwrap();
    std::fs::write(pebrel_settings::settings_path(), TEST_SETTINGS).unwrap();
    let mut cleanup = CustomThemeCleanup::default();
    let dir = tempfile::tempdir().unwrap();
    let installed = install_image_theme(dir.path(), &format!("Switch back {}", std::process::id()));
    cleanup.track(&installed);
    let id = installed.id().unwrap().to_owned();

    let (pane, mut window) = open_settings(cx);
    click("open-theme-picker", &mut window);
    pane.update(&mut window, |pane, cx| {
        let index = pane
            .appearance_picker
            .as_ref()
            .unwrap()
            .custom_themes
            .iter()
            .position(|doc| doc.id() == Some(id.as_str()))
            .expect("installed image theme in picker");
        pane.appearance_picker.as_mut().unwrap().draft = AppearanceSelection::Custom(index);
        cx.notify();
    });
    draw(&mut window);
    click("apply-appearance-picker", &mut window);
    assert!((RuntimeSettings::load().opacity - 0.45).abs() < 1e-3);

    // Switch back to a built-in theme: bundled image, opacity, and blur clear.
    click("open-theme-picker", &mut window);
    pane.update(&mut window, |pane, cx| {
        pane.appearance_picker.as_mut().unwrap().draft =
            AppearanceSelection::Theme(ThemeName::Paper);
        cx.notify();
    });
    draw(&mut window);
    click("apply-appearance-picker", &mut window);

    let after = RuntimeSettings::load();
    assert_eq!(after.custom_theme, None);
    assert_eq!(after.theme, ThemeName::Paper);
    assert_eq!(after.background_image, None);
    assert!((after.opacity - 1.0).abs() < 1e-3);
    assert_eq!(after.blur, pebrel_settings::BlurModeName::None);
    let synced_slider =
        pane.read_with(&window, |pane, cx| pane.opacity_slider.read(cx).value().start());
    assert!((synced_slider - 1.0).abs() < 1e-3);
}

#[gpui::test]
fn issue_1229_switching_from_image_theme_to_another_custom_theme_clears_old_effects(
    cx: &mut TestAppContext,
) {
    let _fixture_guard = lock_theme_studio();
    let _settings_guard = SettingsBytesGuard::capture();
    std::fs::create_dir_all(pebrel_settings::settings_dir()).unwrap();
    std::fs::write(pebrel_settings::settings_path(), TEST_SETTINGS).unwrap();
    let mut cleanup = CustomThemeCleanup::default();
    let dir = tempfile::tempdir().unwrap();
    let image_theme =
        install_image_theme(dir.path(), &format!("Image source {}", std::process::id()));
    cleanup.track(&image_theme);
    let image_id = image_theme.id().unwrap().to_owned();

    let mut plain_def = ThemeDefinition::from_builtin(ThemeName::Paper);
    plain_def.name = format!("Plain target {}", std::process::id());
    let plain_doc = crate::theme_library::from_definition(&plain_def).unwrap();
    let plain_stored =
        ThemeLibraryStore::default().import(&plain_doc, Some(&plain_def.name)).unwrap();
    cleanup.track(&plain_stored);
    let plain_id = plain_stored.id().unwrap().to_owned();

    let (pane, mut window) = open_settings(cx);
    // Switching between built-in themes when fit/alignment are unset must keep
    // normalized defaults (uniform_to_fill / center), not index 0 (fill / top_left).
    window.update(|win, cx| {
        pane.update(cx, |pane, cx| {
            pane.sync_appearance_controls(win, cx);
        });
    });
    draw(&mut window);
    let selected_value = |pane: &SettingsPane, cx: &App, key: &str| {
        pane.selects.iter().find(|(k, _, _)| *k == key).and_then(|(_, select, values)| {
            select.read(cx).selected_index(cx).and_then(|idx| values.get(idx.row).copied())
        })
    };
    let (default_fit, default_align) = pane.read_with(&window, |pane, cx| {
        (
            selected_value(pane, cx, "background_image_fit"),
            selected_value(pane, cx, "background_image_alignment"),
        )
    });
    assert_eq!(default_fit, Some("uniform_to_fill"));
    assert_eq!(default_align, Some("center"));

    click("open-theme-picker", &mut window);
    pane.update(&mut window, |pane, cx| {
        let index = pane
            .appearance_picker
            .as_ref()
            .unwrap()
            .custom_themes
            .iter()
            .position(|doc| doc.id() == Some(image_id.as_str()))
            .expect("image theme in picker");
        pane.appearance_picker.as_mut().unwrap().draft = AppearanceSelection::Custom(index);
        cx.notify();
    });
    draw(&mut window);
    click("apply-appearance-picker", &mut window);
    assert!((RuntimeSettings::load().opacity - 0.45).abs() < 1e-3);

    click("open-theme-picker", &mut window);
    pane.update(&mut window, |pane, cx| {
        let index = pane
            .appearance_picker
            .as_ref()
            .unwrap()
            .custom_themes
            .iter()
            .position(|doc| doc.id() == Some(plain_id.as_str()))
            .expect("plain custom theme in picker");
        pane.appearance_picker.as_mut().unwrap().draft = AppearanceSelection::Custom(index);
        cx.notify();
    });
    draw(&mut window);
    click("apply-appearance-picker", &mut window);

    let after = RuntimeSettings::load();
    assert_eq!(after.custom_theme.as_deref(), Some(plain_id.as_str()));
    assert_eq!(after.background_image, None);
    assert!((after.opacity - 1.0).abs() < 1e-3);
    assert!(!after.background_image_cover_chrome);
    assert_eq!(after.blur, pebrel_settings::BlurModeName::None);
}
