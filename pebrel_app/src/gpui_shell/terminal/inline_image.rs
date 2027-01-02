//! Bounded decode/cache state for terminal image protocols.
//!
//! Encoded bytes arrive through the PTY, but decoding is serialized on the
//! background executor. This prevents a burst of compressed image bombs from
//! expanding concurrently on the UI thread or exhausting process memory.

use std::collections::VecDeque;
use std::sync::{Arc, Weak};

use gpui::{App, Bounds, ContentMask, Corners, Pixels, RenderImage, Window, point, px, size};
use image::{Frame, ImageFormat};
use pebrel_terminal::inline_image::{ImageLayout, ImagePlacement, ImageRun};

const MAX_IMAGE_PIXELS: u64 = 16 * 1024 * 1024;
const MAX_IMAGE_ENCODED_BYTES: usize = 12 * 1024 * 1024;
const MAX_IMAGE_DECODED_BYTES: usize = 64 * 1024 * 1024;
const MAX_CACHED_IMAGES: usize = 16;
const MAX_CACHE_BYTES: usize = 128 * 1024 * 1024;
const MAX_QUEUED_IMAGES: usize = 16;
const MAX_QUEUED_BYTES: usize = 32 * 1024 * 1024;

enum ImageData {
    Encoded(Arc<Vec<u8>>),
    Sixel { image: Arc<pebrel_terminal::sixel::SixelImage>, background: [u8; 3] },
    Transfer { data: Weak<Vec<u8>>, channels: u8 },
}

impl ImageData {
    fn encoded_bytes(&self) -> usize {
        match self {
            Self::Encoded(data) => data.len(),
            Self::Sixel { image, .. } => image.encoded_len(),
            Self::Transfer { .. } => 0,
        }
    }

    fn available(&self) -> bool {
        match self {
            Self::Encoded(_) | Self::Sixel { .. } => true,
            Self::Transfer { data, .. } => data.strong_count() != 0,
        }
    }
}

pub(super) struct PendingInlineImage {
    sequence: u64,
    data: ImageData,
    placement: ImagePlacement,
}

#[derive(Clone)]
pub(super) struct InlineImage {
    pub image: Arc<RenderImage>,
    pub placement: ImagePlacement,
    decoded_bytes: usize,
}

#[derive(Default)]
pub(super) struct InlineImageStore {
    queued: VecDeque<PendingInlineImage>,
    queued_bytes: usize,
    decoding: Option<u64>,
    next_sequence: u64,
    images: VecDeque<(u64, InlineImage)>,
    decoded_bytes: usize,
    retired: Vec<Arc<RenderImage>>,
}

impl InlineImageStore {
    fn prune_images(&mut self) {
        self.images.retain(|(_, image)| {
            if image.placement.is_alive() {
                true
            } else {
                self.retired.push(image.image.clone());
                false
            }
        });
        self.decoded_bytes = self.images.iter().map(|(_, image)| image.decoded_bytes).sum();
    }

    pub fn release_retired(&mut self, window: Option<&mut Window>, cx: &mut App) {
        let images = std::mem::take(&mut self.retired);
        if let Some(window) = window {
            for image in images {
                cx.drop_image(image, Some(window));
            }
        } else if !images.is_empty() {
            // 窗格销毁或解码回调可能发生在窗口更新栈内；延后到窗口归还 App 后释放 atlas。
            cx.defer(move |cx| {
                for image in images {
                    cx.drop_image(image, None);
                }
            });
        }
    }

    pub fn clear(&mut self, cx: &mut App) {
        self.retired.extend(self.images.drain(..).map(|(_, image)| image.image));
        self.queued.clear();
        self.queued_bytes = 0;
        self.decoding = None;
        self.decoded_bytes = 0;
        self.release_retired(None, cx);
    }

    fn prune_queued(&mut self) {
        self.queued.retain(|pending| pending.placement.is_alive() && pending.data.available());
        self.queued_bytes = self.queued.iter().map(|pending| pending.data.encoded_bytes()).sum();
    }

    fn contains(&self, id: u64) -> bool {
        self.decoding == Some(id)
            || self.queued.iter().any(|pending| pending.placement.id == id)
            || self
                .images
                .iter()
                .any(|(_, image)| image.placement.id == id && image.placement.is_alive())
    }

