//! Workspace keyboard actions and their tab/focus transitions.

use gpui::{Context, Focusable as _, Window};
use gpui_component::{Root, WindowExt as _};

use super::{NebulaWorkspace, WorkspaceTab};

/// 标签左移/右移的落点。**不环绕**：首个标签再左移、末个再右移都是 no-op。
/// 环绕在这里是有害的——用户按住键连点想把标签推到最左，环绕会让它突然
/// 跳到最右端，而标签栏此时正好滚在另一头，人就找不着自己的标签了。
pub(super) fn move_target(active: usize, len: usize, right: bool) -> Option<usize> {
    if len < 2 || active >= len {
        return None;
    }
    if right { (active + 1 < len).then(|| active + 1) } else { active.checked_sub(1) }
}

impl NebulaWorkspace {
    pub(super) fn focus_active(&self, window: &mut Window, cx: &mut Context<Self>) {
        let focus = if self.settings_open {
            let Some((view, _)) = &self.settings_surface else { return };
            view.read(cx).focus_handle(cx)
        } else {
            match self.tabs.get(self.active) {
                Some(tab @ WorkspaceTab::Terminal { .. }) => match tab.focused_view() {
                    Some(view) => view.read(cx).focus_handle(cx),
                    None => return,
                },
                Some(WorkspaceTab::Sleeping(saved)) => saved.focus.clone(),
                Some(WorkspaceTab::Settings { view, .. }) => view.read(cx).focus_handle(cx),
                Some(WorkspaceTab::Document { view, .. }) => view.read(cx).focus_handle(cx),
                Some(WorkspaceTab::Code { view, .. }) => view.read(cx).focus_handle(cx),
                Some(WorkspaceTab::Image { view }) => view.read(cx).focus_handle(cx),
                None => return,
            }
        };
        window.defer(cx, move |window, cx| {
            // A background tab can exit after a modal takes keyboard focus.
            if window.root::<Root>().flatten().is_some() && window.has_active_dialog(cx) {
                return;
            }
            window.focus(&focus, cx);
        });
    }

    pub(super) fn activate_tab(&mut self, ix: usize, window: &mut Window, cx: &mut Context<Self>) {
        if ix >= self.tabs.len() {
            return;
        }
        self.select_tab_without_waking(ix, window, cx);
        self.wake_tab(ix, window, cx);
    }

    pub(super) fn select_tab_without_waking(
        &mut self,
        ix: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.leave_settings(window, cx);
        if ix < self.tabs.len() && ix != self.active {
            self.cancel_pane_drag(cx);
            self.clear_reader_focus(cx);
            self.active = ix;
            if let Some(meta) = self.tab_meta.get_mut(ix) {
                meta.has_bell = false;
            }
            self.reveal_active_tab(cx);
            if let Some(WorkspaceTab::Terminal { panes, .. }) = self.tabs.get(ix) {
                for pane in panes {
                    pane.view.update(cx, |view, cx| view.release_staggered_startup_command(cx));
                }
            }
            self.focus_active(window, cx);
            self.sync_side_panel_to_active(true, cx);
            cx.notify();
        }
    }

    pub(super) fn select_tab(
        &mut self,
        action: &super::keyboard_bindings::SelectTab,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        // Validate before activate_tab, which also leaves Settings. Missing
        // numbered tabs must not change the active page or its focus.
        let top = self.tabs_position == pebrel_settings::TabsPositionName::Top;
        let count = if top { self.top_tab_count() } else { self.tabs.len() };
        let Some(index) = action.index_for(count) else { return };
        if top {
            self.activate_top_tab(index, window, cx);
        } else {
            self.activate_tab(index, window, cx);
        }
        // Selecting the current tab still returns focus from a side panel.
        self.focus_active(window, cx);
    }

    pub(super) fn select_adjacent_tab(
        &mut self,
        next: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.tabs_position == pebrel_settings::TabsPositionName::Top {
            let len = self.top_tab_count();
            if len == 0 {
                return;
            }
            let current = if self.settings_open { self.tabs.len() } else { self.active };
            let next = if next { (current + 1) % len } else { (current + len - 1) % len };
            self.activate_top_tab(next, window, cx);
            self.focus_active(window, cx);
            return;
        }
        let len = self.tabs.len();
        if len == 0 {
            return;
        }
        let ix = if self.settings_open {
            if next { 0 } else { len - 1 }
        } else if next {
            (self.active + 1) % len
        } else {
            (self.active + len - 1) % len
        };
        self.activate_tab(ix, window, cx);
    }

    /// Ctrl+Shift+PageUp/PageDown（WT 的 `moveTab forward/backward`）：把活动
    /// 标签在序列里挪一格。复用拖拽提交用的 [`Self::move_tab`]，两条路径共享
    /// 同一份下标搬运与 active 修正，不会各自解释一套。
    pub(super) fn move_active_tab(
        &mut self,
        right: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.settings_open {
            return;
        }
        let Some(to) = move_target(self.active, self.tabs.len(), right) else { return };
        let from = self.active;
        if self.tabs_position == pebrel_settings::TabsPositionName::Sidebar {
            self.sidebar_tab_layout.order = super::sidebar_groups::SidebarTabOrder::Manual;
        }
        self.move_tab(from, to, window, cx);
        // 顶栏模式下标签可能刚被挪出可视窗口；侧栏模式同样按整行窗口对齐。
        self.reveal_active_tab(cx);
        cx.notify();
    }

    /// 设置步进同源：逻辑 px ±1，钳 4–64；`delta == 0` 回到 toml 基准字号。
    pub(super) fn bump_font_size(&mut self, delta: f32, cx: &mut Context<Self>) {
        let settings = cx.try_global::<crate::gpui_shell::config::Settings>();
        let current = settings.map(|s| s.font_size_px).unwrap_or(15.0);
        let next = if delta == 0.0 {
            settings.map(|s| s.base_font_size_px).unwrap_or(15.0)
        } else {
            (current.round() + delta).clamp(4.0, 64.0)
        };
        if (next - current).abs() < f32::EPSILON {
            return;
        }
        if let Err(err) = pebrel_settings::persist_keys(&[("font_size", format!("{next:.2}"))]) {
            crate::gpui_shell::try_write_stderr(format_args!(
                "[nebula:gpui] failed to persist font size: {err}"
            ));
            return;
        }
        self.apply_runtime_settings(cx);
    }

    pub(super) fn copy_focused_terminal(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        self.tabs
            .get(self.active)
            .and_then(WorkspaceTab::focused_view)
            .is_some_and(|view| view.update(cx, |view, cx| view.copy_selection(true, window, cx)))
    }

    pub(super) fn paste_focused_terminal(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(view) = self.tabs.get(self.active).and_then(WorkspaceTab::focused_view) {
            view.update(cx, |view, cx| view.paste(window, cx));
        }
    }

    /// 清空焦点终端。清屏由焦点 pane 的视图执行（提示符状态随附的 ^L
    /// 也只写该 pane 的 PTY）；它不是用户输入事件，与复制/粘贴一样不走
    /// 广播扇出。
    pub(super) fn clear_focused_terminal(&mut self, cx: &mut Context<Self>) {
        if let Some(view) = self.tabs.get(self.active).and_then(WorkspaceTab::focused_view) {
            view.update(cx, |view, cx| view.clear_screen(cx));
        }
    }
}
