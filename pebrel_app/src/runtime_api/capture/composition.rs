use std::io;

use ab_glyph_rasterizer::{Point, Rasterizer, point};
use image::imageops::{self, FilterType};
use image::{Pixel, Rgba, RgbaImage};
use ttf_parser::{Face, OutlineBuilder};
use unicode_segmentation::UnicodeSegmentation;

const CAPTION_SIZE: u32 = 26;
const LINE_HEIGHT: u32 = 40;
const MAX_ROWS: usize = 12;

const FONT: &[u8] = include_bytes!("../../../../assets/fonts/GeistVF.ttf");
const LOGO: &[u8] = include_bytes!("../../../../extra/logo/nebula.png");

pub(super) fn compose(
    current: &RgbaImage,
    before: Option<&RgbaImage>,
    promo: bool,
    version: &str,
    highlight: Option<&str>,
) -> io::Result<RgbaImage> {
    let shots = || before.into_iter().chain([current]);
    if shots().any(|s| s.width() == 0 || s.height() == 0) || (promo && version.len() > 64) {
        return Err(io::Error::new(io::ErrorKind::InvalidInput, "invalid capture or version"));
    }
    let pair = before.is_some();
    let (columns, pad, header, minimum) = match (promo, pair) {
        (false, false) => (1, 0, 0, 1),
        (false, true) => (2, 24, 64, 160),
        (true, false) => (1, 56, 112, 512),
        (true, true) => (2, 56, 176, 256),
    };
    // Only the final slot width determines the text measure. Grow the band
    // before scaling the screenshots; never resample a previous resize.
    let caption = highlight
        .filter(|_| promo)
        .map(|text| {
            Face::parse(crate::font_install::REQUIRED_FONT_BYTES, 0)
                .map(|face| (face, text))
                .map_err(io::Error::other)
        })
        .transpose()?;
    let mut top = header + if caption.is_some() { 144 } else { 0 };
    let gutters = (columns + 1) * pad;
    let mut limits = ((4096 - gutters) / columns, 4096 - top - pad);
    let (width, height, cell, rows) = loop {
        let mut cell = (minimum, 1);
        for src in shots() {
            let (w, h) = fit(src, limits);
            cell = (cell.0.max(w), cell.1.max(h));
        }
        let (w, h) = (columns * cell.0 + gutters, top + cell.1 + pad);
        if w * h > 12_000_000 {
            limits = (limits.0 * 99 / 100, limits.1 * 99 / 100);
            continue;
        }
        let rows = if let Some((face, text)) = &caption {
            let rows = caption_rows(face, text, w - 2 * pad);
            let required = header + 144 + (rows.len() as u32).saturating_sub(3) * LINE_HEIGHT;
            if required > top {
                top = required;
                limits.1 = limits.1.min(4096 - top - pad);
                continue;
            }
            rows
        } else {
            Vec::new()
        };
        break (w, h, cell, rows);
    };
    if !pair && !promo {
        return Ok(scaled(current, cell));
    }

    let mut out = if promo {
        let mut bg = wallpaper(width, height);
        let logo = image::load_from_memory(LOGO).map_err(io::Error::other)?;
        let icon = logo.thumbnail(56, 56).into_rgba8();
        imageops::overlay(&mut bg, &icon, pad.into(), 28);
        label(&mut bg, &format!("Pebrel   {version}"), pad + 72, 32, 32)?;
        if let Some((face, _)) = caption {
            for (i, row) in rows.iter().enumerate() {
                draw_label(&mut bg, &face, row, pad, 101 + i as u32 * LINE_HEIGHT, CAPTION_SIZE)?;
            }
        }
        bg
    } else {
        RgbaImage::from_pixel(width, height, Rgba([19, 24, 36, 255]))
    };
    for (i, src) in shots().enumerate() {
        let left = pad + i as u32 * (cell.0 + pad);
        let (w, h) = fit(src, limits);
        let x = left + (cell.0 - w) / 2;
        let y = top + (cell.1 - h) / 2;
        if promo {
            shadow(&mut out, x, y, w, h);
        }
        if pair {
            let title = if i == 0 { "BEFORE" } else { "AFTER" };
            label(&mut out, title, left, top - 48, 24)?;
        }
        imageops::overlay(&mut out, &scaled(src, (w, h)), x.into(), y.into());
    }
    // Both layouts start with an opaque matte. Float source-over can round
    // alpha down to 254 around text, shadows and translucent window edges.
    // Only the uncomposed native capture above carries meaningful transparency.
    for pixel in out.pixels_mut() {
        pixel[3] = 255;
    }
    Ok(out)
}