    pub fn enqueue(
        &mut self,
        data: Arc<Vec<u8>>,
        placement: ImagePlacement,
    ) -> Result<(), &'static str> {
        self.enqueue_encoded(ImageData::Encoded(data), placement)
    }

    pub fn enqueue_inline(
        &mut self,
        data: pebrel_terminal::inline_image::ImageData,
        placement: ImagePlacement,
        palette: &super::colors::Palette,
    ) -> Result<(), &'static str> {
        use pebrel_terminal::inline_image::ImageData as Payload;
        match data {
            Payload::Encoded(bytes) => self.enqueue(bytes, placement),
            Payload::Sixel(image) => {
                let background = image
                    .background_color()
                    .map(|color| {
                        let rgb = super::element::rgb_from_rgba(palette.resolve(
                            color,
                            &Default::default(),
                            false,
                        ));
                        [rgb.r, rgb.g, rgb.b]
                    })
                    .unwrap_or_default();
                self.enqueue_encoded(ImageData::Sixel { image, background }, placement)
            },
        }
    }

    fn enqueue_encoded(
        &mut self,
        data: ImageData,
        placement: ImagePlacement,
    ) -> Result<(), &'static str> {
        if data.encoded_bytes() > MAX_IMAGE_ENCODED_BYTES {
            return Err("encoded terminal image exceeds 12 MiB");
        }
        if !placement.layout.width.is_finite()
            || !placement.layout.height.is_finite()
            || placement.layout.width <= 0.0
            || placement.layout.height <= 0.0
        {
            return Err("terminal image has an invalid display size");
        }
        if !placement.is_alive() {
            return Ok(());
        }
        self.prune_queued();
        if self
            .queued
            .iter()
            .filter(|pending| !matches!(pending.data, ImageData::Transfer { .. }))
            .count()
            >= MAX_QUEUED_IMAGES
        {
            return Err("too many terminal images are waiting to decode");
        }
        let next_bytes = self
            .queued_bytes
            .checked_add(data.encoded_bytes())
            .ok_or("terminal image queue size overflow")?;
        if next_bytes > MAX_QUEUED_BYTES {
            return Err("terminal image decode queue exceeds 32 MiB");
        }

        let sequence = self.next_sequence;
        self.next_sequence = self.next_sequence.wrapping_add(1);
        self.queued.push_back(PendingInlineImage { sequence, data, placement });
        self.queued_bytes = next_bytes;
        Ok(())
    }

    /// Core-owned graphics resources use weak queue slots. PNG and raw pixels
    /// share the same lifetime and serialized background decoder.
    pub fn enqueue_kitty(
        &mut self,
        data: Weak<Vec<u8>>,
        channels: u8,
        placement: ImagePlacement,
    ) -> Result<(), &'static str> {
        use pebrel_terminal::inline_image::ImageFormat as TransferFormat;
        let Some(owner) = data.upgrade() else { return Ok(()) };
        match placement.format {
            TransferFormat::Raw if matches!(channels, 3 | 4) => {
                if owner.len() > MAX_IMAGE_DECODED_BYTES {
                    return Err("image transfer exceeds the decoded image budget");
                }
            },
            TransferFormat::Png if channels == 0 => {
                if owner.len() > pebrel_terminal::kitty_graphics::MAX_TRANSFER_BYTES {
                    return Err("PNG transfer exceeds the protocol payload budget");
                }
            },
            _ => return Err("image transfer has an unsupported channel count"),
        }
        if !placement.layout.width.is_finite()
            || !placement.layout.height.is_finite()
            || placement.layout.width <= 0.0
            || placement.layout.height <= 0.0
        {
            return Err("image transfer has an invalid display size");
        }
        let pixels = placement.layout.width as u64 * placement.layout.height as u64;
        if pixels > MAX_IMAGE_PIXELS {
            return Err("image transfer exceeds the pixel budget");
        }
        if placement.format == TransferFormat::Raw
            && (pixels * u64::from(channels)) != owner.len() as u64
        {
            return Err("image transfer is shorter than its declared size");
        }
        if !placement.is_alive() {
            return Ok(());
        }
        self.prune_queued();
        if self.contains(placement.id) {
            return Ok(());
        }
        // The core retains at most 16 resources within its 128 MiB budget.
        // Weak slots do not retain additional encoded data or consume the OSC/SIXEL queue.
        if self
            .queued
            .iter()
            .filter(|pending| matches!(pending.data, ImageData::Transfer { .. }))
            .count()
            >= MAX_CACHED_IMAGES
        {
            return Err("too many terminal images are waiting to decode");
        }

        let sequence = self.next_sequence;
        self.next_sequence = self.next_sequence.wrapping_add(1);
        self.queued.push_back(PendingInlineImage {
            sequence,
            data: ImageData::Transfer { data, channels },
            placement,
        });
        Ok(())
    }

    pub fn start_next(&mut self) -> Option<PendingInlineImage> {
        if self.decoding.is_some() {
            return None;
        }
        while let Some(pending) = self.queued.pop_front() {
            self.queued_bytes = self.queued_bytes.saturating_sub(pending.data.encoded_bytes());
            if pending.placement.is_alive() && pending.data.available() {
                self.decoding = Some(pending.placement.id);
                return Some(pending);
            }
        }
        None
    }

    pub fn finish(&mut self, result: Result<(u64, InlineImage), String>) -> Result<(), String> {
        self.decoding = None;
        let (sequence, image) = result?;
        if !image.placement.is_alive() {
            return Ok(());
        }
        if image.decoded_bytes > MAX_IMAGE_DECODED_BYTES {
            return Err("decoded terminal image exceeds 64 MiB".to_owned());
        }

        self.prune_images();
        while self.images.len() >= MAX_CACHED_IMAGES
            || self.decoded_bytes.saturating_add(image.decoded_bytes) > MAX_CACHE_BYTES
        {
            let Some((_, evicted)) = self.images.pop_front() else { break };
            self.decoded_bytes = self.decoded_bytes.saturating_sub(evicted.decoded_bytes);
            self.retired.push(evicted.image);
        }
        self.decoded_bytes += image.decoded_bytes;
        self.images.push_back((sequence, image));
        Ok(())
    }

    /// Grid erasure invalidates both queued jobs and decoded cache entries.
    pub fn frame_images(&mut self) -> Vec<InlineImage> {
        self.prune_images();
        self.images.iter().map(|(_, image)| image.clone()).collect()
    }
}

pub(super) fn decode(pending: PendingInlineImage) -> Result<(u64, InlineImage), String> {
    let (render_image, decoded_bytes) = match pending.data {
        ImageData::Transfer { data, channels } => {
            let data = data.upgrade().ok_or("image transfer expired")?;
            match pending.placement.format {
                pebrel_terminal::inline_image::ImageFormat::Raw => {
                    decode_pixels(&data, channels, pending.placement.layout)?
                },
                pebrel_terminal::inline_image::ImageFormat::Png => {
                    let rgba = decode_rgba(
                        &data,
                        ImageFormat::Png,
                        pebrel_terminal::kitty_graphics::MAX_TRANSFER_BYTES,
                    )?;
                    if rgba.width() as f32 != pending.placement.layout.width
                        || rgba.height() as f32 != pending.placement.layout.height
                    {
                        return Err("PNG geometry differs from its placement".to_owned());
                    }
                    render_rgba(rgba)
                },
            }
        },
        ImageData::Encoded(data) => decode_bytes(data.as_slice())?,
        ImageData::Sixel { image, background } => {
            let (width, height) = image.dimensions();
            let rgba =
                image.decode_rgba_with_background(background).ok_or("invalid SIXEL image")?;
            let buffer =
                image::RgbaImage::from_raw(width, height, rgba).ok_or("invalid SIXEL pixels")?;
            render_rgba(buffer)
        },
    };
    Ok((
        pending.sequence,
        InlineImage { image: render_image, placement: pending.placement, decoded_bytes },
    ))
}

