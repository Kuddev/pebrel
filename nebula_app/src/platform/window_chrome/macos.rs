//! Keep the standard window controls in AppKit's native toolbar hierarchy.

use super::TitleBarLayout;
use gpui::Window;
use objc2::{MainThreadOnly, define_class, msg_send, rc::Retained, sel};
use objc2_app_kit::{
    NSToolbar, NSView, NSWindow, NSWindowButton, NSWindowDidEnterFullScreenNotification,
    NSWindowDidExitFullScreenNotification, NSWindowDidResizeNotification, NSWindowStyleMask,
    NSWindowToolbarStyle,
};
use objc2_foundation::{NSNotification, NSNotificationCenter, NSObject, NSRect, ns_string};
use winit::raw_window_handle::{HasWindowHandle, RawWindowHandle};

#[cfg(feature = "gpui-test-support")]
#[path = "macos/native_tests.rs"]
pub(super) mod native_tests;

fn native_window(window: &Window) -> Option<Retained<NSWindow>> {
    let handle = HasWindowHandle::window_handle(window).ok()?;
    let RawWindowHandle::AppKit(handle) = handle.as_raw() else { return None };
    // SAFETY: GPUI owns this live NSView and calls the adapter on the UI thread.
    let view = unsafe { handle.ns_view.cast::<NSView>().as_ref() };
    view.window()
}

define_class!(
    #[unsafe(super(NSToolbar, NSObject))]
    #[thread_kind = MainThreadOnly]
    struct PebrelWindowControlsToolbar;

    impl PebrelWindowControlsToolbar {
        #[unsafe(method(pebrelWindowGeometryChanged:))]
        fn window_geometry_changed(&self, notification: &NSNotification) {
            if let Some(window) = notification.object().and_then(|object| object.downcast::<NSWindow>().ok()) {
                sync_toolbar(self, &window);
            }
        }
    }
);

fn sync_toolbar(toolbar: &NSToolbar, window: &NSWindow) {
    let fullscreen = window.styleMask().contains(NSWindowStyleMask::FullScreen);
    if toolbar.isVisible() == fullscreen {
        toolbar.setVisible(!fullscreen);
    }
    if fullscreen && !window.titlebarAppearsTransparent() {
        window.setTitlebarAppearsTransparent(true);
    }
}

pub(super) fn configure(window: &Window) {
    let Some(native) = native_window(window) else { return };
    // SAFETY: initWithIdentifier: is NSToolbar's designated initializer and
    // PebrelWindowControlsToolbar adds no instance state or initializer.
    let toolbar: Retained<PebrelWindowControlsToolbar> = unsafe {
        msg_send![PebrelWindowControlsToolbar::alloc(native.mtm()), initWithIdentifier: ns_string!("pebrel-window-controls")]
    };
    native.setToolbarStyle(NSWindowToolbarStyle::UnifiedCompact);
    native.setToolbar(Some(&toolbar));

    // AppKit retains the toolbar for this window. Selector observers are weak
    // (macOS 10.11+); the observer is not kept alive after the window closes.
    let center = NSNotificationCenter::defaultCenter();
    // The native frame may already be fullscreen while AppKit is still waiting
    // to finish the transition. Reconcile the actual mask when the frame changes.
    for name in unsafe {
        [
            NSWindowDidResizeNotification,
            NSWindowDidEnterFullScreenNotification,
            NSWindowDidExitFullScreenNotification,
        ]
    } {
        // SAFETY: the selector accepts the notification of this main-thread window.
        unsafe {
            center.addObserver_selector_name_object(
                &toolbar,
                sel!(pebrelWindowGeometryChanged:),
                Some(name),
                Some(&native),
            );
        }
    }
    sync_toolbar(&toolbar, &native);
}

pub(super) fn layout(window: &Window) -> TitleBarLayout {
    const WINDOWED_FALLBACK: TitleBarLayout =
        TitleBarLayout { height: 52.0, left_inset: 96.0, native_controls_visible: true };
    if window.is_fullscreen() {
        return TitleBarLayout { height: 52.0, left_inset: 8.0, native_controls_visible: false };
    }
    let Some(native) = native_window(window) else { return WINDOWED_FALLBACK };
    let Some(close) = native.standardWindowButton(NSWindowButton::CloseButton) else {
        return WINDOWED_FALLBACK;
    };
    let Some(zoom) = native.standardWindowButton(NSWindowButton::ZoomButton) else {
        return WINDOWED_FALLBACK;
    };
    let Some(content) = native.contentView() else { return WINDOWED_FALLBACK };
    let close = close.convertRect_toView(close.bounds(), Some(&content));
    let zoom = zoom.convertRect_toView(zoom.bounds(), Some(&content));
    control_layout(close, zoom, content.bounds(), content.isFlipped())
}

fn control_layout(close: NSRect, zoom: NSRect, content: NSRect, flipped: bool) -> TitleBarLayout {
    let center = close.origin.y + close.size.height / 2.0;
    let center_from_top = if flipped {
        center - content.origin.y
    } else {
        content.origin.y + content.size.height - center
    };
    TitleBarLayout {
        height: 2.0 * center_from_top as f32,
        left_inset: (zoom.origin.x + zoom.size.width - content.origin.x + 16.0) as f32,
        native_controls_visible: true,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use objc2_foundation::{NSPoint, NSSize};

    #[test]
    fn app_controls_follow_native_centers_and_leave_room_for_the_group() {
        for height in [600.0, 900.0] {
            for (inset, center) in [(19.0, 26.0), (12.0, 20.0)] {
                for flipped in [false, true] {
                    let content = NSRect::new(NSPoint::new(5.0, 3.0), NSSize::new(900.0, height));
                    let y = 3.0 + if flipped { center - 7.0 } else { height - center - 7.0 };
                    let close = NSRect::new(NSPoint::new(5.0 + inset, y), NSSize::new(14.0, 14.0));
                    let zoom = NSRect::new(NSPoint::new(5.0 + inset + 46.0, y), close.size);
                    let layout = control_layout(close, zoom, content, flipped);
                    assert_eq!(layout.height / 2.0, center as f32);
                    assert_eq!(layout.left_inset, (inset + 46.0 + 14.0 + 16.0) as f32);
                    assert!(layout.native_controls_visible);
                }
            }
        }
    }
}
