//! Disconnected-session actions share the existing workspace retry lifecycle.

use gpui::{AnyElement, BoxShadow, FontWeight, SharedString, hsla, prelude::FluentBuilder as _};

use super::*;
use crate::gpui_shell::assets;
use crate::gpui_shell::prelude::*;
use crate::i18n::Message;
use crate::ssh_session::SshStage;

fn keycap(
    label: &'static str,
    bg: gpui::Hsla,
    border: gpui::Hsla,
    fg: gpui::Hsla,
    mono: SharedString,
) -> gpui::Div {
    div()
        .px(px(5.0))
        .py(px(1.0))
        .rounded(px(4.0))
        .border_1()
        .border_color(border)
        .bg(bg)
        .font_family(mono)
        .text_size(px(10.5))
        .line_height(px(14.0))
        .text_color(fg)
        .child(label)
}

impl TerminalView {
    pub(super) fn ssh_failed(&self) -> bool {
        matches!(self.ssh_stage, Some(SshStage::Failed(_)))
    }

    pub(super) fn ssh_disconnected(&self) -> bool {
        self.ssh_destination.is_some() && self.ssh_connect.is_none() && self.ssh_failed()
    }

    pub(in crate::gpui_shell::terminal) fn retry_ssh(
        &mut self,
        destination: &str,
        cx: &mut Context<Self>,
    ) {
        if self.ssh_retry_pending
            || !self.ssh_failed()
            || self.ssh_destination.as_deref() != Some(destination)
        {
            return;
        }
        // A held key or a second click must not create another connection.
        // The workspace replaces this entity, isolating all late session events.
        self.ssh_retry_pending = true;
        cx.emit(TerminalViewEvent::RetrySsh(destination.to_owned()));
        cx.notify();
    }

    pub(super) fn handle_ssh_reconnect_key(
        &mut self,
        event: &KeyDownEvent,
        cx: &mut Context<Self>,
    ) -> bool {
        let key = &event.keystroke;
        let mods = &key.modifiers;
        if !self.ssh_disconnected()
            || !(key.key.eq_ignore_ascii_case("r") || key.key == "enter")
            || mods.control
            || mods.alt
            || mods.platform
            || mods.function
        {
            return false;
        }
        if !event.is_held {
            if key.key == "enter" {
                cx.emit(TerminalViewEvent::RequestClose);
            } else {
                let destination =
                    self.ssh_destination.clone().expect("disconnected SSH destination");
                self.retry_ssh(&destination, cx);
            }
        }
        true
    }

