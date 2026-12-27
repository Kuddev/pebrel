use gpui::{App, AppContext as _, Context, Entity, Focusable as _, Window};
use pebrel_settings::TabsPositionName;

use crate::gpui_shell::prelude::IconName;

use super::{
    NebulaWorkspace, SettingsPane, SettingsPaneEvent, SidebarActivity, TabPresentation,
    tab_reveal_instant,
};

#[cfg(all(test, feature = "gpui-test-support"))]
mod ui_tests;

fn sidebar_state(
    settings_open: bool,
    position: TabsPositionName,
    collapsed: bool,
    restore: Option<bool>,
) -> (bool, Option<bool>) {
    if settings_open && super::settings_should_fold_sidebar(position) {
        (true, Some(restore.unwrap_or(collapsed)))
    } else {
        (restore.unwrap_or(collapsed), None)
    }
}

impl NebulaWorkspace {
    /// 热应用设置页变更，并把 SSH 连接请求转为新标签。
    pub(super) fn on_settings_event(
        &mut self,
        _: &Entity<SettingsPane>,
        event: &SettingsPaneEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match event {
            SettingsPaneEvent::Close => self.close_settings(window, cx),
            SettingsPaneEvent::WallpaperPreview => cx.notify(),
            SettingsPaneEvent::Changed | SettingsPaneEvent::BackupRestored => {
                crate::prompt_suggestions::service::invalidate_config();
                self.apply_runtime_settings(cx);
                // 键位编辑器可能改了 keybind= 表：注入/撤销随之热更新。
                self.apply_custom_keybinds(cx);
                if matches!(event, SettingsPaneEvent::BackupRestored) && self.command_manager_open {
                    self.refresh_command_manager(window, cx);
                }
            },
            SettingsPaneEvent::TerminalProfilesChanged => self.refresh_shell_if_open(window, cx),
            SettingsPaneEvent::LaunchSsh(host) => {
                self.add_ssh_terminal(host.clone(), window, cx);
            },
            SettingsPaneEvent::InstallAgent(agent) => {
                if let Some((launch, command)) = crate::ai_providers::install::launch(*agent) {
                    // 显式本机 shell，绝不沿用焦点 pane 的 SSH/WSL 身份执行安装。
                    self.add_terminal_with(
                        launch,
                        crate::platform::dirs::home_dir(),
                        Some(command),
                        window,
                        cx,
                    );
                }
            },
        }
    }

    /// Open Settings as a window-level page while preserving the active tab.
    /// Side-tab mode folds its real left rail; top-tab mode has no such rail,
    /// so touching `sidebar_collapsed` there would only create hidden state.
    pub(super) fn open_settings(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.settings_open {
            if let Some((view, _)) = self.settings_surface.as_ref() {
                let focus = view.read(cx).focus_handle(cx);
                window.defer(cx, move |window, cx| window.focus(&focus, cx));
            }
            return;
        }

        if self.settings_surface.is_none() {
            let view = cx.new(|cx| SettingsPane::new(window, cx));
            let subscription = cx.subscribe_in(&view, window, Self::on_settings_event);
            self.settings_surface = Some((view, subscription));
        }

        self.settings_tab_open = true;
        self.settings_open = true;
        self.sync_settings_layout(tab_reveal_instant(cx));

        self.settings_restore_side_panel_open = self.side_panel.open;
        if self.side_panel.open {
            self.side_panel.toggle(self.side_panel.view);
            self.side_panel_anim_armed = !tab_reveal_instant(cx);
            self.file_tree_menu = None;
        }

        if let Some((view, _)) = self.settings_surface.as_ref() {
            view.update(cx, |view, cx| {
                view.refresh_provider_installations(cx);
                view.refresh_detected_ssh_icons(cx);
            });
            let focus = view.read(cx).focus_handle(cx);
            window.defer(cx, move |window, cx| window.focus(&focus, cx));
        }
        cx.notify();
    }

    pub(super) fn close_settings(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.settings_tab_open {
            return;
        }
        self.settings_tab_open = false;
        self.leave_settings(window, cx);
        self.reveal_active_tab(cx);
        cx.notify();
        if self.tabs.is_empty() {
            self.close_empty_workspace(window, cx);
        }
    }

    pub(super) fn toggle_settings(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.settings_open {
            self.close_settings(window, cx);
        } else {
            self.open_settings(window, cx);
        }
    }

