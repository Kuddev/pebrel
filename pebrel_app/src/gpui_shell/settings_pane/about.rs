use super::*;

impl SettingsPane {
    pub(super) fn about_action_row(
        id: &'static str,
        icon: IconName,
        title: &'static str,
        url: String,
        cx: &Context<Self>,
    ) -> gpui::AnyElement {
        Self::about_row(id, icon, title, IconName::ExternalLink, cx)
            .on_click(move |_, _, cx| cx.open_url(&url))
            .into_any_element()
    }

    /// 与外链行同一条骨架，尾标是「进入页面」而不是「离开应用」。
    pub(super) fn about_page_row(
        id: &'static str,
        icon: IconName,
        title: &'static str,
        on_click: impl Fn(&gpui::ClickEvent, &mut Window, &mut App) + 'static,
        cx: &Context<Self>,
    ) -> gpui::AnyElement {
        Self::about_row(id, icon, title, IconName::ChevronRight, cx)
            .on_click(on_click)
            .into_any_element()
    }

    fn about_row(
        id: &'static str,
        icon: IconName,
        title: &'static str,
        trailing: IconName,
        cx: &Context<Self>,
    ) -> gpui::Stateful<gpui::Div> {
        let muted = cx.theme().muted_foreground;
        let hover = cx.theme().list_hover;
        h_flex()
            .id(id)
            .w_full()
            .h(px(48.0))
            .flex_shrink_0()
            .px_3()
            .gap_3()
            .items_center()
            .rounded_md()
            .cursor_pointer()
            .hover(move |row| row.bg(hover))
            .child(Icon::new(icon).small().text_color(muted))
            .child(div().flex_1().min_w_0().child(title))
            .child(Icon::new(trailing).xsmall().text_color(muted))
    }

    pub(super) fn about_value_row(
        label: &'static str,
        value: impl IntoElement,
        cx: &Context<Self>,
    ) -> gpui::Div {
        h_flex()
            .w_full()
            .h(px(48.0))
            .flex_shrink_0()
            .items_center()
            .justify_between()
            .gap_4()
            .child(div().flex_1().min_w_0().text_color(cx.theme().foreground).child(label))
            .child(value)
    }

    pub(super) fn invalidate_update_source(&mut self) {
        self.about_update_seq = self.about_update_seq.wrapping_add(1);
        crate::update_check::invalidate_release_source();
        self.about_update = AboutUpdateState::Idle;
        self.about_last_checked = None;
        if let Some(asset) = crate::update_download::cached_asset() {
            crate::update_download::cancel(&asset);
        }
    }

    fn save_update_release_source(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let language = crate::gpui_shell::config::ui_language(cx);
        let raw = self.update_release_input.read(cx).value();
        match crate::update_check::normalize_setting(&raw) {
            Some(value) => {
                self.update_release_input
                    .update(cx, |input, cx| input.set_value(value.clone(), window, cx));
                if value != self.runtime.update_release_url {
                    self.persist(&[("update_release_url", value)], cx);
                    self.invalidate_update_source();
                } else {
                    self.about_update = AboutUpdateState::Idle;
                    self.about_last_checked = None;
                }
            },
            None => crate::gpui_shell::toast::toast(
                window,
                cx,
                crate::gpui_shell::toast::ToastKind::Warning,
                language.text(crate::i18n::Message::UpdateSourceInvalid).to_owned(),
            ),
        }
        cx.notify();
    }

