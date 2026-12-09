use std::path::Path;
use std::sync::Arc;

use crate::font_install::SystemFontFamily;

pub const SYSTEM_MONO_FONT_FAMILY: &str = if cfg!(windows) {
    "Consolas"
} else if cfg!(target_os = "macos") {
    "Menlo"
} else {
    "monospace"
};

/// Windows 1809 misreads the original MVAR table as an extra ascent-sized line gap.
/// The compatibility face keeps Geist's variable outlines and advances unchanged.
pub(crate) const UI_FONT_BYTES: &[u8] = if cfg!(windows) {
    include_bytes!("../../../assets/fonts/GeistVF-Windows.ttf")
} else {
    include_bytes!("../../../assets/fonts/GeistVF.ttf")
};

pub fn system_families(text: Arc<gpui::TextSystem>) -> Vec<SystemFontFamily> {
    #[cfg(windows)]
    {
        let _ = text;
        crate::font_install::enumerate_system_font_families()
    }
    #[cfg(not(windows))]
    {
        text.all_font_names()
            .into_iter()
            .filter(|name| !name.starts_with('.'))
            .map(|name| {
                let font = text.resolve_font(&gpui::font(name.clone()));
                let widths: Option<Vec<f32>> = (' '..='~')
                    .map(|character| {
                        text.advance(font, gpui::px(16.0), character)
                            .ok()
                            .map(|size| f32::from(size.width))
                    })
                    .collect();
                let monospaced = widths.is_some_and(|widths| {
                    widths[0] > 0.0 && widths.iter().all(|width| (width - widths[0]).abs() < 0.01)
                });
                SystemFontFamily { name, monospaced }
            })
            .collect()
    }
}

pub fn file_families(path: &Path) -> Result<Vec<String>, String> {
    #[cfg(windows)]
    {
        crate::font_install::probe_font_file_families(path)
    }
    #[cfg(not(windows))]
    {
        let bytes = std::fs::read(path).map_err(|error| error.to_string())?;
        let count = ttf_parser::fonts_in_collection(&bytes).unwrap_or(1);
        let mut families = Vec::new();
        for index in 0..count {
            let face = ttf_parser::Face::parse(&bytes, index).map_err(|error| error.to_string())?;
            for name in face.names() {
                if matches!(
                    name.name_id,
                    ttf_parser::name_id::FAMILY | ttf_parser::name_id::TYPOGRAPHIC_FAMILY
                ) {
                    if let Some(name) = name.to_string() {
                        families.push(name);
                    }
                }
            }
        }
        families.sort();
        families.dedup();
        if families.is_empty() { Err("No font family names in file".into()) } else { Ok(families) }
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn bundled_font_can_be_identified_without_installing_it() {
        let directory = tempfile::tempdir().unwrap();
        let font = directory.path().join("bundled.ttf");
        std::fs::write(&font, crate::font_install::REQUIRED_FONT_BYTES).unwrap();
        let families = super::file_families(&font).unwrap();
        assert!(families.iter().any(|name| name == crate::font_install::REQUIRED_FONT_FAMILY));
    }

    #[cfg(windows)]
    #[test]
    fn windows_ui_font_keeps_line_metrics_across_sizes_and_weights() {
        use gpui::{FontRun, FontWeight, PlatformTextSystem as _, font, px};

        // Windows headless mode uses NoopTextSystem and never loads DirectWrite.
        let platform = gpui_platform::current_platform(false);
        let text = platform.text_system();
        text.add_fonts(vec![std::borrow::Cow::Borrowed(super::UI_FONT_BYTES)]).unwrap();
        for weight in [100., 200., 300., 400., 500., 600., 700., 800., 900.] {
            let mut font = font("Geist");
            font.weight = FontWeight(weight);
            let id = text.font_id(&font).unwrap();
            let metrics = text.font_metrics(id);
            assert_eq!(metrics.units_per_em, 1000);
            assert_eq!(metrics.ascent, 1005.0);
            assert_eq!(metrics.descent, -295.0);
            assert_eq!(metrics.line_gap, 0.0);
            for size in [10., 14., 24., 36.] {
                let label = "Pebrel Agents";
                let line =
                    text.layout_line(label, px(size), &[FontRun { len: label.len(), font_id: id }]);
                assert!(!line.runs.is_empty(), "DirectWrite must shape the label");
                assert!(
                    (f32::from(line.ascent) - 1.005 * size).abs() < 0.01,
                    "weight {weight}, size {size}: ascent {:?}",
                    line.ascent,
                );
                assert!(
                    (f32::from(line.descent) - 0.295 * size).abs() < 0.01,
                    "weight {weight}, size {size}: descent {:?}",
                    line.descent,
                );
            }
        }
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn macos_text_system_resolves_symbol_icons_from_the_bundled_face() {
        use gpui::PlatformTextSystem as _;

        let text_system = gpui_platform::current_platform(true).text_system();
        text_system
            .add_fonts(vec![std::borrow::Cow::Borrowed(crate::font_install::SYMBOL_FONT_BYTES)])
            .unwrap();
        let font_id = text_system
            .font_id(&gpui::font(crate::font_install::SYMBOL_FONT_FAMILY))
            .expect("macOS must load the bundled symbol family");
        for code in [0xf114, 0xf115, 0xeab6, 0xeab4, 0xea7b] {
            let ch = char::from_u32(code).unwrap();
            assert!(text_system.glyph_for_char(font_id, ch).is_some(), "missing U+{code:04X}");
        }
    }
}
