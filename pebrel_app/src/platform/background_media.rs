//! 非 UI 的解码器和拥有线程；播放时钟、可见性和 GPUI entity 留在调用方。
#[cfg(feature = "gif-background")]
mod gif_decoder;
mod video;
pub(crate) use video::{Cursor, Frame};

/// Linux and macOS draw decoded GIFs in their regular image atlas. Windows
/// owns per-window DirectX streaming textures for both Media Foundation and GIF.
pub(crate) const STREAM_TEXTURES: bool = cfg!(windows);

pub(crate) fn decodes(kind: pebrel_settings::BackgroundMediaKind) -> bool {
    use pebrel_settings::BackgroundMediaKind;
    match kind {
        BackgroundMediaKind::Image => false,
        BackgroundMediaKind::Video => cfg!(windows),
        BackgroundMediaKind::Gif => cfg!(feature = "gif-background"),
    }
}