    pub(super) fn section_home(&mut self, window: &Window, cx: &mut Context<Self>) -> gpui::Div {
        let language = crate::gpui_shell::config::ui_language(cx);
        let distribution = crate::platform::distribution::current();
        let managed = distribution.externally_managed();
        let portable = distribution == crate::platform::distribution::Distribution::Portable;
        let theme = cx.theme();
        let muted = theme.muted_foreground;
        let ink = theme.foreground;
        let success = theme.success;
        let warning = theme.warning;
        let danger = theme.danger;
        let base_px = self.font_size_px(cx);
        let dark = theme.is_dark();
        let cached_update = crate::update_download::cached_asset().filter(|asset| {
            !managed
                && (crate::update_check::is_newer(&asset.version, env!("CARGO_PKG_VERSION"))
                    || matches!(
                        crate::update_download::status(asset),
                        crate::update_download::DownloadStatus::InstallFailed(_)
                    ))
        });
        let checking = matches!(self.about_update, AboutUpdateState::Checking);
        let (status, status_color): (SharedString, Hsla) = match &self.about_update {
            AboutUpdateState::Idle => {
                (language.text(crate::i18n::Message::CommonNotChecked).into(), muted)
            },
            AboutUpdateState::Checking => {
                (language.text(crate::i18n::Message::SettingsAboutCheckingForUpdates).into(), muted)
            },
            AboutUpdateState::UpToDate(latest) => (
                format!(
                    "{} (GitHub v{latest})",
                    language.text(crate::i18n::Message::CommonUpToDate)
                )
                .into(),
                success,
            ),
            AboutUpdateState::Available(latest) => (
                format!(
                    "{} v{latest}",
                    language.text(crate::i18n::Message::SettingsAboutNewVersionAvailable)
                )
                .into(),
                warning,
            ),
            AboutUpdateState::Failed(error) => (
                format!(
                    "{}: {error}",
                    language.text(crate::i18n::Message::SettingsAboutUpdateCheckFailed)
                )
                .into(),
                danger,
            ),
        };
        let (status, status_color) = if managed {
            (language.text(crate::i18n::Message::UpdateManagedLabel).into(), muted)
        } else {
            (status, status_color)
        };
        let update_button = NebulaButton::new("about-check-updates")
            .label(if managed {
                language.text(crate::i18n::Message::UpdateManagedLabel)
            } else if checking {
                language.text(crate::i18n::Message::CommonChecking)
            } else {
                language.text(crate::i18n::Message::CommonCheckUpdates)
            })
            .primary()
            .disabled(checking || managed)
            .on_click(cx.listener(|this, _, window, cx| this.check_for_updates(window, cx)));

        let status_badge = h_flex()
            .min_w_0()
            .max_w(px(360.0))
            .gap_1()
            .items_center()
            .text_size(px(base_px * 0.82))
            .text_color(status_color)
            .when(matches!(self.about_update, AboutUpdateState::UpToDate(_)), |badge| {
                badge.child(Icon::new(IconName::Check).xsmall())
            })
            .child(div().min_w_0().truncate().child(status));
        let identity =
            crate::gpui_shell::theme::settings_card(h_flex(), cx)
                .w_full()
                .items_center()
                .gap(px(24.0))
                .px(px(20.0))
                .py(px(18.0))
                .when_some(
                    crate::app_icon::preview(
                        crate::app_icon::selected(),
                        (96.0 * window.scale_factor()).round() as u32,
                    ),
                    |row, logo| row.child(img(logo).size(px(96.0)).flex_shrink_0()),
                )
                .child(
                    v_flex()
                        .flex_1()
                        .min_w_0()
                        .gap(px(7.0))
                        .child(
                            div()
                                .text_size(px(base_px * 2.15))
                                .font_weight(gpui::FontWeight::SEMIBOLD)
                                .text_color(ink)
                                .child(crate::brand::NAME),
                        )
                        .child(div().text_color(muted).child(language.text(
                            crate::i18n::Message::SettingsAboutGpuAcceleratedTerminalWindows,
                        )))
                        .child(
                            h_flex()
                                .mt(px(12.0))
                                .items_center()
                                .gap_4()
                                .child(
                                    div()
                                        .text_size(px(base_px * 0.88))
                                        .text_color(muted)
                                        .child(format!("v{}", env!("CARGO_PKG_VERSION"))),
                                )
                                .child(status_badge),
                        ),
                )
                .child(v_flex().gap_2().flex_shrink_0().child(update_button).when_some(
                    cached_update,
                    |actions, asset| {
                        actions.child(
                            Button::new("about-cached-update")
                                .label(language.text(crate::i18n::Message::UpdateViewDetails))
                                .on_click(move |_, window, cx| {
                                    crate::gpui_shell::workspace::open_update_dialog(
                                        crate::update_check::UpdateCheckResult::from_cached(
                                            asset.clone(),
                                        ),
                                        window,
                                        cx,
                                    );
                                }),
                        )
                    },
                ));

        let auto_update_switch =
            crate::gpui_shell::widgets::NebulaSwitch::new("auto-check-updates")
                .checked(self.runtime.auto_check_updates)
                .on_click(cx.listener(|this, checked: &bool, _, cx| {
                    this.persist(&[("auto_check_updates", (*checked as u8).to_string())], cx);
                }));
        let auto_update = h_flex()
            .items_center()
            .gap_2()
            .child(div().text_size(px(base_px * 0.78)).text_color(muted).child(
                if self.runtime.auto_check_updates {
                    language.text(crate::i18n::Message::SettingsFontLigaturesOn)
                } else {
                    language.text(crate::i18n::Message::SettingsCursorMotionOff)
                },
            ))
            .child(auto_update_switch);
        let predownload = crate::gpui_shell::widgets::NebulaSwitch::new("auto-download-updates")
            .checked(!portable && self.runtime.auto_download_updates)
            .disabled(portable)
            .on_click(cx.listener(|this, checked: &bool, _, cx| {
                this.persist(&[("auto_download_updates", (*checked as u8).to_string())], cx);
            }));
        let update_source = h_flex()
            .items_center()
            .gap_2()
            .child(
                div()
                    .debug_selector(|| "update-release-source-input".to_owned())
                    .w(px(240.0))
                    .child(Input::new(&self.update_release_input).h(px(32.0))),
            )
            .child(
                NebulaButton::new("save-update-release-source")
                    .label(language.text(crate::i18n::Message::CommonSave))
                    .on_click(cx.listener(|this, _, window, cx| {
                        this.save_update_release_source(window, cx);
                    })),
            );
        let last_checked: SharedString = self
            .about_last_checked
            .clone()
            .unwrap_or_else(|| language.text(crate::i18n::Message::CommonNotChecked).to_owned())
            .into();
        let section_title = |title: &'static str| {
            div()
                .h(px(30.0))
                .text_size(px(base_px * 0.85))
                .font_weight(gpui::FontWeight::SEMIBOLD)
                .text_color(muted)
                .child(title)
        };
        let update_column = crate::gpui_shell::theme::settings_card(v_flex(), cx)
            .flex_1()
            .min_w(px(280.0))
            .px(px(18.0))
            .py(px(14.0))
            .child(section_title(
                language.text(crate::i18n::Message::SettingsAboutVersionAndUpdates),
            ))
            .when(!managed, |column| {
                column
                    .child(Self::about_value_row(
                        language
                            .text(crate::i18n::Message::SettingsAboutAutomaticallyCheckForUpdates),
                        auto_update,
                        cx,
                    ))
                    .child(Self::about_value_row(
                        language.text(crate::i18n::Message::UpdateAutoDownload),
                        predownload,
                        cx,
                    ))
            })
            .child(Self::about_value_row(
                language.text(crate::i18n::Message::SettingsAboutUpdateChannel),
                div().text_color(muted).child(distribution.label()),
                cx,
            ))
            .when(!managed, |column| {
                column
                    .child(Self::about_value_row(
                        language.text(crate::i18n::Message::UpdateSourceLabel),
                        update_source,
                        cx,
                    ))
                    .child(Self::about_value_row(
                        language.text(crate::i18n::Message::SettingsAboutLastChecked),
                        div().text_color(muted).child(last_checked),
                        cx,
                    ))
            })
            .when_some(distribution.message(), |column, message| {
                column.child(div().text_color(muted).child(language.text(message)))
            });
        let release_page = crate::update_check::release_page();
        let actions = crate::gpui_shell::theme::settings_card(v_flex(), cx)
            .flex_1()
            .min_w(px(280.0))
            .px(px(18.0))
            .py(px(14.0))
            .child(section_title(
                language.text(crate::i18n::Message::SettingsAboutProjectAndSupport),
            ))
            .child(Self::about_action_row(
                "about-report-issue",
                IconName::TriangleAlert,
                language.text(crate::i18n::Message::SettingsAboutReportAnIssue),
                issue_url(),
                cx,
            ))
            .child(Self::about_action_row(
                "about-github",
                IconName::Github,
                language.text(crate::i18n::Message::SettingsAboutGithubRepository),
                REPOSITORY_URL.to_owned(),
                cx,
            ))
            .child(Self::about_action_row(
                "about-releases",
                IconName::BookOpen,
                language.text(crate::i18n::Message::SettingsAboutReleaseNotes),
                release_page,
                cx,
            ))
            .child(Self::about_page_row(
                "about-sponsors",
                IconName::Heart,
                language.text(crate::i18n::Message::SettingsAboutSponsors),
                cx.listener(|this, _, _, cx| this.open_sponsor_page(cx)),
                cx,
            ));

        v_flex().w_full().gap(px(16.0)).child(identity).child(
            h_flex()
                .w_full()
                .flex_wrap()
                .items_start()
                .gap(px(if dark { 16.0 } else { 64.0 }))
                .child(update_column)
                .child(actions),
        )
    }
}
