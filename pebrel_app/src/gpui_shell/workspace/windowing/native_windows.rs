//! Windows 辅助窗口共用平台入口，各自保留快速终端和状态岛的所有权。

#[path = "quick_window.rs"]
mod quick_window;
pub(in crate::gpui_shell::workspace) use quick_window::{
    observe_window_bounds, quick_terminal_bounds_changed, quick_terminal_hidden,
    toggle_quick_terminal_window,
};

#[path = "status_island/windows.rs"]
mod status_island;

pub(super) fn initialize(cx: &mut gpui::App) {
    status_island::initialize(cx);
}

pub(super) fn tick(cx: &mut gpui::App) {
    status_island::sync(cx);
}