/// Turn a image transfer into a texture. The protocol transfers pixels in RGB or
/// RGBA order, so nothing is guessed from the bytes; only the channel swap GPUI
/// expects is applied.
fn decode_pixels(
    data: &[u8],
    channels: u8,
    layout: ImageLayout,
) -> Result<(Arc<RenderImage>, usize), String> {
    let width = layout.width.round() as usize;
    let height = layout.height.round() as usize;
    let Some(pixels) = width.checked_mul(height) else {
        return Err("image transfer has an impossible size".to_owned());
    };
    if width == 0 || height == 0 || pixels as u64 > MAX_IMAGE_PIXELS {
        return Err("image transfer has an impossible size".to_owned());
    }
    let stride = usize::from(channels);
    let Some(needed) = pixels.checked_mul(stride) else {
        return Err("image transfer has an impossible size".to_owned());
    };
    let Some(source) = data.get(..needed) else {
        return Err("image transfer is shorter than its declared size".to_owned());
    };

    let bgra = pixels_to_bgra(source, channels, pixels)?;
    let decoded_bytes = bgra.len();
    let Some(buffer) = image::RgbaImage::from_raw(width as u32, height as u32, bgra) else {
        return Err("image transfer has an impossible size".to_owned());
    };
    Ok((Arc::new(RenderImage::new([Frame::new(buffer)])), decoded_bytes))
}

/// Repack `pixels` worth of RGB/RGBA source bytes into the BGRA order GPUI
/// samples. Transparent-capable transfers keep their alpha; RGB ones become
/// opaque. Kept separate from texture creation so the byte layout is testable
/// without a window.
fn pixels_to_bgra(source: &[u8], channels: u8, pixels: usize) -> Result<Vec<u8>, String> {
    let stride = usize::from(channels);
    let Some(needed) = pixels.checked_mul(stride) else {
        return Err("image transfer has an impossible size".to_owned());
    };
    let Some(source) = source.get(..needed) else {
        return Err("image transfer is shorter than its declared size".to_owned());
    };

    let mut bgra = vec![0u8; pixels * 4];
    for (index, pixel) in source.chunks_exact(stride).enumerate() {
        let target = &mut bgra[index * 4..(index + 1) * 4];
        target[0] = pixel[2];
        target[1] = pixel[1];
        target[2] = pixel[0];
        target[3] = if stride == 4 { pixel[3] } else { 0xff };
    }
    Ok(bgra)
}

/// Paint only cells present in this frame's grid snapshot. Sampling always
/// uses the full image bounds, so erased/reflowed fragments are never stretched.
pub(super) fn paint(
    images: &[InlineImage],
    runs: &[ImageRun],
    bounds: Bounds<Pixels>,
    cell_width: Pixels,
    cell_height: Pixels,
    row_y: &dyn Fn(f32) -> Pixels,
    window: &mut Window,
) {
    window.with_content_mask(Some(ContentMask { bounds }), |window| {
        for_each_paint_batch(
            images,
            runs,
            bounds,
            cell_width,
            cell_height,
            row_y,
            |inline, image_bounds, clip| {
                // Keep full texture coordinates: GPUI rounds sub-image UVs to
                // source pixels, which loses rows when a tiny image is enlarged.
                window.with_content_mask(Some(ContentMask { bounds: clip }), |window| {
                    let _ = window.paint_image(
                        image_bounds,
                        image_bounds,
                        Corners::all(px(0.0)),
                        inline.image.clone(),
                        0,
                        false,
                    );
                });
            },
        );
    });
}

/// 仅合并相邻且映射相同的片段；不跨擦除空洞，也不为每帧分配新的批次数组。
fn for_each_paint_batch(
    images: &[InlineImage],
    runs: &[ImageRun],
    bounds: Bounds<Pixels>,
    cell_width: Pixels,
    cell_height: Pixels,
    row_y: &dyn Fn(f32) -> Pixels,
    mut emit: impl FnMut(&InlineImage, Bounds<Pixels>, Bounds<Pixels>),
) -> usize {
    let mut pending: Option<(&InlineImage, Bounds<Pixels>, Bounds<Pixels>)> = None;
    let mut emitted = 0;
    for run in runs {
        let Some(inline) = images.iter().find(|image| image.placement.id == run.id) else {
            continue;
        };
        let (image_bounds, clip) = image_geometry(
            inline.placement.layout,
            run,
            bounds.origin,
            cell_width,
            cell_height,
            row_y,
        );
        if clip.size.width <= px(0.0) || clip.size.height <= px(0.0) {
            continue;
        }
        if let Some((previous, previous_bounds, previous_clip)) = pending.as_mut()
            && Arc::ptr_eq(&previous.image, &inline.image)
            && *previous_bounds == image_bounds
            && previous_clip.origin.y == clip.origin.y
            && previous_clip.size.height == clip.size.height
            && previous_clip.origin.x + previous_clip.size.width == clip.origin.x
        {
            previous_clip.size.width += clip.size.width;
            continue;
        }
        if let Some((image, image_bounds, clip)) = pending.take() {
            emit(image, image_bounds, clip);
            emitted += 1;
        }
        pending = Some((inline, image_bounds, clip));
    }
    if let Some((image, image_bounds, clip)) = pending {
        emit(image, image_bounds, clip);
        emitted += 1;
    }
    emitted
}