fn fit(src: &RgbaImage, (w, h): (u32, u32)) -> (u32, u32) {
    let ratio = (w as f64 / src.width() as f64).min(h as f64 / src.height() as f64);
    let side = |n: u32| ((n as f64 * ratio.min(1.0)).round() as u32).max(1);
    (side(src.width()), side(src.height()))
}

fn scaled(src: &RgbaImage, (w, h): (u32, u32)) -> RgbaImage {
    imageops::resize(src, w, h, FilterType::CatmullRom)
}

fn wallpaper(width: u32, height: u32) -> RgbaImage {
    RgbaImage::from_fn(width, height, |x, y| {
        let u = x as f32 / width as f32;
        let v = y as f32 / height as f32;
        let glow = |a: f32, b: f32| 1.0 / (1.0 + 5.0 * ((u - a).powi(2) + (v - b).powi(2)));
        let violet = glow(0.12, 0.85);
        let teal = glow(0.96, 0.24);
        Rgba([
            (19.0 + 99.0 * violet) as u8,
            (24.0 + 86.0 * teal + 25.0 * violet) as u8,
            (51.0 + 138.0 * violet + 82.0 * teal) as u8,
            255,
        ])
    })
}

fn shadow(out: &mut RgbaImage, x: u32, y: u32, w: u32, h: u32) {
    // Offset by 12px; the 40px falloff stays inside the 56px promo gutter.
    for row in y - 28..y + h + 52 {
        let dy = row.abs_diff(row.clamp(y + 12, y + h + 12)) as f32;
        for col in x - 40..x + w + 40 {
            let dx = col.abs_diff(col.clamp(x, x + w)) as f32;
            let alpha = 145.0 * (-(dx * dx + dy * dy) / 460.0).exp();
            out.get_pixel_mut(col, row).blend(&Rgba([5, 7, 24, alpha as u8]));
        }
    }
}

struct Pen {
    mask: Rasterizer,
    scale: f32,
    origin: Point,
    start: Point,
    last: Point,
}

impl Pen {
    fn at(&self, x: f32, y: f32) -> Point {
        point(self.origin.x + x * self.scale, self.origin.y - y * self.scale)
    }
}

impl OutlineBuilder for Pen {
    fn move_to(&mut self, x: f32, y: f32) {
        self.start = self.at(x, y);
        self.last = self.start;
    }
    fn line_to(&mut self, x: f32, y: f32) {
        let end = self.at(x, y);
        self.mask.draw_line(self.last, end);
        self.last = end;
    }
    fn quad_to(&mut self, a: f32, b: f32, x: f32, y: f32) {
        let end = self.at(x, y);
        self.mask.draw_quad(self.last, self.at(a, b), end);
        self.last = end;
    }
    fn curve_to(&mut self, a: f32, b: f32, c: f32, d: f32, x: f32, y: f32) {
        let end = self.at(x, y);
        self.mask.draw_cubic(self.last, self.at(a, b), self.at(c, d), end);
        self.last = end;
    }
    fn close(&mut self) {
        self.mask.draw_line(self.last, self.start);
        self.last = self.start;
    }
}

