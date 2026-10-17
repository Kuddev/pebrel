//! Native window decoration belongs to the platform boundary. Workspace code
//! supplies ordinary GPUI options and uses optional geometry without depending
//! on AppKit types or duplicating platform detection.

use gpui::{Window, WindowOptions};

pub(crate) const TITLE_BAR_HEIGHT: f32 = 48.0;
pub(crate) const CONTROL_EDGE_INSET: f32 = 12.0;

#[cfg(target_os = "macos")]
mod macos;

pub(crate) fn configure_options(options: WindowOptions) -> WindowOptions {
    #[cfg(target_os = "macos")]
    {
        let mut options = options;
        if let Some(titlebar) = options.titlebar.as_mut() {
            // 先保留原生按钮尺寸，开窗后再按共享标题栏高度定位；
            // 不继承组件默认的 9px 偏移，也不挂空工具栏撑大外圆角。
            titlebar.traffic_light_position = None;
        }
        options.app_owns_titlebar_drag = true;
        options
    }
    #[cfg(not(target_os = "macos"))]
    {
        options
    }
}

pub(crate) fn configure(_window: &Window) {
    #[cfg(target_os = "macos")]
    macos::configure(_window);
}

/// Height and left inset when native controls determine the titlebar geometry.
pub(crate) fn layout(_window: &Window) -> Option<(f32, f32)> {
    #[cfg(target_os = "macos")]
    {
        Some(macos::layout(_window))
    }
    #[cfg(not(target_os = "macos"))]
    {
        None
    }
}
