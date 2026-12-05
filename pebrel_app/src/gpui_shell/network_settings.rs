//! 设置页的网络代理区（`SettingsPane` 的网络专属 impl 拆分文件）。
//!
//! 合同对齐旧壳 `NebulaSettingsSection::Proxy`：测试横幅在最前，下面是
//! 「代理方式」；只有 Custom 才展开协议下拉 + 地址。绕过列表、扫描、跳板
//! 和每主机覆盖当前都不画。出网测试走 `ssh_session::start_proxy_test`，
//! 读的是落盘后的 `SshProxyConfig::load_global`。

use gpui::prelude::FluentBuilder as _;
use gpui::{Context, IntoElement, ParentElement as _, SharedString, Styled as _, div, px};
use gpui_component::input::InputEvent;
use pebrel_settings::ProxyModeName;

use crate::display::{
    MANUAL_PROXY_PROTOCOL_OPTIONS, ManualProxyProtocol, ProxyTestStatus, compose_manual_proxy_url,
    manual_proxy_parts,
};
use crate::gpui_shell::prelude::*;
use crate::gpui_shell::settings_pane::SettingsPane;

use crate::gpui_shell::widgets::NebulaButton;

/// 旧壳 `ssh_proxy_test` 横幅高度。
const PROXY_TEST_BANNER_H: f32 = 54.0;
/// 旧壳测试横幅与方式行之间的 18px 空隙。
const PROXY_TEST_GAP: f32 = 18.0;
/// 旧壳 `ssh_proxy_mode_control` 紧凑宽度。
const PROXY_MODE_SELECT_W: f32 = 156.0;
/// 旧壳 `ssh_proxy_manual_controls` 协议下拉。
const PROXY_PROTOCOL_SELECT_W: f32 = 132.0;
const PROXY_MANUAL_GAP: f32 = 8.0;
/// 旧壳 `ssh_proxy_test_button`：约 108，下限 88。
const PROXY_TEST_BUTTON_W: f32 = 108.0;
const PROXY_TEST_BUTTON_MIN_W: f32 = 88.0;

/// Custom 才画出地址行。Off / System 的命中与绘制都不含 URL / bypass。
pub(super) fn shows_manual_proxy_address(mode: ProxyModeName) -> bool {
    mode == ProxyModeName::Custom
}

/// 序号或状态对不上时丢掉过期结果，避免旧成功冒充新配置。
pub(super) fn apply_proxy_test_result(
    seq: u64,
    status: &ProxyTestStatus,
    request_id: u64,
    outcome: crate::proxy_test::ProxyTestOutcome,
    elapsed_ms: u64,
) -> Option<ProxyTestStatus> {
    if request_id != seq || !matches!(status, ProxyTestStatus::Running) {
        return None;
    }
    Some(ProxyTestStatus::Complete { outcome, elapsed_ms })
}

impl SettingsPane {
    pub(super) fn invalidate_proxy_test(&mut self) {
        self.proxy_test_seq = self.proxy_test_seq.wrapping_add(1);
        self.proxy_test_status = ProxyTestStatus::Idle;
    }

    fn current_proxy_protocol(&self, cx: &gpui::App) -> ManualProxyProtocol {
        let row = self
            .proxy_protocol_select
            .read(cx)
            .selected_index(cx)
            .map(|path| path.row)
            .unwrap_or(0);
        MANUAL_PROXY_PROTOCOL_OPTIONS.get(row).copied().unwrap_or_default()
    }

    /// 把协议 + 地址写成 `ssh_proxy_url`。地址里自带的 `http://` / `socks5://`
    /// 覆盖左边的下拉，并让下拉和地址框跟上落盘值。测试线程随后读这个值。
    pub(super) fn commit_proxy_address(
        &mut self,
        window: &mut gpui::Window,
        cx: &mut Context<Self>,
    ) {
        let typed = self.proxy_url_input.read(cx).value().to_string();
        let Some((protocol, url)) =
            compose_manual_proxy_url(self.current_proxy_protocol(cx), &typed)
        else {
            return;
        };
        let row =
            MANUAL_PROXY_PROTOCOL_OPTIONS.iter().position(|item| *item == protocol).unwrap_or(0);
        let selected = self.proxy_protocol_select.read(cx).selected_index(cx).map(|path| path.row);
        if selected != Some(row) {
            self.proxy_protocol_select.update(cx, |state, cx| {
                state.set_selected_index(Some(IndexPath::default().row(row)), window, cx);
            });
        }
        let host = manual_proxy_parts(typed.trim()).1;
        if host != typed.trim() {
            let host = host.to_owned();
            self.proxy_url_input.update(cx, |input, cx| input.set_value(host, window, cx));
        }
        self.persist(&[("ssh_proxy_url", url)], cx);
    }