fn caption_rows(face: &Face<'_>, text: &str, width: u32) -> Vec<String> {
    let scale = CAPTION_SIZE as f32 / face.units_per_em() as f32;
    wrap_caption(text, width.saturating_sub(4) as f32, |ch| {
        face.glyph_index(ch)
            .and_then(|id| face.glyph_hor_advance(id))
            .map_or(CAPTION_SIZE as f32, |a| a as f32 * scale)
            + 1.0
    })
}

/// Prefer spaces and CJK boundaries. Only split an overlong token when it
/// cannot fit even on an empty line. All offsets are grapheme boundaries.
fn wrap_caption(mut text: &str, width: f32, advance: impl Fn(char) -> f32) -> Vec<String> {
    let measure = |s: &str| s.chars().map(&advance).sum::<f32>();
    let mut rows = Vec::new();
    while !text.is_empty() {
        let mut used = 0.0;
        let mut end = 0;
        let mut preferred = 0;
        let mut previous = "";
        for (offset, cluster) in text.grapheme_indices(true) {
            let ascii_word = |s: &str| s.is_ascii() && !s.trim().is_empty();
            if offset > 0
                && !(ascii_word(previous) && ascii_word(cluster))
                && !"，。！？、：；）】》”’.,!?:;)]".contains(cluster)
                && !"（【《“‘([".contains(previous)
            {
                preferred = offset;
            }
            used += measure(cluster);
            if used > width {
                if preferred > 0 {
                    end = preferred;
                }
                break;
            }
            end = offset + cluster.len();
            previous = cluster;
        }
        if end == 0 {
            rows.push("…".to_owned());
            break;
        }
        let mut row = text[..end].trim_end().to_owned();
        text = text[end..].trim_start();
        if !text.is_empty() && rows.len() + 1 == MAX_ROWS {
            while measure(&row) + advance('…') > width {
                let Some((start, _)) = row.grapheme_indices(true).next_back() else { break };
                row.truncate(start);
            }
            row.push('…');
            rows.push(row);
            break;
        }
        rows.push(row);
    }
    rows
}

fn label(out: &mut RgbaImage, text: &str, x: u32, y: u32, size: u32) -> io::Result<()> {
    let face = Face::parse(FONT, 0).map_err(io::Error::other)?;
    draw_label(out, &face, text, x, y, size)
}

