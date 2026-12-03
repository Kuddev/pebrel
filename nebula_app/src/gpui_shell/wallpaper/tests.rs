use super::*;
use gpui::{AppContext as _, TestAppContext};

#[gpui::test]
fn background_refresh_keeps_root_transparent_without_native_wallpaper(cx: &mut TestAppContext) {
    struct Content;
    impl gpui::Render for Content {
        fn render(&mut self, _: &mut Window, _: &mut gpui::Context<Self>) -> impl IntoElement {
            div().size_full()
        }
    }

    cx.update(|cx| {
        gpui_component::init(cx);
        cx.set_text_rendering_mode(gpui::TextRenderingMode::Grayscale);
    });
    let (root, window) = cx.add_window_view(|window, cx| {
        let content = cx.new(|_| Content);
        gpui_component::Root::new(content, window, cx).bg(gpui::transparent_black())
    });
    for opacity in [1.0, 0.8, 0.6, 0.4, 0.0, 1.0] {
        window.update(|_, cx| {
            test_install_visual_effects(cx, opacity, BlurModeName::None);
            assert!(!native_underlay_active(cx));
            refresh_surface_opacity(cx);
        });
        window.run_until_parked();
        root.update(window, |root, _| {
            assert_eq!(
                gpui::Styled::style(root).background,
                Some(gpui::Fill::from(gpui::transparent_black())),
                "refresh must not restore the extra background at {opacity}"
            );
        });
    }
}

#[gpui::test]
fn subpixel_requires_opaque_content_and_rechecks_live_opacity(cx: &mut TestAppContext) {
    if !crate::platform::window_material::supports_opaque_subpixel_surface() {
        return;
    }
    cx.update(|cx| {
        gpui_component::init(cx);
        test_install_visual_effects(cx, 1.0, BlurModeName::Aero);
        cx.set_text_rendering_mode(gpui::TextRenderingMode::Subpixel);
        assert!(opaque_text_surface(cx));
        set_opacity_live(0.99, cx);
        assert!(!opaque_text_surface(cx));
        set_opacity_live(1.0, cx);
        assert!(opaque_text_surface(cx));
        cx.global_mut::<VisualEffects>().tab_bar_material.opacity = Some(0.8);
        assert!(!opaque_text_surface(cx));
        cx.global_mut::<VisualEffects>().tab_bar_material.opacity = None;
        cx.set_text_rendering_mode(gpui::TextRenderingMode::Grayscale);
        assert!(!opaque_text_surface(cx));
    });
}

#[test]
fn letterbox_edges_stay_square_and_native_alignment_inherits_card_corners() {
    let card = Bounds::new(point(px(0.0), px(0.0)), size(px(800.0), px(600.0)));
    let letterbox = Bounds::new(point(px(0.0), px(100.0)), size(px(800.0), px(400.0)));
    assert_eq!(image_corners(card, letterbox, px(12.0)), Corners::all(px(0.0)));
    assert_eq!(image_corners(card, card, px(12.0)), Corners::all(px(12.0)));
    let native = Bounds::new(card.origin, size(px(400.0), px(300.0)));
    let corners = image_corners(card, native, px(12.0));
    assert_eq!(corners.top_left, px(12.0));
    assert_eq!(corners.top_right, px(0.0));
    assert_eq!(corners.bottom_left, px(0.0));
    assert_eq!(corners.bottom_right, px(0.0));
}

#[test]
fn native_underlay_composites_exactly_like_a_wallpaper_painted_above_the_surface() {
    for surface in [0.0, 0.3, 0.62, 0.78, 1.0] {
        for wallpaper in [0.0, 0.2, 0.38, 0.75, 1.0] {
            let (alpha, layer) = underlay_composition(surface, wallpaper);
            // Weights of video, surface color and whatever lies behind the window.
            let above =
                [wallpaper, surface * (1.0 - wallpaper), (1.0 - surface) * (1.0 - wallpaper)];
            let below = [(1.0 - alpha) * layer, alpha, (1.0 - alpha) * (1.0 - layer)];
            for (expected, actual) in above.iter().zip(below) {
                assert!(
                    (expected - actual).abs() < 1e-6,
                    "surface {surface}, wallpaper {wallpaper}: {above:?} != {below:?}"
                );
            }
            assert!((0.0..=1.0).contains(&layer));
        }
    }
}