    pub(super) fn commit_proxy_no_proxy(&mut self, cx: &mut Context<Self>) {
        let value = self.proxy_no_proxy_input.read(cx).value().trim().to_owned();
        if value == self.runtime.ssh_proxy_no_proxy {
            return;
        }
        self.persist(&[("ssh_proxy_no_proxy", value)], cx);
    }

    pub(super) fn request_proxy_test(&mut self, window: &mut gpui::Window, cx: &mut Context<Self>) {
        if matches!(self.proxy_test_status, ProxyTestStatus::Running) {
            return;
        }
        // 先落盘当前输入，再跑测试：验证的是下一条真实连接会读到的值。
        self.commit_proxy_address(window, cx);
        self.commit_proxy_no_proxy(cx);
        self.proxy_test_seq = self.proxy_test_seq.wrapping_add(1);
        let request_id = self.proxy_test_seq;
        self.proxy_test_status = ProxyTestStatus::Running;
        let receiver = match crate::ssh_session::start_proxy_test(request_id) {
            Ok(receiver) => receiver,
            Err(error) => {
                self.proxy_test_status = ProxyTestStatus::Complete {
                    outcome: crate::proxy_test::ProxyTestOutcome::Failed(
                        crate::proxy_test::ProxyTestFailure::Start(error.to_string()),
                    ),
                    elapsed_ms: 0,
                };
                cx.notify();
                return;
            },
        };
        cx.spawn(async move |this, cx| {
            let result = receiver.await;
            let _ = this.update(cx, |pane, cx| {
                match result {
                    Ok(result) => {
                        pane.finish_proxy_test(result.request_id, result.outcome, result.elapsed_ms)
                    },
                    Err(_) => {
                        if request_id == pane.proxy_test_seq
                            && matches!(pane.proxy_test_status, ProxyTestStatus::Running)
                        {
                            pane.proxy_test_status = ProxyTestStatus::Complete {
                                outcome: crate::proxy_test::ProxyTestOutcome::Failed(
                                    crate::proxy_test::ProxyTestFailure::UnexpectedEnd,
                                ),
                                elapsed_ms: 0,
                            };
                        }
                    },
                }
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }

    fn finish_proxy_test(
        &mut self,
        request_id: u64,
        outcome: crate::proxy_test::ProxyTestOutcome,
        elapsed_ms: u64,
    ) {
        if let Some(status) = apply_proxy_test_result(
            self.proxy_test_seq,
            &self.proxy_test_status,
            request_id,
            outcome,
            elapsed_ms,
        ) {
            self.proxy_test_status = status;
        }
    }

    pub(super) fn on_proxy_address_event(
        &mut self,
        event: &InputEvent,
        window: &mut gpui::Window,
        cx: &mut Context<Self>,
    ) {
        if matches!(event, InputEvent::Change) {
            self.commit_proxy_address(window, cx);
        }
    }

    pub(super) fn on_proxy_no_proxy_event(&mut self, event: &InputEvent, cx: &mut Context<Self>) {
        if matches!(event, InputEvent::Change) {
            self.commit_proxy_no_proxy(cx);
        }
    }

    pub(super) fn section_network(&mut self, cx: &mut Context<Self>) -> gpui::Div {
        let custom = shows_manual_proxy_address(self.runtime.ssh_proxy_mode);
        let language = crate::gpui_shell::config::ui_language(cx);
        // 连通性检测是页面级状态，放在卡片之上；卡内只放设置行。
        let settings = self
            .group(language.tr("settings.network.title"), cx)
            .child(self.proxy_mode_row(cx))
            .when(custom, |page| {
                page.child(self.proxy_address_row(cx)).child(self.proxy_no_proxy_row(cx))
            })
            .child(self.switch_row(
                "terminal_proxy",
                language.text(crate::i18n::Message::SettingsNetworkTerminalLabel),
                language.text(crate::i18n::Message::SettingsNetworkTerminalDescription),
                self.runtime.terminal_proxy,
                cx,
            ));
        v_flex().w_full().gap(px(PROXY_TEST_GAP)).child(self.proxy_test_banner(cx)).child(settings)
    }

    fn proxy_test_banner(&self, cx: &mut Context<Self>) -> gpui::Div {
        let language = crate::gpui_shell::config::ui_language(cx);
        let theme = cx.theme();
        let running = matches!(self.proxy_test_status, ProxyTestStatus::Running);
        let (status, status_color) = match &self.proxy_test_status {
            ProxyTestStatus::Idle => (
                SharedString::from(language.tr("settings.network.status.idle")),
                theme.muted_foreground,
            ),
            ProxyTestStatus::Running => {
                (SharedString::from(language.tr("settings.network.status.running")), theme.link)
            },
            ProxyTestStatus::Complete { outcome, elapsed_ms } => (
                SharedString::from(language.proxy_test_message(outcome, *elapsed_ms)),
                if outcome.is_success() { theme.success } else { theme.danger },
            ),
        };
        let caption = if running {
            language.tr("settings.network.action.testing")
        } else {
            language.tr("settings.network.action.test")
        };
        h_flex()
            .w_full()
            .h(px(PROXY_TEST_BANNER_H))
            .flex_shrink_0()
            .items_center()
            .pl(px(14.0))
            .pr(px(12.0))
            .gap_3()
            .rounded(px(crate::display::ui::tokens::radius::OVERLAY))
            .border_1()
            .border_color(theme.border)
            .bg(theme.muted)
            .child(div().flex_1().min_w_0().text_color(status_color).child(status))
            .child(
                div()
                    .w(px(PROXY_TEST_BUTTON_W))
                    .min_w(px(PROXY_TEST_BUTTON_MIN_W))
                    .flex_shrink_0()
                    .child(
                        NebulaButton::new("proxy-test-network")
                            .label(caption)
                            .outline()
                            .disabled(running)
                            .on_click(cx.listener(|this, _, window, cx| {
                                this.request_proxy_test(window, cx);
                            })),
                    ),
            )
    }

    fn proxy_mode_row(&self, cx: &Context<Self>) -> impl IntoElement {
        let language = crate::gpui_shell::config::ui_language(cx);
        let select = self.select_of("ssh_proxy_mode");
        self.row(
            language.tr("settings.network.mode.label"),
            "",
            div()
                .w(px(PROXY_MODE_SELECT_W))
                .text_color(cx.theme().link)
                .children(select.map(|state| Select::new(&state))),
            cx,
        )
    }

    fn proxy_address_row(&self, cx: &Context<Self>) -> impl IntoElement {
        let language = crate::gpui_shell::config::ui_language(cx);
        self.row(
            language.tr("settings.network.address.label"),
            "",
            h_flex()
                .flex_1()
                .min_w(px(PROXY_PROTOCOL_SELECT_W + PROXY_MANUAL_GAP + 80.0))
                .max_w(px(360.0))
                .items_center()
                .gap(px(PROXY_MANUAL_GAP))
                .child(
                    div()
                        .w(px(PROXY_PROTOCOL_SELECT_W))
                        .flex_shrink_0()
                        .text_color(cx.theme().link)
                        .child(Select::new(&self.proxy_protocol_select)),
                )
                .child(div().flex_1().min_w_0().child(Input::new(&self.proxy_url_input))),
            cx,
        )
    }

    fn proxy_no_proxy_row(&self, cx: &Context<Self>) -> impl IntoElement {
        let language = crate::gpui_shell::config::ui_language(cx);
        self.row(
            language.tr("settings.network.no_proxy.label"),
            language.tr("settings.network.no_proxy.description"),
            div()
                .flex_1()
                .min_w(px(PROXY_PROTOCOL_SELECT_W + PROXY_MANUAL_GAP + 80.0))
                .max_w(px(360.0))
                .child(Input::new(&self.proxy_no_proxy_input)),
            cx,
        )
    }
}

#[cfg(test)]
mod tests {
    use super::{apply_proxy_test_result, shows_manual_proxy_address};
    use crate::display::ProxyTestStatus;
    use crate::proxy_test::{ProxyTestFailure, ProxyTestOutcome, ProxyTestRoute};
    use pebrel_settings::ProxyModeName;

    #[test]
    fn custom_mode_is_the_only_one_that_expands_the_address_row() {
        assert!(shows_manual_proxy_address(ProxyModeName::Custom));
        assert!(!shows_manual_proxy_address(ProxyModeName::Off));
        assert!(!shows_manual_proxy_address(ProxyModeName::System));
    }

    #[test]
    fn stale_proxy_test_results_are_discarded_after_invalidate() {
        let seq = 7;
        let running = ProxyTestStatus::Running;
        assert_eq!(
            apply_proxy_test_result(
                seq,
                &running,
                6,
                ProxyTestOutcome::Success(ProxyTestRoute::Direct),
                12,
            ),
            None
        );
        assert_eq!(
            apply_proxy_test_result(
                seq,
                &ProxyTestStatus::Idle,
                seq,
                ProxyTestOutcome::Success(ProxyTestRoute::Direct),
                12,
            ),
            None
        );
        assert_eq!(
            apply_proxy_test_result(
                seq,
                &running,
                seq,
                ProxyTestOutcome::Success(ProxyTestRoute::Direct),
                41,
            ),
            Some(ProxyTestStatus::Complete {
                outcome: ProxyTestOutcome::Success(ProxyTestRoute::Direct),
                elapsed_ms: 41
            })
        );
        assert_eq!(
            apply_proxy_test_result(
                seq,
                &running,
                seq,
                ProxyTestOutcome::Failed(ProxyTestFailure::Direct("refused".into())),
                8,
            ),
            Some(ProxyTestStatus::Complete {
                outcome: ProxyTestOutcome::Failed(ProxyTestFailure::Direct("refused".into())),
                elapsed_ms: 8
            })
        );
    }
}
