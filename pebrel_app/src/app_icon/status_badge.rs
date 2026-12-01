//! Shared tray attention pixels; coordinates use the icon's physical raster.

/// Draw a small orange notification dot in the upper-right quarter.
/// The diameter is one quarter of the icon, keeping the app mark recognizable.
pub(crate) fn draw_attention_dot(rgba: &mut [u8], size: u32) {
    let Some(length) = (size as usize).checked_mul(size as usize).and_then(|n| n.checked_mul(4))
    else {
        return;
    };
    if size == 0 || rgba.len() != length {
        return;
    }
    let radius = size as f32 / 8.0;
    let center_x = size as f32 - radius - 0.5;
    let center_y = radius - 0.5;
    for y in 0..size {
        for x in 0..size {
            let dx = x as f32 - center_x;
            let dy = y as f32 - center_y;
            let coverage = (radius + 0.5 - (dx * dx + dy * dy).sqrt()).clamp(0.0, 1.0);
            if coverage == 0.0 {
                continue;
            }
            let offset = ((y * size + x) * 4) as usize;
            let pixel = &mut rgba[offset..offset + 4];
            let background = pixel[3] as f32 / 255.0 * (1.0 - coverage);
            let alpha = coverage + background;
            for (channel, foreground) in [255.0, 140.0, 0.0].into_iter().enumerate() {
                pixel[channel] = ((foreground * coverage + pixel[channel] as f32 * background)
                    / alpha)
                    .round() as u8;
            }
            pixel[3] = (alpha * 255.0).round() as u8;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn attention_is_a_small_top_right_dot_at_each_tray_scale() {
        for size in [16, 20, 24, 28, 32, 40, 48, 64] {
            let mut pixels = vec![0; (size * size * 4) as usize];
            draw_attention_dot(&mut pixels, size);
            let marked: Vec<_> =
                pixels.chunks_exact(4).enumerate().filter(|(_, p)| p[3] != 0).collect();
            assert!(!marked.is_empty());
            assert!(marked.len() * 10 < (size * size) as usize);
            for (index, pixel) in marked {
                let (x, y) = (index as u32 % size, index as u32 / size);
                assert!(x >= size * 2 / 3 && y < size / 3, "size={size} pixel={x},{y}");
                assert_eq!(&pixel[..3], &[255, 140, 0], "straight alpha must not darken the edge");
            }
        }
    }

    #[test]
    fn base_icon_pixels_outside_the_badge_are_preserved() {
        let size = 32;
        let mut pixels = [32, 64, 96, 255].repeat(size * size);
        let before = pixels.clone();
        draw_attention_dot(&mut pixels, size as u32);
        for y in 0..size {
            for x in 0..size {
                if x < 24 || y >= 8 {
                    let offset = (y * size + x) * 4;
                    assert_eq!(&pixels[offset..offset + 4], &before[offset..offset + 4]);
                }
            }
        }
        assert_ne!(pixels, before);
    }

    #[test]
    fn invalid_rasters_are_not_partially_changed() {
        for size in [0, 16, u32::MAX] {
            let mut pixels = vec![77; 5];
            draw_attention_dot(&mut pixels, size);
            assert_eq!(pixels, [77; 5]);
        }
    }
}