fn settings(path: Option<PathBuf>) -> nebula_settings::RuntimeSettings {
    let mut settings = nebula_settings::RuntimeSettings::load();
    settings.background_image = path.map(|path| path.to_string_lossy().into_owned());
    settings.background_image_opacity = 0.38;
    settings.background_image_fit = Some("fill".into());
    settings.background_image_alignment = Some("center".into());
    settings.background_image_cover_chrome = false;
    settings.background_effects = nebula_settings::BackgroundEffects::default();
    settings
}

fn fixture(path: &std::path::Path, color: [u8; 4]) {
    RgbaImage::from_pixel(64, 32, image::Rgba(color)).save(path).unwrap();
}

#[gpui::test]
fn light_workspace_uses_the_shared_backdrop_for_inherited_static_wallpaper(
    cx: &mut TestAppContext,
) {
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("wallpaper.png");
    fixture(&path, [10, 20, 30, 255]);
    let mut rt = settings(Some(path));
    rt.theme = nebula_settings::ThemeName::BreezeLight;
    rt.follow_system_theme = false;
    rt.background_media_kind = nebula_settings::BackgroundMediaKind::Image;
    rt.background_image_cover_chrome = true;
    rt.tab_bar_material = Default::default();
    cx.update(|cx| {
        gpui_component::init(cx);
        cx.set_global(crate::gpui_shell::config::Settings::load_with_runtime(rt.theme, rt.clone()));
        update_wallpaper(&rt, 1.0, BlurModeName::None, cx);
        assert!(!unified_workspace_backdrop(cx));
    });
    cx.run_until_parked();
    cx.update(|cx| {
        assert!(crate::gpui_shell::theme::resolved_skin(cx).is_light);
        assert!(unified_workspace_backdrop(cx));
        assert_eq!(window_opacity(cx), 1.0);
        assert_eq!(chrome_surface_opacity(cx), 0.0);
        assert_eq!(card_surface_opacity(cx), 0.0);
        assert_eq!(tab_bar_surface_opacity(cx), 0.0);

        rt.tab_bar_material.opacity = Some(0.65);
        update_wallpaper(&rt, 1.0, BlurModeName::None, cx);
        assert!(!unified_workspace_backdrop(cx));
        assert_eq!(tab_bar_surface_opacity(cx), 0.65);
    });
    cx.run_until_parked();
}

#[gpui::test]
fn loading_yields_and_layout_opacity_refreshes_reuse_the_same_image(cx: &mut TestAppContext) {
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("wallpaper.png");
    fixture(&path, [10, 20, 30, 255]);
    let mut rt = settings(Some(path));
    rt.background_image_cover_chrome = true;
    cx.update(|cx| {
        update_wallpaper(&rt, 1.0, BlurModeName::None, cx);
        let effects = cx.global::<VisualEffects>();
        assert!(effects.loading);
        assert!(effects.wallpaper.as_ref().unwrap().images.is_none());
        assert!(!settings_wallpaper_visible(cx));
        assert_eq!(chrome_surface_opacity(cx), 1.0);
    });
    cx.run_until_parked();
    let (sharp, blurred, mica) = cx.update(|cx| {
        assert!(!cx.global::<VisualEffects>().loading);
        assert_eq!(chrome_surface_opacity(cx), 0.0);
        assert!(settings_wallpaper_visible(cx));
        let wp = cx.global::<VisualEffects>().wallpaper.as_ref().unwrap();
        let images = wp.images.as_ref().unwrap();
        (images.sharp.clone(), images.blurred.clone(), images.mica.clone())
    });
    rt.background_image_opacity = 0.75;
    rt.background_image_fit = Some("contain".into());
    rt.background_image_cover_chrome = true;
    cx.update(|cx| update_wallpaper(&rt, 0.8, BlurModeName::None, cx));
    cx.run_until_parked();
    cx.update(|cx| {
        let effects = cx.global::<VisualEffects>();
        let wp = effects.wallpaper.as_ref().unwrap();
        assert!(Arc::ptr_eq(&sharp, &wp.images.as_ref().unwrap().sharp));
        assert!(Arc::ptr_eq(&blurred, &wp.images.as_ref().unwrap().blurred));
        assert!(Arc::ptr_eq(&mica, &wp.images.as_ref().unwrap().mica));
        assert_eq!(effects.layout.opacity, 0.75);
        assert_eq!(effects.layout.fit, BackgroundImageFit::Uniform);
        assert_eq!(chrome_surface_opacity(cx), 0.0);
        for width in 800..1000 {
            let bounds = Bounds::new(point(px(100.0), px(30.0)), size(px(width as f32), px(600.0)));
            let _ = image_bounds(wp, effects.layout, bounds, 1.5);
            assert!(Arc::ptr_eq(&sharp, &wp.images.as_ref().unwrap().sharp));
            assert!(Arc::ptr_eq(&blurred, &wp.images.as_ref().unwrap().blurred));
        }
        rt.background_image_opacity = 0.0;
        update_wallpaper(&rt, 0.8, BlurModeName::None, cx);
        assert!(!settings_wallpaper_visible(cx));
        assert_eq!(chrome_surface_opacity(cx), 0.0);
        set_opacity_live(0.4, cx);
        assert_eq!(chrome_surface_opacity(cx), 0.0);
        assert_eq!(window_opacity(cx), 0.4);
        rt.background_image_cover_chrome = false;
        rt.background_image_opacity = 0.75;
        update_wallpaper(&rt, 0.8, BlurModeName::None, cx);
        assert!(settings_wallpaper_visible(cx));
        assert_eq!(chrome_surface_opacity(cx), 0.8);
        update_wallpaper(&settings(None), 0.8, BlurModeName::None, cx);
        assert_eq!(chrome_surface_opacity(cx), 0.8);
        assert!(!settings_wallpaper_visible(cx));
    });
}