pub(super) fn image_geometry(
    layout: ImageLayout,
    run: &ImageRun,
    origin: gpui::Point<Pixels>,
    cell_width: Pixels,
    cell_height: Pixels,
    row_y: &dyn Fn(f32) -> Pixels,
) -> (Bounds<Pixels>, Bounds<Pixels>) {
    let tile_origin =
        point(origin.x + cell_width * run.column as f32, origin.y + row_y(run.row as f32));
    if let Some(placement) = &run.placement {
        let crop_origin = point(
            tile_origin.x + cell_width * (placement.offset_x_cells - run.source_column as f32),
            tile_origin.y + cell_height * (placement.offset_y_cells - run.source_row as f32),
        );
        let crop_size =
            size(cell_width * placement.width_cells, cell_height * placement.height_cells);
        let sx = crop_size.width / placement.source_width;
        let sy = crop_size.height / placement.source_height;
        let image_bounds = Bounds::new(
            point(crop_origin.x - sx * placement.source_x, crop_origin.y - sy * placement.source_y),
            size(sx * layout.width, sy * layout.height),
        );
        let clip = Bounds::new(tile_origin, size(cell_width * run.columns as f32, cell_height))
            .intersect(&Bounds::new(crop_origin, crop_size));
        return (image_bounds, clip);
    }
    let image_bounds = Bounds::new(
        point(
            tile_origin.x - cell_width * run.source_column as f32,
            tile_origin.y - cell_height * run.source_row as f32,
        ),
        size(
            cell_width * (layout.width / layout.cell_width),
            cell_height * (layout.height / layout.cell_height),
        ),
    );
    let clip = Bounds::new(tile_origin, size(cell_width * run.columns as f32, cell_height))
        .intersect(&image_bounds);
    (image_bounds, clip)
}

pub(super) fn decode_bytes(data: &[u8]) -> Result<(Arc<RenderImage>, usize), String> {
    let format = image::guess_format(data)
        .map_err(|error| format!("unsupported terminal image: {error}"))?;
    if !matches!(format, ImageFormat::Png | ImageFormat::Jpeg | ImageFormat::Gif) {
        return Err(format!("unsupported terminal image format: {format:?}"));
    }

    Ok(render_rgba(decode_rgba(data, format, MAX_IMAGE_ENCODED_BYTES)?))
}

fn render_rgba(mut bgra: image::RgbaImage) -> (Arc<RenderImage>, usize) {
    let decoded_bytes = bgra.len();
    for pixel in bgra.chunks_exact_mut(4) {
        pixel.swap(0, 2);
    }
    let render_image = Arc::new(RenderImage::new([Frame::new(bgra)]));
    (render_image, decoded_bytes)
}

/// Clipboard bitmaps may be uncompressed; normalization shares the terminal
/// decoder's pixel/allocation limits while keeping its protocol formats intact.
pub(super) fn clipboard_png(data: &[u8]) -> Result<Vec<u8>, String> {
    let format = image::guess_format(data)
        .map_err(|error| format!("unsupported clipboard image: {error}"))?;
    if !matches!(
        format,
        ImageFormat::Png
            | ImageFormat::Jpeg
            | ImageFormat::Gif
            | ImageFormat::Bmp
            | ImageFormat::Tiff
            | ImageFormat::WebP
    ) {
        return Err(format!("unsupported clipboard image format: {format:?}"));
    }
    let rgba = decode_rgba(data, format, MAX_IMAGE_DECODED_BYTES)?;
    let mut output = std::io::Cursor::new(Vec::new());
    image::DynamicImage::ImageRgba8(rgba)
        .write_to(&mut output, ImageFormat::Png)
        .map_err(|error| format!("could not encode clipboard image: {error}"))?;
    let png = output.into_inner();
    if png.len() > MAX_IMAGE_ENCODED_BYTES {
        return Err("clipboard PNG exceeds 12 MiB".to_owned());
    }
    Ok(png)
}

fn decode_rgba(
    data: &[u8],
    format: ImageFormat,
    encoded_limit: usize,
) -> Result<image::RgbaImage, String> {
    if data.len() > encoded_limit {
        return Err("encoded image exceeds its size limit".to_owned());
    }

    let (encoded_width, encoded_height) =
        image::ImageReader::with_format(std::io::Cursor::new(data), format)
            .into_dimensions()
            .map_err(|error| format!("failed to read terminal image dimensions: {error}"))?;
    let pixels = u64::from(encoded_width)
        .checked_mul(u64::from(encoded_height))
        .ok_or_else(|| "terminal image dimensions overflow".to_owned())?;
    if pixels == 0 || pixels > MAX_IMAGE_PIXELS {
        return Err("terminal image exceeds 16 megapixels".to_owned());
    }
    let decoded_bytes = usize::try_from(pixels.checked_mul(4).unwrap_or(u64::MAX))
        .map_err(|_| "terminal image allocation size overflow".to_owned())?;
    if decoded_bytes > MAX_IMAGE_DECODED_BYTES {
        return Err("decoded terminal image exceeds 64 MiB".to_owned());
    }

    // Decode only the first frame and cap allocations before decoding.
    let mut reader = image::ImageReader::with_format(std::io::Cursor::new(data), format);
    let mut limits = image::Limits::default();
    limits.max_alloc = Some(MAX_IMAGE_DECODED_BYTES as u64);
    reader.limits(limits);
    let decoded =
        reader.decode().map_err(|error| format!("failed to decode terminal image: {error}"))?;
    let (actual_width, actual_height) = (decoded.width(), decoded.height());
    if actual_width != encoded_width || actual_height != encoded_height {
        return Err("terminal image dimensions changed while decoding".to_owned());
    }

    Ok(decoded.into_rgba8())
}

#[cfg(test)]
mod tests {
    use super::*;
    use pebrel_terminal::inline_image::{
        ImageFormat as TransferFormat, ImageIdentity, ImageLayout,
    };

    fn placement(image: &Arc<ImageIdentity>) -> ImagePlacement {
        ImagePlacement {
            id: image.id,
            lifetime: Arc::downgrade(image),
            format: TransferFormat::Raw,
            layout: ImageLayout {
                width: 2.0,
                height: 1.0,
                cell_width: 1.0,
                cell_height: 1.0,
                columns: 2,
                rows: 1,
            },
        }
    }

    fn pending(data: Vec<u8>) -> PendingInlineImage {
        PendingInlineImage {
            sequence: 7,
            data: ImageData::Encoded(Arc::new(data)),
            placement: placement(&ImageIdentity::new()),
        }
    }

    #[test]
    fn raw_rgb_pixels_are_repacked_into_opaque_bgra() {
        let bgra = pixels_to_bgra(&[10, 20, 30, 40, 50, 60], 3, 2).unwrap();
        assert_eq!(bgra, vec![30, 20, 10, 0xff, 60, 50, 40, 0xff]);
    }

