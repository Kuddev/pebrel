//! Unix 保留既有快速终端，Windows 状态岛不进入其他平台的窗口集合。

#[path = "quick_window_unix.rs"]
mod quick_window;
pub(in crate::gpui_shell::workspace) use quick_window::{
    observe_window_bounds, quick_terminal_bounds_changed, quick_terminal_hidden,
    toggle_quick_terminal_window,
};

pub(super) fn initialize(_: &mut gpui::App) {}

pub(super) fn tick(_: &mut gpui::App) {}
