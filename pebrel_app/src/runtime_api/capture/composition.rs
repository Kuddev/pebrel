use std::io;

use ab_glyph_rasterizer::{Point, Rasterizer, point};
use image::imageops::{self, FilterType};
use image::{Pixel, Rgba, RgbaImage};
use ttf_parser::{Face, OutlineBuilder};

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
    let (columns, pad, top, minimum) = match (promo, pair) {
        (false, false) => (1, 0, 0, 1),
        (false, true) => (2, 24, 64, 160),
        (true, false) => (1, 56, 112, 512),
        (true, true) => (2, 56, 176, 256),
    };
    // Allocate a separate band for the selected release entry, never cover the window.
    let top = top + if highlight.is_some() { 144 } else { 0 };
    // Shrink only the slot limits, never resample a previously scaled screenshot.
    let gutters = (columns + 1) * pad;
    let mut limits = ((4096 - gutters) / columns, 4096 - top - pad);
    let (width, height, cell) = loop {
        let mut cell = (minimum, 1);
        for src in shots() {
            let (w, h) = fit(src, limits);
            cell = (cell.0.max(w), cell.1.max(h));
        }
        let (w, h) = (columns * cell.0 + gutters, top + cell.1 + pad);
        if w * h <= 12_000_000 {
            break (w, h, cell);
        }
        limits = (limits.0 * 99 / 100, limits.1 * 99 / 100);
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
        if let Some(text) = highlight {
            caption(&mut bg, text, pad)?;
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

#[cfg(test)]
pub(super) fn check_caption(out: &mut RgbaImage, text: &str) -> io::Result<()> {
    caption(out, text, 56)
}

fn caption(out: &mut RgbaImage, text: &str, pad: u32) -> io::Result<()> {
    let face =
        Face::parse(crate::font_install::REQUIRED_FONT_BYTES, 0).map_err(io::Error::other)?;
    let width = (out.width() - pad * 2) as f32;
    let mut rows = Vec::new();
    let mut row = String::new();
    let mut used = 0.0;
    let advance = |ch| {
        face.glyph_index(ch)
            .and_then(|id| face.glyph_hor_advance(id))
            .map_or(26.0, |a| a as f32 * 26.0 / face.units_per_em() as f32)
            + 1.0
    };
    for ch in text.chars() {
        if used + advance(ch) > width - 4.0 {
            if rows.len() == 2 {
                while used + advance('…') > width - 4.0 {
                    let Some(last) = row.pop() else { break };
                    used -= advance(last);
                }
                row.push('…');
                break;
            }
            rows.push(std::mem::take(&mut row));
            used = 0.0;
        }
        row.push(ch);
        used += advance(ch);
    }
    rows.push(row);
    for (i, text) in rows.iter().enumerate() {
        draw_label(out, &face, text, pad, 101 + i as u32 * 40, 26)?;
    }
    Ok(())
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
    fn comparison_preserves_both_native_rectangles_and_order() {
        let old = RgbaImage::from_pixel(8, 4, Rgba([255, 0, 0, 255]));
        let new = RgbaImage::from_pixel(3, 7, Rgba([0, 255, 0, 255]));
        let out = compose(&new, Some(&old), false, "", None).unwrap();
        assert_eq!(imageops::crop_imm(&out, 100, 65, 8, 4).to_image(), old);
        assert_eq!(imageops::crop_imm(&out, 286, 64, 3, 7).to_image(), new);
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
