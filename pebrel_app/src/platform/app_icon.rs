//! Dock 图标由 AppKit 管理，设置预览与托盘刷新不会自动更换它。
use pebrel_settings::AppIconName;

#[cfg(target_os = "macos")]
pub(crate) fn apply(variant: AppIconName) {
    use image::ImageEncoder as _;
    use objc2::{AllocAnyThread as _, MainThreadMarker};
    use objc2_app_kit::{NSApplication, NSImage};
    use objc2_foundation::NSData;
    let Some(main_thread) = MainThreadMarker::new() else { return };
    let Some(pixels) = crate::app_icon::rgba(variant, 440) else { return };
    // 与打包图标使用相同的透明留白，避免 Dock 中比邻近应用明显偏大。
    let mut canvas = image::RgbaImage::new(512, 512);
    image::imageops::overlay(&mut canvas, &pixels, 36, 36);
    let mut png = Vec::new();
    if image::codecs::png::PngEncoder::new(&mut png)
        .write_image(canvas.as_raw(), 512, 512, image::ExtendedColorType::Rgba8)
        .is_err()
    {
        return;
    }
    let data = NSData::with_bytes(&png);
    let Some(icon) = NSImage::initWithData(NSImage::alloc(), &data) else { return };
    // AppKit 保留图像；调用发生在 GPUI 主线程且显式传入有效 NSImage。
    unsafe {
        NSApplication::sharedApplication(main_thread).setApplicationIconImage(Some(&icon));
    }
}

#[cfg(not(target_os = "macos"))]
pub(crate) fn apply(_: AppIconName) {}
