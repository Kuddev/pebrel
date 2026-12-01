//! Windows 流式纹理与原生下衬视图共享壁纸合同；系统 API 选择归平台层。
#[cfg(all(windows, feature = "video-background"))]
#[path = "animated/native.rs"]
mod implementation;
#[cfg(not(all(windows, feature = "video-background")))]
#[path = "animated/av_player.rs"]
mod implementation;
pub(super) use implementation::{
    Animated, reload_shader, shader_available, shader_ready, underlay_ready,
};
#[cfg(not(feature = "video-background"))]
pub(super) use implementation::{
    configure, media_available, media_ready, paint, reload_media, source_failed, video_available,
};

#[cfg(feature = "video-background")]
#[path = "animated/scene.rs"]
mod scene;
#[cfg(feature = "video-background")]
pub(super) use scene::{
    Sources, configure, media_available, media_ready, paint, reload_media, source_failed,
    video_available,
};