    #[test]
    fn raw_rgba_pixels_keep_their_alpha_when_repacked() {
        let bgra = pixels_to_bgra(&[10, 20, 30, 40], 4, 1).unwrap();
        assert_eq!(bgra, vec![30, 20, 10, 40]);
    }

    #[test]
    fn raw_pixels_shorter_than_the_declared_size_are_rejected() {
        let error = pixels_to_bgra(&[1, 2, 3], 3, 2).unwrap_err();
        assert!(error.contains("shorter"), "{error}");
    }

    #[test]
    fn raw_transfer_lands_in_the_cache_with_the_placement_geometry() {
        let mut store = InlineImageStore::default();
        let image = ImageIdentity::new();
        let placement = placement(&image);
        let pixels = Arc::new(vec![1, 2, 3, 4, 5, 6]);
        store.enqueue_kitty(Arc::downgrade(&pixels), 3, placement).unwrap();
        let pending = store.start_next().expect("queued transfer should start");
        let (_, decoded) = decode(pending).unwrap();
        assert_eq!(decoded.decoded_bytes, 8);
        assert_eq!(decoded.placement.layout.columns, 2);
    }

    #[test]
    fn raw_transfer_with_an_unknown_channel_count_is_dropped() {
        let mut store = InlineImageStore::default();
        let image = ImageIdentity::new();
        let pixels = Arc::new(vec![0; 8]);
        let error = store.enqueue_kitty(Arc::downgrade(&pixels), 2, placement(&image)).unwrap_err();
        assert!(error.contains("channel"), "{error}");
    }

    #[test]
    fn kitty_png_crosses_the_owned_queue_limit_and_reaches_the_decoded_cache() {
        use image::ImageEncoder as _;
        use image::codecs::png::{CompressionType, FilterType, PngEncoder};
        for (width, height) in [(2048_u32, 1920_u32), (4096, 2160)] {
            let mut png = Vec::new();
            let rgba = [10_u8, 20, 30, 255].repeat(width as usize * height as usize);
            PngEncoder::new_with_quality(
                &mut png,
                CompressionType::Uncompressed,
                FilterType::NoFilter,
            )
            .write_image(&rgba, width, height, image::ExtendedColorType::Rgba8)
            .unwrap();
            drop(rgba);
            assert!(png.len() > MAX_IMAGE_ENCODED_BYTES);
            if width == 4096 {
                assert!(png.len() > MAX_QUEUED_BYTES);
            }
            assert!(png.len() <= pebrel_terminal::kitty_graphics::MAX_TRANSFER_BYTES);
            let data = Arc::new(png);
            let id = ImageIdentity::new();
            let mut placement = placement(&id);
            placement.format = TransferFormat::Png;
            placement.layout.width = width as f32;
            placement.layout.height = height as f32;
            placement.layout.cell_width = width as f32 / 2.0;
            placement.layout.cell_height = height as f32;
            let mut store = InlineImageStore::default();
            store.enqueue_kitty(Arc::downgrade(&data), 0, placement).unwrap();
            assert_eq!(Arc::strong_count(&data), 1, "the queue must not own the container");
            assert_eq!(store.queued_bytes, 0);
            let decoded = decode(store.start_next().unwrap()).unwrap();
            assert_eq!(decoded.1.decoded_bytes, width as usize * height as usize * 4);
            assert_eq!(&decoded.1.image.as_bytes(0).unwrap()[..4], &[30, 20, 10, 255]);
            store.finish(Ok(decoded)).unwrap();
            assert_eq!(store.frame_images().len(), 1);
            assert!(store.decoded_bytes <= MAX_CACHE_BYTES);
        }
    }

    #[test]
    fn kitty_png_slots_remain_bounded_and_release_expired_source_owners() {
        let mut store = InlineImageStore::default();
        let data = Arc::new(encoded_png());
        let owners: Vec<_> = (0..MAX_CACHED_IMAGES + 1).map(|_| ImageIdentity::new()).collect();
        for owner in &owners[..MAX_CACHED_IMAGES] {
            let mut placement = placement(owner);
            placement.format = TransferFormat::Png;
            store.enqueue_kitty(Arc::downgrade(&data), 0, placement).unwrap();
        }
        let mut placement = placement(owners.last().unwrap());
        placement.format = TransferFormat::Png;
        assert!(store.enqueue_kitty(Arc::downgrade(&data), 0, placement).is_err());
        assert_eq!(Arc::strong_count(&data), 1);
        drop(data);
        assert!(store.start_next().is_none());
        assert!(store.decoding.is_none());
        assert_eq!(store.queued_bytes, 0);
    }

    #[test]
    fn png_transfer_converts_supported_sixteen_bit_samples_to_bgra() {
        let pixels =
            image::ImageBuffer::from_pixel(2, 1, image::Rgba([65535_u16, 0, 32896, 65535]));
        let mut png = std::io::Cursor::new(Vec::new());
        image::DynamicImage::ImageRgba16(pixels).write_to(&mut png, ImageFormat::Png).unwrap();
        let data = Arc::new(png.into_inner());
        let owner = ImageIdentity::new();
        let mut placement = placement(&owner);
        placement.format = TransferFormat::Png;
        let mut store = InlineImageStore::default();
        store.enqueue_kitty(Arc::downgrade(&data), 0, placement).unwrap();
        let (_, decoded) = decode(store.start_next().unwrap()).unwrap();
        assert_eq!(
            decoded.image.as_bytes(0),
            Some([128, 0, 255, 255, 128, 0, 255, 255].as_slice())
        );
    }