fn draw_label(
    out: &mut RgbaImage,
    face: &Face<'_>,
    text: &str,
    x: u32,
    y: u32,
    size: u32,
) -> io::Result<()> {
    let invalid = || io::Error::new(io::ErrorKind::InvalidData, "cannot render capture label");
    let width = out.width() - x;
    let mut pen = Pen {
        mask: Rasterizer::new(width as usize, (size * 3 / 2) as usize),
        scale: size as f32 / face.units_per_em() as f32,
        origin: point(1.0, size as f32),
        start: point(0.0, 0.0),
        last: point(0.0, 0.0),
    };
    for ch in text.chars() {
        let id = face.glyph_index(ch).ok_or_else(invalid)?;
        let advance = face.glyph_hor_advance(id).ok_or_else(invalid)? as f32 * pen.scale;
        if pen.origin.x + advance >= width as f32 {
            return Err(invalid());
        }
        if ch != ' ' {
            face.outline_glyph(id, &mut pen).ok_or_else(invalid)?;
        }
        pen.origin.x += advance + 1.0;
    }
    pen.mask.for_each_pixel_2d(|a, b, coverage| {
        let ink = Rgba([248, 250, 255, (255.0 * coverage) as u8]);
        out.get_pixel_mut(x + a, y + b).blend(&ink);
    });
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn captions_wrap_at_words_and_preserve_graphemes_and_closing_punctuation() {
        let wrap = |text| wrap_caption(text, 8.0, |_| 1.0);
        assert_eq!(wrap("one short word"), ["one", "short", "word"]);
        assert_eq!(wrap("支持 SSH 连接"), ["支持 SSH 连", "接"]);
        assert_eq!(wrap("一二三四五六七八。"), ["一二三四五六七", "八。"]);
        assert_eq!(wrap("1234567e\u{301}x"), ["1234567", "e\u{301}x"]);
        let long = wrap(&"X".repeat(500));
        assert_eq!(long.len(), MAX_ROWS);
        assert_eq!(long.last().unwrap(), "XXXXXXX…");
    }

    #[test]
    fn long_entries_expand_only_the_caption_band_and_keep_all_terminal_pixels() {
        let text = "Keep the full warning in the exported comparison. ".repeat(5);
        let face = Face::parse(crate::font_install::REQUIRED_FONT_BYTES, 0).unwrap();
        let old = RgbaImage::from_pixel(90, 65, Rgba([80, 2, 135, 255]));
        let current = RgbaImage::from_pixel(90, 65, Rgba([50, 3, 134, 255]));
        for before in [None, Some(&old)] {
            let card = compose(&current, before, true, "2.7.0", Some(&text)).unwrap();
            let rows = caption_rows(&face, &text, card.width() - 112);
            assert!(rows.len() > 3);
            assert_eq!(rows.join(" "), text.trim());
            let short_top = if before.is_some() { 320 } else { 256 };
            let y = short_top + (rows.len() as u32 - 3) * LINE_HEIGHT;
            assert_eq!(card.height(), y + current.height() + 56);
            let x = if before.is_some() { 112 + 256 + (256 - 90) / 2 } else { 56 + (512 - 90) / 2 };
            assert_eq!(imageops::crop_imm(&card, x, y, 90, 65).to_image(), current);
            if let Some(old) = before {
                assert_eq!(
                    imageops::crop_imm(&card, 56 + (256 - 90) / 2, y, 90, 65).to_image(),
                    *old
                );
            }
        }
    }

    #[test]
    fn comparison_preserves_both_native_rectangles_and_order() {
        let old = RgbaImage::from_pixel(8, 4, Rgba([255, 0, 0, 255]));
        let new = RgbaImage::from_pixel(3, 7, Rgba([0, 255, 0, 255]));
        let out = compose(&new, Some(&old), false, "", None).unwrap();
        assert_eq!(imageops::crop_imm(&out, 100, 65, 8, 4).to_image(), old);
        assert_eq!(imageops::crop_imm(&out, 286, 64, 3, 7).to_image(), new);
    }

    #[test]
    fn composed_mattes_are_opaque_but_raw_captures_keep_native_alpha() {
        let frame = RgbaImage::from_fn(256, 1, |x, _| Rgba([34, 56, 78, x as u8]));
        assert_eq!(compose(&frame, None, false, "", None).unwrap(), frame);
        for (old, promo) in [(None, true), (Some(&frame), false), (Some(&frame), true)] {
            let out = compose(&frame, old, promo, "2.7.0", Some("分屏 / Split")).unwrap();
            assert!(out.pixels().all(|pixel| pixel[3] == 255));
            assert!(out.pixels().any(|pixel| pixel.0 == [34, 56, 78, 255]));
        }
    }

    #[test]
    fn tiny_and_extreme_aspects_stay_visible() {
        let shot = RgbaImage::from_pixel(1, 1, Rgba([255, 0, 0, 255]));
        assert_eq!(compose(&shot, None, false, "", None).unwrap(), shot);
        let out = compose(&shot, Some(&shot), true, "2.7.0", Some("分屏 / Split")).unwrap();
        assert_eq!(out.pixels().filter(|p| **p == shot[(0, 0)]).count(), 2);
        assert!(compose(&shot, Some(&RgbaImage::new(0, 1)), true, "", None).is_err());
        let wide = RgbaImage::new(65536, 1);
        let tall = RgbaImage::new(1, 8192);
        let (w, h) = compose(&tall, Some(&wide), false, "", None).unwrap().dimensions();
        assert!(w <= 4096 && h <= 4096 && w * h <= 12_000_000);
    }
}