#[gpui::test]
fn latest_request_wins_and_clearing_during_decode_cannot_restore_an_image(cx: &mut TestAppContext) {
    let directory = tempfile::tempdir().unwrap();
    let first = directory.path().join("first.png");
    let last = directory.path().join("last.png");
    fixture(&first, [255, 0, 0, 255]);
    fixture(&last, [0, 0, 255, 255]);
    cx.update(|cx| {
        update_wallpaper(&settings(Some(first)), 1.0, BlurModeName::None, cx);
        update_wallpaper(&settings(Some(last.clone())), 1.0, BlurModeName::None, cx);
    });
    cx.run_until_parked();
    cx.update(|cx| {
        let wp = cx.global::<VisualEffects>().wallpaper.as_ref().unwrap();
        assert_eq!(wp.path, last);
        let images = wp.images.as_ref().unwrap();
        for image in [&images.sharp, &images.blurred] {
            assert_eq!(&image.as_bytes(0).unwrap()[..4], &[255, 0, 0, 255]);
        }
        update_wallpaper(
            &settings(Some(directory.path().join("missing.png"))),
            1.0,
            BlurModeName::None,
            cx,
        );
        update_wallpaper(&settings(None), 1.0, BlurModeName::None, cx);
    });
    cx.run_until_parked();
    cx.update(|cx| {
        assert!(cx.global::<VisualEffects>().wallpaper.is_none());
        assert!(!cx.global::<VisualEffects>().loading);
    });
}

#[test]
fn card_and_chrome_share_the_window_anchor_and_preserve_native_physical_size() {
    let wp = Wallpaper { path: PathBuf::new(), images: None, stamp: None, width: 800, height: 400 };
    let mut layout = WallpaperLayout {
        fit: BackgroundImageFit::UniformToFill,
        alignment: BackgroundImageAlignment::Center,
        cover_chrome: true,
        opacity: 0.38,
    };
    let anchor = Bounds::new(point(px(0.0), px(0.0)), size(px(600.0), px(600.0)));
    assert_eq!(
        image_bounds(&wp, layout, anchor, 1.0),
        Bounds::new(point(px(-300.0), px(0.0)), size(px(1200.0), px(600.0)))
    );
    layout.fit = BackgroundImageFit::Uniform;
    assert_eq!(
        image_bounds(&wp, layout, anchor, 1.0),
        Bounds::new(point(px(0.0), px(150.0)), size(px(600.0), px(300.0)))
    );
    layout.fit = BackgroundImageFit::None;
    assert_eq!(image_bounds(&wp, layout, anchor, 2.0).size, size(px(400.0), px(200.0)));
    layout.alignment = BackgroundImageAlignment::BottomRight;
    assert_eq!(image_bounds(&wp, layout, anchor, 2.0).origin, point(px(200.0), px(400.0)));
}
