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
        BackgroundMediaKind::Video => cfg!(any(windows, target_os = "linux")),
        BackgroundMediaKind::Gif => cfg!(feature = "gif-background"),
    }
}

#[derive(Debug)]
pub(crate) struct MissingVideoCodec;

impl std::fmt::Display for MissingVideoCodec {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Linux video requires GStreamer's base, good and libav plugins")
    }
}

impl std::error::Error for MissingVideoCodec {}

#[derive(Debug)]
pub(crate) enum VideoAdmissionError {
    FileSize,
    Resolution,
    Format,
    FrameRate,
}

impl std::fmt::Display for VideoAdmissionError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Self::FileSize => "video file exceeds 32 MiB",
            Self::Resolution => "video source dimensions exceed 1920x1080",
            Self::Format => "video source must use H.264",
            Self::FrameRate => "video source frame rate must be positive and at most 60 fps",
        })
    }
}

impl std::error::Error for VideoAdmissionError {}
