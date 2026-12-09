//! 设置页导航的呈现与独立滚动视口。
use super::*;

impl SettingsPane {
    pub(super) fn render_nav(
        &self,
        background: Hsla,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> gpui::AnyElement {
        use gpui::IntoElement as _;
        let language = crate::gpui_shell::config::ui_language(cx);
        let theme = cx.theme();
        let muted = theme.muted_foreground;
        // 选中底直接取 workspace 侧栏那一枚 token。两处都是"当前在哪"的
        // 指示，中间只隔着一条 hairline，用两种蓝会读成两套系统。
        let active_bg = theme.sidebar_accent;
        let active_fg = theme.sidebar_accent_foreground;
        let active_icon = theme.primary;
        let foreground = theme.foreground;
        let hover_bg = crate::gpui_shell::theme::settings_hover_bg(cx, false);
        let glass = crate::gpui_shell::theme::selection_glass(cx);
        // 返回入口和分类共用紧凑菜单尺寸；字号与搜索框一致，不继承终端配置字号。
        let nav = v_flex()
            .group("settings-sidebar")
            .debug_selector(|| "settings-sidebar".to_owned())
            .w(px(SETTINGS_NAV_WIDTH))
            .h_full()
            .min_h_0()
            .flex_shrink_0()
            .bg(background)
            .px_2()
            .pt(px(12.0))
            .pb(px(8.0))
            .gap(px(2.0))
            .text_sm()
            .line_height(px(20.0))
            .opacity(if self.wallpaper_peeking() { 0.16 } else { 1.0 })
            .child(
                div()
                    .id("settings-back")
                    .debug_selector(|| "settings-back".into())
                    .mx_1()
                    .mb(px(10.0))
                    .h(px(SETTINGS_NAV_ROW_HEIGHT))
                    .px(px(10.0))
                    .flex()
                    .items_center()
                    .gap(px(8.0))
                    .rounded_md()
                    .cursor_pointer()
                    .text_color(muted)
                    .hover(move |item| item.bg(hover_bg).text_color(foreground))
                    .on_click(cx.listener(|_, _, _, cx| cx.emit(SettingsPaneEvent::Close)))
                    .child(Icon::new(IconName::ArrowLeft).size(px(SETTINGS_NAV_ICON_SIZE)))
                    .child(language.pick("返回工作区", "Back to workspace")),
            )
            .child(self.render_nav_search(window, cx));
        let searching = !self.settings_search_input.read(cx).value().trim().is_empty();
        let mut items = v_flex().w_full().gap(px(2.0));
        let mut previous_group = None;
        for ix in self.matching_settings_sections(cx) {
            let group = NAV_GROUPS.iter().position(|(_, sections)| sections.contains(&ix));
            if !searching && previous_group.is_some() && previous_group != group {
                items = items.child(div().h(px(10.0)).flex_shrink_0());
            }
            previous_group = group;
            if ix == 1 && !searching {
                items = items.child(self.appearance_navigation(glass, cx));
                continue;
            }
            let active = ix == self.active_section;
            items = items.child(
                div()
                    .id(("settings-nav", ix))
                    .debug_selector(move || format!("settings-nav-{ix}"))
                    .px(px(10.0))
                    .ml_1()
                    .mr_1()
                    .h(px(SETTINGS_NAV_ROW_HEIGHT))
                    .flex()
                    .items_center()
                    .gap(px(10.0))
                    .rounded_md()
                    .cursor_pointer()
                    // 选中态同时改变底色、墨色和字重，余光扫过也能确认当前位置。
                    .font_weight(if active {
                        gpui::FontWeight::MEDIUM
                    } else {
                        gpui::FontWeight::NORMAL
                    })
                    .when_some(glass, |item, glass| {
                        if active { glass.apply(item) } else { glass.reserve(item) }
                    })
                    .when(active, |item| {
                        item.text_color(active_fg).when(glass.is_none(), |item| item.bg(active_bg))
                    })
                    .when(!active, |item| item.text_color(muted).hover(|s| s.bg(hover_bg)))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.active_section = ix;
                        this.about_sponsor_open = false;
                        cx.notify();
                    }))
                    .child(
                        Icon::default()
                            .path(section_icon(ix))
                            .size(px(SETTINGS_NAV_ICON_SIZE))
                            .flex_shrink_0()
                            .text_color(if active { active_icon } else { muted }),
                    )
                    .child(section_label(ix, language)),
            );
        }
        nav.child(
            div().relative().flex_1().min_h_0()
                .child(div().id("settings-nav-scroll").size_full().overflow_y_scroll()
                    .track_scroll(&self.nav_scroll).child(items.flex_none()))
                .child(self.render_settings_scrollbar(scrollbar::Region::Navigation, -8.0, cx))
        )
            .child(
                Button::new("settings-restore-defaults")
                    .debug_selector(|| "settings-restore-defaults".into())
                    .icon(IconName::Undo2)
                    .label(language.pick("恢复默认设置", "Restore defaults"))
                    .ghost()
                    .small()
                    .w_full()
                    .h(px(SETTINGS_NAV_ROW_HEIGHT))
                    .justify_start()
                    .px_3()
                    .text_color(muted)
                    .tooltip(language.pick("恢复设置与快捷键；保留 SSH 主机、凭据和历史，并备份原设置。", "Restores settings and shortcuts. Keeps SSH hosts, credentials and history, and backs up current settings."))
                    .on_click(cx.listener(|this, _, window, cx| this.confirm_reset_all_settings(window, cx))),
            )
            .into_any_element()
    }
}
