//! Keep native window controls without opting into toolbar-sized outer corners.

use gpui::{Window, point, px};
use objc2::rc::Retained;
use objc2_app_kit::{NSView, NSWindow, NSWindowButton};
use objc2_foundation::NSRect;
use winit::raw_window_handle::{HasWindowHandle, RawWindowHandle};

use super::{CONTROL_EDGE_INSET, TITLE_BAR_HEIGHT};

fn native_window(window: &Window) -> Option<Retained<NSWindow>> {
    let handle = HasWindowHandle::window_handle(window).ok()?;
    let RawWindowHandle::AppKit(handle) = handle.as_raw() else { return None };
    // SAFETY: GPUI owns this live NSView and calls the adapter on the UI thread.
    let view = unsafe { handle.ns_view.cast::<NSView>().as_ref() };
    view.window()
}

pub(super) fn configure(window: &Window) {
    let Some(native) = native_window(window) else { return };
    // Tahoe 会给带工具栏的窗口使用大外圆角；应用按钮由 GPUI 绘制，
    // 无需这个空 NSToolbar。保留普通原生窗口轮廓，不裁剪内部面板冒充修复。
    native.setToolbar(None);
    if let Some(close) = native.standardWindowButton(NSWindowButton::CloseButton) {
        let top = (TITLE_BAR_HEIGHT - close.frame().size.height as f32).max(0.0) / 2.0;
        // GPUI 同时维护标题栏命中、尺寸变化和全屏时的原生按钮位置恢复。
        window.set_traffic_light_position(point(px(CONTROL_EDGE_INSET), px(top)));
    }
}

pub(super) fn layout(window: &Window) -> (f32, f32) {
    if window.is_fullscreen() {
        return (TITLE_BAR_HEIGHT, CONTROL_EDGE_INSET);
    }
    let Some(native) = native_window(window) else { return (TITLE_BAR_HEIGHT, 96.0) };
    let Some(close) = native.standardWindowButton(NSWindowButton::CloseButton) else {
        return (TITLE_BAR_HEIGHT, 96.0);
    };
    let Some(zoom) = native.standardWindowButton(NSWindowButton::ZoomButton) else {
        return (TITLE_BAR_HEIGHT, 96.0);
    };
    let Some(content) = native.contentView() else { return (TITLE_BAR_HEIGHT, 96.0) };
    let close = close.convertRect_toView(close.bounds(), Some(&content));
    let zoom = zoom.convertRect_toView(zoom.bounds(), Some(&content));
    control_layout(close, zoom, content.bounds(), content.isFlipped())
}

fn control_layout(close: NSRect, zoom: NSRect, content: NSRect, flipped: bool) -> (f32, f32) {
    let center = close.origin.y + close.size.height / 2.0;
    let center_from_top = if flipped {
        center - content.origin.y
    } else {
        content.origin.y + content.size.height - center
    };
    (
        2.0 * center_from_top as f32,
        (zoom.origin.x + zoom.size.width - content.origin.x + 16.0) as f32,
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use objc2_foundation::{NSPoint, NSSize};

    #[test]
    fn app_controls_follow_native_centers_and_leave_room_for_the_group() {
        for height in [600.0, 900.0] {
            for (inset, center) in [(19.0, 26.0), (12.0, 20.0), (12.0, 24.0)] {
                for flipped in [false, true] {
                    let content = NSRect::new(NSPoint::new(5.0, 3.0), NSSize::new(900.0, height));
                    let y = 3.0 + if flipped { center - 7.0 } else { height - center - 7.0 };
                    let close = NSRect::new(NSPoint::new(5.0 + inset, y), NSSize::new(14.0, 14.0));
                    let zoom = NSRect::new(NSPoint::new(5.0 + inset + 46.0, y), close.size);
                    let (bar_height, left_padding) = control_layout(close, zoom, content, flipped);
                    assert_eq!(bar_height / 2.0, center as f32);
                    assert_eq!(left_padding, (inset + 46.0 + 14.0 + 16.0) as f32);
                }
            }
        }
    }
}