    #[test]
    fn kitty_queue_has_reserved_weak_slots_and_deduplicates_resource_decodes() {
        let mut store = InlineImageStore::default();
        let encoded_ids: Vec<_> = (0..MAX_QUEUED_IMAGES).map(|_| ImageIdentity::new()).collect();
        let encoded = Arc::new(encoded_png());
        for id in &encoded_ids {
            store.enqueue(encoded.clone(), placement(id)).unwrap();
        }
        let encoded_bytes = store.queued_bytes;
        let raw_ids: Vec<_> = (0..MAX_CACHED_IMAGES).map(|_| ImageIdentity::new()).collect();
        let raw: Vec<_> = (0..MAX_CACHED_IMAGES).map(|_| Arc::new(vec![1u8; 8])).collect();
        for (id, data) in raw_ids.iter().zip(&raw) {
            store.enqueue_kitty(Arc::downgrade(data), 4, placement(id)).unwrap();
            store.enqueue_kitty(Arc::downgrade(data), 4, placement(id)).unwrap();
            assert_eq!(Arc::strong_count(data), 1, "queue must not retain raw pixel storage");
        }
        assert_eq!(store.queued.len(), MAX_QUEUED_IMAGES + MAX_CACHED_IMAGES);
        assert_eq!(store.queued_bytes, encoded_bytes);
        while let Some(pending) = store.start_next() {
            store.finish(decode(pending)).unwrap();
        }
        let id = raw_ids.last().unwrap();
        store.enqueue_kitty(Arc::downgrade(raw.last().unwrap()), 4, placement(id)).unwrap();
        assert!(store.queued.is_empty(), "new placements reuse the cached bitmap");
        assert!(store.decoded_bytes <= MAX_CACHE_BYTES);
    }

    #[test]
    fn kitty_expired_raw_storage_is_skipped_without_leaving_the_decoder_busy() {
        let mut store = InlineImageStore::default();
        let id = ImageIdentity::new();
        let raw = Arc::new(vec![1u8; 8]);
        let weak = Arc::downgrade(&raw);
        store.enqueue_kitty(weak.clone(), 4, placement(&id)).unwrap();
        drop(raw);
        assert!(weak.upgrade().is_none());
        assert!(store.start_next().is_none());
        assert!(store.decoding.is_none());
    }

    #[test]
    fn kitty_crop_uses_full_texture_coordinates_without_shrinking_at_the_viewport_edge() {
        use pebrel_terminal::inline_image::KittyPlacement;
        let resource = ImageIdentity::new();
        let lease = ImageIdentity::new();
        let placement = Arc::new(KittyPlacement {
            id: lease.id,
            identity: Arc::downgrade(&lease),
            resource: resource.clone(),
            source_x: 2.0,
            source_y: 0.0,
            source_width: 2.0,
            source_height: 2.0,
            width_cells: 2.0,
            height_cells: 1.0,
            offset_x_cells: 0.0,
            offset_y_cells: 0.0,
            columns: 2,
            rows: 1,
        });
        let run = ImageRun {
            id: resource.id,
            row: 0,
            column: 5,
            source_row: 0,
            source_column: 0,
            columns: 2,
            placement: Some(placement),
        };
        let layout = ImageLayout {
            width: 4.0,
            height: 2.0,
            cell_width: 10.0,
            cell_height: 20.0,
            columns: 2,
            rows: 1,
        };
        let (image, clip) =
            image_geometry(layout, &run, point(px(0.0), px(0.0)), px(10.0), px(20.0), &|row| {
                px(20.0) * row
            });
        assert_eq!(image.origin.x, px(30.0));
        assert_eq!(image.size, size(px(40.0), px(20.0)));
        assert_eq!(clip.origin.x, px(50.0));
        assert_eq!(clip.size.width, px(20.0));
        let viewport = Bounds::new(point(px(0.0), px(0.0)), size(px(55.0), px(100.0)));
        assert_eq!(clip.intersect(&viewport).size.width, px(5.0));
    }

    #[test]
    fn tiled_paint_batches_preserve_holes_and_different_source_transforms() {
        use pebrel_terminal::inline_image::KittyPlacement;
        let resource = ImageIdentity::new();
        let layout = ImageLayout {
            width: 460.0,
            height: 400.0,
            cell_width: 10.0,
            cell_height: 20.0,
            columns: 46,
            rows: 20,
        };
        let (texture, decoded_bytes) = decode_pixels(&vec![127; 460 * 400 * 4], 4, layout).unwrap();
        let images = [InlineImage {
            image: texture,
            decoded_bytes,
            placement: ImagePlacement {
                id: resource.id,
                lifetime: Arc::downgrade(&resource),
                format: TransferFormat::Raw,
                layout,
            },
        }];
        let mut leases = Vec::new();
        let mut runs = Vec::new();
        for row in 0..20u16 {
            for column in 0..46u16 {
                let lease = ImageIdentity::new();
                let placement = Arc::new(KittyPlacement {
                    id: lease.id,
                    identity: Arc::downgrade(&lease),
                    resource: resource.clone(),
                    source_x: f32::from(column) * 10.0,
                    source_y: f32::from(row) * 20.0,
                    source_width: 10.0,
                    source_height: 20.0,
                    width_cells: 1.0,
                    height_cells: 1.0,
                    offset_x_cells: 0.0,
                    offset_y_cells: 0.0,
                    columns: 1,
                    rows: 1,
                });
                leases.push(lease);
                runs.push(ImageRun {
                    id: resource.id,
                    row: row + 1,
                    column: column + 1,
                    source_row: 0,
                    source_column: 0,
                    columns: 1,
                    placement: Some(placement),
                });
            }
        }
        let viewport = Bounds::new(point(px(0.0), px(0.0)), size(px(1200.0), px(800.0)));
        let draw = |runs: &[ImageRun]| {
            let mut output = Vec::new();
            let count = for_each_paint_batch(
                &images,
                runs,
                viewport,
                px(10.0),
                px(20.0),
                &|row| px(20.0) * row,
                |_, image, clip| output.push((image, clip)),
            );
            assert_eq!(count, output.len());
            output
        };
        assert_eq!(runs.len(), 920);
        let full = draw(&runs);
        assert_eq!(full.len(), 20, "one paint submission per contiguous row, not per cell");
        for (row, (image, clip)) in full.iter().enumerate() {
            assert_eq!(*image, Bounds::new(point(px(10.0), px(20.0)), size(px(460.0), px(400.0))));
            assert_eq!(
                *clip,
                Bounds::new(
                    point(px(10.0), px(20.0) * (row + 1) as f32),
                    size(px(460.0), px(20.0))
                )
            );
        }
        runs.retain(|run| run.row != 1 || run.column != 21);
        let erased = draw(&runs);
        assert_eq!(erased.len(), 21);
        assert_eq!(erased[0].1.size.width, px(200.0));
        assert_eq!(erased[1].1.origin.x, px(220.0));
        assert_eq!(erased[1].1.size.width, px(250.0));
        Arc::get_mut(runs[1].placement.as_mut().unwrap()).unwrap().source_x = 0.0;
        assert_eq!(
            draw(&runs).len(),
            23,
            "same texture alone does not permit merging different mappings"
        );
    }

