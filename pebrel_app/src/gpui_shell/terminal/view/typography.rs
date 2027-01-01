//! Terminal font construction and cell metrics.
//!
//! The terminal view and its element must use one device-pixel rounding rule.
//! Keeping shaping, width, height, and theme line-height policy here prevents
//! the startup grid from drifting away from the first prepainted frame.

use gpui::{
    App, Font, FontFeatures, FontStyle, FontWeight, Hsla, Pixels, SharedString, TextRun, Window,
    WindowTextSystem, px,
};
use pebrel_settings::CellWidthModeName;

use super::Settings;
use crate::font_install::{REQUIRED_FONT_FAMILY, gpui_font_with_fallbacks};

#[cfg(all(test, feature = "gpui-test-support"))]
mod native_tests;

fn regular_font(settings: Option<&Settings>) -> Font {
    match settings {
        Some(settings) => mono_font(
            &settings.font_family,
            FontWeight(settings.font_weight),
            FontStyle::Normal,
            settings.ligatures,
        ),
        None => mono_font(REQUIRED_FONT_FAMILY, FontWeight::NORMAL, FontStyle::Normal, true),
    }
}

/// New panes and settings reloads must select the same four faces.
pub(super) fn build_fonts(settings: Option<&Settings>) -> [Font; 4] {
    let [bold, italic, bold_italic] = match settings {
        Some(settings) => [
            settings.font_bold_family.as_str(),
            settings.font_italic_family.as_str(),
            settings.font_bold_italic_family.as_str(),
        ],
        None => [REQUIRED_FONT_FAMILY; 3],
    };

    let regular = regular_font(settings);
    let weight = regular.weight;
    let bold_weight = FontWeight(pebrel_settings::terminal_bold_weight(weight.0));
    let ligatures = settings.is_none_or(|settings| settings.ligatures);

    [
        regular,
        mono_font(bold, bold_weight, FontStyle::Normal, ligatures),
        mono_font(italic, weight, FontStyle::Italic, ligatures),
        mono_font(bold_italic, bold_weight, FontStyle::Italic, ligatures),
    ]
}

/// Set every ligature feature explicitly, including the off case: platform
/// defaults differ, and the Windows backend ignores an empty feature list.
pub(super) fn mono_font(
    family: &str,
    weight: FontWeight,
    style: FontStyle,
    ligatures: bool,
) -> Font {
    let enabled = u32::from(ligatures);
    Font {
        weight,
        style,
        features: FontFeatures(std::sync::Arc::new(vec![
            ("calt".to_owned(), enabled),
            ("liga".to_owned(), enabled),
            ("clig".to_owned(), enabled),
            ("kern".to_owned(), 0),
        ])),
        ..gpui_font_with_fallbacks(family)
    }
}

/// Apply the legacy device-pixel rounding contract to one shaped cell width.
pub(super) fn effective_cell_width(
    raw_width: f32,
    mode: CellWidthModeName,
    scale: f32,
    offset_x: f32,
) -> Pixels {
    let scale = scale.max(0.5);
    let device_width = raw_width * scale + offset_x;
    let device_width = match mode {
        CellWidthModeName::Compact => device_width.floor(),
        CellWidthModeName::Relaxed => device_width.round(),
    };
    px(device_width.max(1.0) / scale)
}

/// Keep the shaped font metrics unless a theme explicitly supplies a line
/// height. The offset is applied and floored in device pixels in both cases.
pub(super) fn effective_line_height(natural_height: f32, offset_y: f32, scale: f32) -> Pixels {
    let scale = scale.max(0.5);
    px(((natural_height * scale + offset_y).floor().max(1.0)) / scale)
}

pub(super) fn effective_line_height_with_theme(
    natural_height: f32,
    font_size: f32,
    line_height_multiplier: Option<f32>,
    offset_y: f32,
    scale: f32,
) -> Pixels {
    let target = line_height_multiplier
        .map(|multiplier| (font_size * multiplier).max(1.0))
        .unwrap_or(natural_height);
    effective_line_height(target, offset_y, scale)
}

pub(super) fn line_height_for_view(
    font_size: Pixels,
    line_height_multiplier: Option<f32>,
    natural_height: f32,
    offset_y: f32,
    scale: f32,
) -> Pixels {
    effective_line_height_with_theme(
        natural_height,
        font_size.as_f32(),
        line_height_multiplier,
        offset_y,
        scale,
    )
}

fn measure_cell_metrics(
    text_system: &WindowTextSystem,
    scale: f32,
    cx: &App,
    size: impl FnOnce(&Settings) -> f32,
) -> (Pixels, Pixels) {
    let settings = cx.try_global::<Settings>();
    let (font_size, mode, offset_x, offset_y, line_height_multiplier) = match settings {
        Some(settings) => (
            px(size(settings)),
            settings.cell_width_mode,
            settings.font_offset_x,
            settings.font_offset_y,
            settings.theme_line_height,
        ),
        None => (px(15.0), CellWidthModeName::Compact, 0.0, 0.0, None),
    };
    // Some faces change advance with weight. Measure the same face as prepaint.
    let font = regular_font(settings);
    let sample = text_system.shape_line(
        SharedString::new_static("M"),
        font_size,
        &[TextRun {
            len: 1,
            font,
            color: Hsla::default(),
            background_color: None,
            underline: None,
            strikethrough: None,
        }],
        None,
    );
    (
        effective_cell_width(sample.width.as_f32(), mode, scale, offset_x),
        effective_line_height_with_theme(
            sample.ascent.as_f32() + sample.descent.as_f32(),
            font_size.as_f32(),
            line_height_multiplier,
            offset_y,
            scale,
        ),
    )
}

pub(super) fn cell_metrics(window: &Window, cx: &App) -> (Pixels, Pixels) {
    measure_cell_metrics(window.text_system(), window.scale_factor(), cx, |s| s.font_size_px)
}

/// Startup sizing uses the configured base font, while a persisted terminal
/// zoom only affects the live grid after the window has been created.
pub(super) fn startup_cell_metrics(window: &Window, cx: &App) -> (Pixels, Pixels) {
    measure_cell_metrics(window.text_system(), window.scale_factor(), cx, |s| s.base_font_size_px)
}

/// The same font system and rounding rules can size a window before its HWND exists.
pub(super) fn startup_cell_metrics_at_scale(scale: f32, cx: &App) -> (Pixels, Pixels) {
    let text_system = WindowTextSystem::new(cx.text_system().clone());
    measure_cell_metrics(&text_system, scale, cx, |s| s.base_font_size_px)
}
