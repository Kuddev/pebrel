//! 复用进程级巡检，不增加终端状态机或独立的进程轮询。

#[cfg(windows)]
mod windows;

pub(super) fn initialize(cx: &mut gpui::App) {
    #[cfg(windows)]
    windows::initialize(cx);
    #[cfg(not(windows))]
    let _ = cx;
}

pub(super) fn tick(cx: &mut gpui::App) {
    super::autosave_tick(cx);
    // Session 保存失败不应停止 CLI 状态的投影。
    #[cfg(windows)]
    windows::sync(cx);
}