    fn encoded_png() -> Vec<u8> {
        let pixels = image::RgbaImage::from_pixel(2, 1, image::Rgba([10, 20, 30, 255]));
        let mut output = std::io::Cursor::new(Vec::new());
        image::DynamicImage::ImageRgba8(pixels).write_to(&mut output, ImageFormat::Png).unwrap();
        output.into_inner()
    }

    #[test]
    fn queue_rejects_unbounded_encoded_backlog() {
        let mut store = InlineImageStore::default();
        let chunk = Arc::new(vec![0; 3 * 1024 * 1024]);
        let image = ImageIdentity::new();
        for _ in 0..10 {
            store.enqueue(chunk.clone(), placement(&image)).unwrap();
        }
        assert!(store.enqueue(chunk, placement(&image)).is_err());
    }

    #[test]
    fn decode_png_produces_one_bgra_frame() {
        let (sequence, decoded) = decode(pending(encoded_png())).unwrap();
        assert_eq!(sequence, 7);
        assert_eq!(decoded.image.frame_count(), 1);
        assert_eq!(decoded.image.as_bytes(0), Some([30, 20, 10, 255, 30, 20, 10, 255].as_slice()));
    }

    #[test]
    fn decode_gif_keeps_only_the_first_frame() {
        use image::codecs::gif::{GifEncoder, Repeat};

        let mut encoded = Vec::new();
        {
            let mut encoder = GifEncoder::new(&mut encoded);
            encoder.set_repeat(Repeat::Infinite).unwrap();
            encoder
                .encode_frame(Frame::new(image::RgbaImage::from_pixel(
                    2,
                    1,
                    image::Rgba([255, 0, 0, 255]),
                )))
                .unwrap();
            encoder
                .encode_frame(Frame::new(image::RgbaImage::from_pixel(
                    2,
                    1,
                    image::Rgba([0, 255, 0, 255]),
                )))
                .unwrap();
        }

        let (_, decoded) = decode(pending(encoded)).unwrap();
        assert_eq!(decoded.image.frame_count(), 1);
        assert_eq!(decoded.image.as_bytes(0), Some([0, 0, 255, 255, 0, 0, 255, 255].as_slice()));
    }

    #[test]
    fn decode_rejects_mp4_bytes() {
        let Err(error) = decode(pending(b"\0\0\0\x18ftypmp42not-an-image".to_vec())) else {
            panic!("MP4 input was accepted as a terminal image");
        };
        assert!(error.contains("unsupported terminal image"));
    }

    #[test]
    fn clipboard_bitmaps_become_png_without_extending_terminal_protocol_formats() {
        let pixels = image::RgbaImage::from_pixel(2, 1, image::Rgba([10, 20, 30, 255]));
        for format in [ImageFormat::Bmp, ImageFormat::Tiff] {
            let mut bitmap = std::io::Cursor::new(Vec::new());
            pixels.write_to(&mut bitmap, format).unwrap();
            assert!(decode_bytes(bitmap.get_ref()).is_err());
            let png = clipboard_png(bitmap.get_ref()).unwrap();
            assert_eq!(image::guess_format(&png).unwrap(), ImageFormat::Png);
            assert_eq!(image::load_from_memory(&png).unwrap().into_rgba8(), pixels);
        }
    }

    #[test]
    fn clipboard_rejects_invalid_bytes_and_pixel_bombs_before_staging() {
        assert!(clipboard_png(b"not an image").is_err());
        let mut png = encoded_png();
        png[16..20].copy_from_slice(&u32::MAX.to_be_bytes());
        assert!(clipboard_png(&png).is_err());
    }

    #[test]
    fn cache_is_bounded_by_count() {
        let mut store = InlineImageStore::default();
        let mut owners = Vec::new();
        for sequence in 0..MAX_CACHED_IMAGES + 3 {
            owners.push(ImageIdentity::new());
            let rgba = image::RgbaImage::new(1, 1);
            store
                .finish(Ok((
                    sequence as u64,
                    InlineImage {
                        image: Arc::new(RenderImage::new([Frame::new(rgba)])),
                        placement: placement(owners.last().unwrap()),
                        decoded_bytes: 4,
                    },
                )))
                .unwrap();
        }
        assert_eq!(store.frame_images().len(), MAX_CACHED_IMAGES);
    }

    #[test]
    fn cache_drops_an_image_after_its_last_grid_cell_is_removed() {
        let mut store = InlineImageStore::default();
        let owner = ImageIdentity::new();
        store
            .finish(Ok((
                0,
                InlineImage {
                    image: Arc::new(RenderImage::new([Frame::new(image::RgbaImage::new(1, 1))])),
                    placement: placement(&owner),
                    decoded_bytes: 4,
                },
            )))
            .unwrap();

        assert_eq!(store.frame_images().len(), 1);
        drop(owner);
        assert!(store.frame_images().is_empty());
        assert_eq!(store.decoded_bytes, 0);
    }