    /// `sidebar_slide_instant`: with the slide animation off, the main sidebar
    /// still folds for the settings page — it just snaps instead of sliding.
    pub(super) fn sync_settings_layout(&mut self, sidebar_slide_instant: bool) {
        // 折叠状态未变化时也要清除旧动画，设置热切换才会立即生效。
        if sidebar_slide_instant {
            self.sidebar_fold_armed = false;
        }
        let (collapsed, restore) = sidebar_state(
            self.settings_open,
            self.tabs_position,
            self.sidebar_collapsed,
            self.settings_restore_sidebar_collapsed,
        );
        self.settings_restore_sidebar_collapsed = restore;
        if self.sidebar_collapsed != collapsed {
            self.sidebar_collapsed = collapsed;
            self.sidebar_fold_armed = !sidebar_slide_instant;
        }
        if self.settings_open && self.tabs_position == TabsPositionName::Top {
            self.top_tabs_scroll.scroll_to_item(self.tabs.len());
        }
    }

    pub(super) fn leave_settings(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.settings_open {
            return;
        }
        self.settings_open = false;
        if let Some((view, _)) = &self.settings_surface {
            view.update(cx, |pane, cx| pane.set_wallpaper_peek(false, cx));
        }
        self.sync_settings_layout(tab_reveal_instant(cx));
        let restore_panel = std::mem::take(&mut self.settings_restore_side_panel_open);
        if restore_panel && !self.side_panel.open {
            self.toggle_side_panel(self.side_panel.view, cx);
        }
        self.focus_active(window, cx);
        cx.notify();
    }

    pub(super) fn top_tab_count(&self) -> usize {
        self.tabs.len() + usize::from(self.settings_tab_open)
    }

    pub(super) fn top_tab_presentation(
        &self,
        index: usize,
        cx: &App,
        dark: bool,
    ) -> TabPresentation {
        if index < self.tabs.len() {
            return self.tab_presentation(index, cx, dark);
        }
        TabPresentation {
            title: crate::gpui_shell::config::ui_language(cx)
                .text(crate::i18n::Message::CommonSettings)
                .into(),
            tooltip: None,
            activity: SidebarActivity::Idle,
            icon: super::tab_presentation::TabIcon::Symbol(IconName::Settings),
            shell_tag: None,
            color: None,
            renaming: None,
            pane_count: 0,
            local_administrator: false,
        }
    }

    pub(super) fn activate_top_tab(
        &mut self,
        index: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.settings_tab_open && index == self.tabs.len() {
            self.open_settings(window, cx);
        } else {
            self.activate_tab(index, window, cx);
        }
    }

    /// The settings navigation item is not a persistent workspace tab. Its
    /// control must never become a terminal close target at the same index.
    pub(super) fn tab_control_id(&self, index: usize) -> Option<&str> {
        if self.settings_tab_open && index == self.tabs.len() {
            Some("settings-navigation")
        } else {
            self.tab_meta.get(index).map(|meta| meta.runtime_id.0.as_str())
        }
    }

    pub(super) fn close_presented_tab(
        &mut self,
        index: usize,
        identity: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        // A queued listener may still refer to the previous frame. Only
        // close if both the displayed slot and its owner are unchanged.
        if self.tab_control_id(index) != Some(identity) {
            return;
        }
        if self.settings_tab_open && index == self.tabs.len() {
            self.close_settings(window, cx);
        } else {
            self.request_close_tab(index, window, cx);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sidebar_top_sidebar_round_trip_preserves_exclusive_settings() {
        let mut state = sidebar_state(true, TabsPositionName::Sidebar, false, None);
        assert_eq!(state, (true, Some(false)));
        state = sidebar_state(true, TabsPositionName::Top, state.0, state.1);
        assert_eq!(state, (false, None));
        state = sidebar_state(true, TabsPositionName::Sidebar, state.0, state.1);
        assert_eq!(state, (true, Some(false)));
        assert_eq!(
            sidebar_state(false, TabsPositionName::Sidebar, state.0, state.1),
            (false, None)
        );
    }

    #[test]
    fn settings_opened_in_top_mode_fold_the_sidebar_after_switching() {
        let state = sidebar_state(true, TabsPositionName::Top, false, None);
        assert_eq!(state, (false, None));
        assert_eq!(
            sidebar_state(true, TabsPositionName::Sidebar, state.0, state.1),
            (true, Some(false))
        );
    }

    #[test]
    fn initially_collapsed_sidebar_stays_collapsed_after_repeated_switches() {
        let mut state = (true, None);
        for _ in 0..3 {
            state = sidebar_state(true, TabsPositionName::Sidebar, state.0, state.1);
            state = sidebar_state(true, TabsPositionName::Top, state.0, state.1);
        }
        assert_eq!(sidebar_state(false, TabsPositionName::Sidebar, state.0, state.1), (true, None));
    }
}