    pub(super) fn ssh_disconnect_notice(&self, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme();
        let lang = crate::gpui_shell::config::ui_language(cx);
        let dark = theme.is_dark();
        let reconnecting = self.ssh_retry_pending;
        let reason = match &self.ssh_stage {
            Some(SshStage::Failed(reason)) => reason.clone(),
            _ => String::new(),
        };
        let status = if reconnecting {
            Message::TerminalSshReconnecting
        } else {
            Message::TerminalSshSessionDisconnected
        };
        let host_badge = self
            .ssh_label
            .as_deref()
            .filter(|label| !label.trim().is_empty())
            .or(self.ssh_destination.as_deref())
            .map(str::to_owned);
        let destination = self.ssh_destination.clone();

        let ui_family = theme.font_family.clone();
        let mono_family = theme.mono_font_family.clone();
        let panel = theme.popover;
        let border = if reconnecting { theme.primary.opacity(0.36) } else { theme.border };
        let fg = theme.foreground;
        let muted = theme.muted_foreground;
        let danger = theme.danger;
        let primary = theme.primary;
        let primary_fg = theme.primary_foreground;
        let shadow = hsla(0.0, 0.0, 0.0, if dark { 0.32 } else { 0.12 });

        let badge_bg = if reconnecting {
            primary.opacity(if dark { 0.18 } else { 0.12 })
        } else {
            danger.opacity(if dark { 0.16 } else { 0.12 })
        };
        let badge_border = if reconnecting { primary.opacity(0.30) } else { danger.opacity(0.28) };
        let status_icon = if reconnecting {
            Icon::new(Icon::empty()).path(assets::nav::REFRESH).size(px(14.0)).text_color(primary)
        } else {
            Icon::new(IconName::TriangleAlert).size(px(14.0)).text_color(danger)
        };

        let retry_dest = destination.clone();
        let retry_btn = h_flex()
            .id("ssh-disconnected-retry")
            .debug_selector(|| "ssh-disconnected-retry".into())
            .h(px(30.0))
            .px(px(11.0))
            .gap(px(6.0))
            .items_center()
            .rounded(px(6.0))
            .bg(if reconnecting { primary.opacity(0.55) } else { primary })
            .text_color(primary_fg)
            .when(!reconnecting, |btn| {
                btn.cursor_pointer().hover(move |s| s.bg(primary.opacity(0.88)))
            })
            .on_mouse_down(MouseButton::Left, |_, _, cx| {
                cx.stop_propagation();
            })
            .on_click(cx.listener(move |this, _, window, cx| {
                this.focus_handle.focus(window, cx);
                cx.stop_propagation();
                if let Some(dest) = retry_dest.as_deref() {
                    this.retry_ssh(dest, cx);
                }
            }))
            .child(
                Icon::new(Icon::empty())
                    .path(assets::nav::REFRESH)
                    .size(px(13.0))
                    .text_color(primary_fg),
            )
            .child(
                div()
                    .font_family(ui_family.clone())
                    .text_size(px(12.5))
                    .font_weight(FontWeight::MEDIUM)
                    .child(lang.text(if reconnecting {
                        Message::TerminalSshReconnecting
                    } else {
                        Message::TerminalSshReconnectAction
                    })),
            )
            .when(!reconnecting, |btn| {
                btn.child(keycap(
                    "R",
                    primary_fg.opacity(0.16),
                    primary_fg.opacity(0.26),
                    primary_fg,
                    mono_family.clone(),
                ))
            });

        let close_btn = h_flex()
            .id("ssh-disconnected-close")
            .debug_selector(|| "ssh-disconnected-close".into())
            .h(px(30.0))
            .px(px(10.0))
            .gap(px(6.0))
            .items_center()
            .rounded(px(6.0))
            .border_1()
            .border_color(theme.border)
            .bg(fg.opacity(if dark { 0.03 } else { 0.02 }))
            .text_color(fg)
            .cursor_pointer()
            .hover(move |s| s.bg(fg.opacity(0.08)))
            .on_mouse_down(MouseButton::Left, |_, _, cx| {
                cx.stop_propagation();
            })
            .on_click(cx.listener(|_, _, _, cx| {
                cx.stop_propagation();
                cx.emit(TerminalViewEvent::RequestClose);
            }))
            .child(
                div()
                    .font_family(ui_family.clone())
                    .text_size(px(12.5))
                    .font_weight(FontWeight::MEDIUM)
                    .child(lang.text(Message::CommonClose)),
            )
            .child(keycap("↵", fg.opacity(0.06), theme.border, muted, mono_family.clone()));

        div()
            .absolute()
            .bottom(px(14.0))
            .left(px(14.0))
            .right(px(14.0))
            .flex()
            .justify_center()
            .child(
                div()
                    .id("ssh-disconnected")
                    .debug_selector(|| "ssh-disconnected".into())
                    .w_full()
                    .max_w(px(680.0))
                    .px(px(14.0))
                    .py(px(11.0))
                    .rounded(px(10.0))
                    .border_1()
                    .border_color(border)
                    .bg(panel)
                    .shadow(vec![BoxShadow {
                        color: shadow,
                        offset: point(px(0.0), px(6.0)),
                        blur_radius: px(20.0),
                        spread_radius: px(0.0),
                        inset: false,
                    }])
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .justify_between()
                    .gap(px(12.0))
                    .occlude()
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(|this, _, window, cx| {
                            this.focus_handle.focus(window, cx);
                            cx.stop_propagation();
                        }),
                    )
                    .child(
                        h_flex()
                            .flex_1()
                            .min_w(px(180.0))
                            .items_center()
                            .gap(px(11.0))
                            .child(
                                div()
                                    .size(px(28.0))
                                    .flex_shrink_0()
                                    .rounded(px(7.0))
                                    .border_1()
                                    .border_color(badge_border)
                                    .bg(badge_bg)
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .child(status_icon),
                            )
                            .child(
                                v_flex()
                                    .flex_1()
                                    .min_w_0()
                                    .gap(px(2.0))
                                    .child(
                                        h_flex()
                                            .min_w_0()
                                            .items_center()
                                            .gap(px(8.0))
                                            .debug_selector(|| "ssh-disconnected-status".into())
                                            .child(
                                                div()
                                                    .min_w_0()
                                                    .truncate()
                                                    .font_family(ui_family)
                                                    .text_size(px(13.0))
                                                    .font_weight(FontWeight::SEMIBOLD)
                                                    .text_color(fg)
                                                    .child(lang.text(status)),
                                            )
                                            .when_some(host_badge, |row, host| {
                                                row.child(
                                                    div()
                                                        .min_w_0()
                                                        .max_w(px(200.0))
                                                        .truncate()
                                                        .px(px(6.0))
                                                        .py(px(1.0))
                                                        .rounded(px(4.0))
                                                        .bg(fg.opacity(if dark {
                                                            0.07
                                                        } else {
                                                            0.06
                                                        }))
                                                        .font_family(mono_family.clone())
                                                        .text_size(px(11.0))
                                                        .text_color(muted)
                                                        .child(host),
                                                )
                                            }),
                                    )
                                    .when(!reason.is_empty(), |stack| {
                                        stack.child(
                                            div()
                                                .min_w_0()
                                                .w_full()
                                                .truncate()
                                                .font_family(mono_family)
                                                .text_size(px(11.5))
                                                .text_color(muted)
                                                .child(reason),
                                        )
                                    }),
                            ),
                    )
                    .child(
                        h_flex()
                            .flex_shrink_0()
                            .items_center()
                            .gap(px(8.0))
                            .debug_selector(|| "ssh-disconnected-keys".into())
                            .child(retry_btn)
                            .child(close_btn),
                    ),
            )
            .into_any_element()
    }
}

#[cfg(all(test, feature = "gpui-test-support"))]
mod tests;