    #[cfg(feature = "gpui-test-support")]
    #[gpui::test]
    fn erasure_eviction_and_pane_release_remove_uploaded_atlas_entries(
        cx: &mut gpui::TestAppContext,
    ) {
        use gpui::{AppContext as _, Styled as _, canvas};

        let (view, window, _) = super::super::view::startup_tests::open(cx);
        let mut owners = Vec::new();
        let mut uploaded = Vec::new();
        for sequence in 0..MAX_CACHED_IMAGES + 1 {
            let owner = ImageIdentity::new();
            let render = Arc::new(RenderImage::new(vec![
                Frame::new(image::RgbaImage::new(2, 2)),
                Frame::new(image::RgbaImage::new(2, 2)),
            ]));
            view.update(window, |view, cx| {
                view.inline_images
                    .finish(Ok((
                        sequence as u64,
                        InlineImage {
                            image: render.clone(),
                            placement: placement(&owner),
                            decoded_bytes: 32,
                        },
                    )))
                    .unwrap();
                view.inline_images.release_retired(None, cx);
            });
            // 用真实 paint 上传所有帧，不能仅凭 Arc 强引用消失判断 GPU 生命周期。
            for frame in 0..render.frame_count() {
                let render = render.clone();
                window.draw(point(px(0.0), px(0.0)), size(px(16.0), px(16.0)), |_, _| {
                    canvas(
                        |_, _, _| (),
                        move |bounds, (), window, _| {
                            window
                                .paint_image(
                                    bounds,
                                    bounds,
                                    Corners::default(),
                                    render,
                                    frame,
                                    false,
                                )
                                .unwrap();
                        },
                    )
                    .size(px(16.0))
                });
            }
            window.update(|window, _| assert!(window.has_image_atlas_entry(&render)));
            owners.push(owner);
            uploaded.push(render);
        }
        window.run_until_parked();
        window.update(|window, cx| {
            assert!(!window.has_image_atlas_entry(&uploaded[0]), "cache eviction");
            drop(owners.remove(1));
            view.update(cx, |view, cx| {
                view.inline_images.frame_images();
                view.inline_images.release_retired(Some(window), cx);
            });
            assert!(!window.has_image_atlas_entry(&uploaded[1]), "grid erasure");
            assert!(window.has_image_atlas_entry(uploaded.last().unwrap()));
            drop(view);
        });
        window.run_until_parked();
        window.update(|window, _| {
            assert!(
                uploaded.iter().all(|image| !window.has_image_atlas_entry(image)),
                "pane release"
            );
        });
    }

    #[test]
    fn clearing_while_decode_runs_cannot_resurrect_image() {
        let owner = ImageIdentity::new();
        let mut store = InlineImageStore::default();
        store.enqueue(Arc::new(encoded_png()), placement(&owner)).unwrap();
        let pending = store.start_next().unwrap();
        drop(owner);
        store.finish(decode(pending)).unwrap();
        assert!(store.frame_images().is_empty());
        assert_eq!(store.decoded_bytes, 0);
        assert!(store.decoding.is_none());
    }

    #[test]
    fn obsolete_queued_jobs_release_bytes_without_decoding() {
        let owner = ImageIdentity::new();
        let mut store = InlineImageStore::default();
        store.enqueue(Arc::new(encoded_png()), placement(&owner)).unwrap();
        drop(owner);
        assert!(store.start_next().is_none());
        assert_eq!(store.queued_bytes, 0);
    }

    fn sixel_payload(transparent: bool) -> pebrel_terminal::inline_image::ImageData {
        let background = usize::from(transparent);
        let bytes = format!("\x1bP9;{background}q\"2;1;2;6#1;2;100;0;0@\x1b\\").into_bytes();
        pebrel_terminal::inline_image::ImageData::Sixel(Arc::new(
            pebrel_terminal::sixel::SixelImage::parse(bytes).unwrap(),
        ))
    }

    #[test]
    fn sixel_decodes_natural_pixels_and_keeps_aspect_in_display_geometry() {
        for transparent in [false, true] {
            let mut store = InlineImageStore::default();
            let owner = ImageIdentity::new();
            let mut placement = placement(&owner);
            placement.layout.height = 12.0;
            placement.layout.rows = 12;
            store
                .enqueue_inline(sixel_payload(transparent), placement, &Default::default())
                .unwrap();
            let (_, decoded) = decode(store.start_next().unwrap()).unwrap();
            assert_eq!(decoded.decoded_bytes, 48, "aspect must not expand the pixel allocation");
            assert_eq!(decoded.image.size(0), size(gpui::DevicePixels(2), gpui::DevicePixels(6)));
            assert_eq!(decoded.placement.layout.height, 12.0);
            let pixels = decoded.image.as_bytes(0).unwrap();
            assert_eq!(&pixels[..4], &[0, 0, 255, 255]);
            for pixel in pixels[4..].chunks_exact(4) {
                assert_eq!(pixel, if transparent { &[0, 0, 0, 0] } else { &[24, 10, 8, 255] });
            }
        }
    }

    #[test]
    fn sixel_and_osc_share_encoded_slots_while_kitty_keeps_weak_slots() {
        let mut store = InlineImageStore::default();
        let owner = ImageIdentity::new();
        let palette = Default::default();
        let sixel = sixel_payload(true);
        let png = Arc::new(encoded_png());
        for _ in 0..MAX_QUEUED_IMAGES / 2 {
            store.enqueue(png.clone(), placement(&owner)).unwrap();
            store.enqueue_inline(sixel.clone(), placement(&owner), &palette).unwrap();
        }
        assert_eq!(store.queued_bytes, (png.len() + sixel.len()) * MAX_QUEUED_IMAGES / 2);
        assert!(store.enqueue_inline(sixel, placement(&owner), &palette).is_err());
        assert!(store.enqueue(png, placement(&owner)).is_err());
        let raw = Arc::new(vec![1u8; 8]);
        let raw_owner = ImageIdentity::new();
        store.enqueue_kitty(Arc::downgrade(&raw), 4, placement(&raw_owner)).unwrap();
        assert_eq!(Arc::strong_count(&raw), 1);
        drop(owner);
        let next = store.start_next().unwrap();
        assert!(matches!(next.data, ImageData::Transfer { .. }));
        assert_eq!(store.queued_bytes, 0);
    }

    #[test]
    fn clearing_sixel_during_decode_does_not_resurrect_its_image() {
        let mut store = InlineImageStore::default();
        let owner = ImageIdentity::new();
        store.enqueue_inline(sixel_payload(true), placement(&owner), &Default::default()).unwrap();
        let pending = store.start_next().unwrap();
        drop(owner);
        store.finish(decode(pending)).unwrap();
        assert!(store.frame_images().is_empty());
        assert_eq!(store.decoded_bytes, 0);
        assert!(store.decoding.is_none());
    }
}
