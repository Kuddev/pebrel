//! Hover owns one bounded preview; terminal input remains owned by the live session.

use gpui::prelude::*;
use gpui::{Context, Entity, Focusable as _, SharedString, Subscription, Window, div, px};
use std::time::Duration;

use super::{IslandView, motion_policy, native};
use crate::gpui_shell::prelude::*;
use crate::gpui_shell::terminal::view::{InputOrigin, SidebarActivity};
use crate::i18n::Message;
use crate::motion::{MotionRole, Tween, ValueTween};
use crate::runtime_api::{
    RuntimeKey, RuntimeKeyModifiers,
    conversation::{Identity, Request},
};

pub(super) struct MessageDraft {
    pub(super) input: Entity<InputState>,
    _subscription: Subscription,
}

pub(super) struct SessionPeek {
    pub(super) pane_id: u64,
    text: SharedString,
    identity: Option<Identity>,
    pub(super) draft: Option<MessageDraft>,
    feedback: Option<Message>,
}

impl IslandView {
    pub(super) fn announce_question(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let newest = self
            .tasks
            .iter()
            .filter_map(|task| task.question.as_ref().map(|q| q.id))
            .max()
            .unwrap_or(0);
        // 请求 id 单调递增；一个标量即可避免同一问题在每秒同步时反复弹开。
        if newest > self.announced_question {
            self.announced_question = newest;
            self.hover_generation = self.hover_generation.wrapping_add(1);
            self.set_expanded(true, window, cx);
        }
    }

    pub(super) fn clear_peek(&mut self) {
        self.peek_generation = self.peek_generation.wrapping_add(1);
        self.peek_candidate = None;
        self.peek_refresh = None;
        self.peek = None;
    }

    pub(super) fn hover_task(
        &mut self,
        pane_id: u64,
        hovered: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !hovered {
            if self.peek_candidate == Some(pane_id) {
                self.peek_candidate = None;
                if self.peek.as_ref().is_none_or(|peek| peek.pane_id != pane_id) {
                    self.peek_generation = self.peek_generation.wrapping_add(1);
                    self.peek_refresh = None;
                }
            }
            return;
        }
        if self.hidden
            || !self.expanded
            || self.draft.is_some()
            || self.peek.as_ref().is_some_and(|peek| peek.draft.is_some())
        {
            return;
        }
        self.peek_candidate = Some(pane_id);
        if self.peek.as_ref().is_some_and(|peek| peek.pane_id == pane_id)
            && self.peek_refresh.is_some()
        {
            return;
        }
        let Some(window_id) =
            self.tasks.iter().find(|task| task.pane_id == pane_id).map(|task| task.window_id)
        else {
            return;
        };
        self.peek_generation = self.peek_generation.wrapping_add(1);
        let generation = self.peek_generation;
        let executor = cx.background_executor().clone();
        self.peek_refresh = Some(cx.spawn_in(window, async move |view, cx| {
            executor.timer(Duration::from_millis(180)).await;
            let mut first = true;
            loop {
                let keep = view
                    .update_in(cx, |view, window, cx| {
                        if view.hidden
                            || !view.expanded
                            || view.peek_generation != generation
                            || (first
                                && (view.peek_candidate != Some(pane_id)
                                    || !window.is_window_hovered()))
                        {
                            return false;
                        }
                        let editing =
                            view.peek.as_ref().and_then(|peek| peek.draft.as_ref()).is_some_and(
                                |draft| draft.input.read(cx).focus_handle(cx).is_focused(window),
                            );
                        if !window.is_window_hovered() && !view.pinned && !editing {
                            // 离开延迟期间不再读输出；快速返回仍复用这一条刷新任务。
                            return true;
                        }
                        view.refresh_peek(pane_id, window_id, window, cx)
                    })
                    .unwrap_or(false);
                if !keep {
                    return;
                }
                first = false;
                // 只在展示这份预览时读少量尾行；不借用动画帧，也不轮询所有会话。
                executor.timer(Duration::from_millis(250)).await;
            }
        }));
    }

    fn refresh_peek(
        &mut self,
        pane_id: u64,
        window_id: u64,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let Some(terminal) = super::super::super::super::notification_view(pane_id, cx) else {
            return false;
        };
        let terminal = terminal.read(cx);
        let Ok(read) = terminal.runtime_read(window_id, 24, None) else { return false };
        let identity = terminal.runtime_conversation_identity().ok();
        let text = read.text.trim();
        let mut start = text.len().saturating_sub(8 * 1024);
        while !text.is_char_boundary(start) {
            start += 1;
        }
        let text = &text[start..];
        if let Some(peek) = self.peek.as_mut().filter(|peek| peek.pane_id == pane_id) {
            let changed = peek.text.as_ref() != text || peek.identity != identity;
            if peek.identity != identity {
                peek.draft = None;
                peek.feedback = Some(Message::CliIslandSessionChanged);
                peek.identity = identity;
            }
            if changed {
                peek.text = text.to_owned().into();
                cx.notify();
            }
        } else {
            self.peek = Some(SessionPeek {
                pane_id,
                text: text.to_owned().into(),
                identity,
                draft: None,
                feedback: None,
            });
            self.resize(window, cx);
            cx.notify();
        }
        true
    }

    pub(super) fn peek_content(
        &self,
        peek: &SessionPeek,
        no_question: bool,
        cx: &Context<Self>,
    ) -> gpui::AnyElement {
        let language = crate::gpui_shell::config::ui_language(cx);
        let theme = cx.theme();
        let mut content = v_flex()
            .px(px(12.0))
            .pb(px(12.0))
            .gap(px(8.0))
            .child(
                div()
                    .text_size(px(11.0))
                    .text_color(theme.muted_foreground)
                    .child(language.text(Message::CliIslandRecentOutput)),
            )
            .child(
                div()
                    .id(("cli-island-peek-output", peek.pane_id))
                    .max_h(px(168.0))
                    .overflow_y_scroll()
                    .text_size(px(12.0))
                    .font_family(theme.mono_font_family.clone())
                    .child(if peek.text.is_empty() {
                        language.text(Message::CliIslandNoOutput).into()
                    } else {
                        peek.text.clone()
                    }),
            );
        if let Some(draft) = &peek.draft {
            content = content.child(Input::new(&draft.input).h(px(76.0)).w_full()).child(
                h_flex()
                    .justify_end()
                    .gap(px(8.0))
                    .child(
                        Button::new("cli-island-cancel-message")
                            .label(language.text(Message::CommonCancel))
                            .small()
                            .on_click(cx.listener(|view, _, window, cx| {
                                if let Some(peek) = view.peek.as_mut() {
                                    peek.draft = None;
                                }
                                view.resize(window, cx);
                                if !view.hovered {
                                    view.hover(false, window, cx);
                                }
                                cx.notify();
                            })),
                    )
                    .child(
                        Button::new("cli-island-send-message")
                            .label(language.text(Message::CliIslandSendMessage))
                            .small()
                            .primary()
                            .disabled(
                                !no_question || draft.input.read(cx).value().trim().is_empty(),
                            )
                            .on_click(
                                cx.listener(|view, _, window, cx| view.send_message(window, cx)),
                            ),
                    ),
            );
        } else if peek.identity.is_some() && no_question {
            let running = self.tasks.iter().any(|task| {
                task.pane_id == peek.pane_id && task.activity == SidebarActivity::Running
            });
            content = content.child(
                h_flex()
                    .gap(px(8.0))
                    .child(
                        Button::new("cli-island-write-message")
                            .label(language.text(Message::CliIslandWriteMessage))
                            .small()
                            .on_click(
                                cx.listener(|view, _, window, cx| view.begin_message(window, cx)),
                            ),
                    )
                    .when(running, |row| {
                        row.child(
                            Button::new("cli-island-stop")
                                .label(language.text(Message::CliIslandStop))
                                .small()
                                .on_click(cx.listener(|view, _, _, cx| view.stop_session(cx))),
                        )
                    }),
            );
        }
        if let Some(message) = peek.feedback {
            content = content.child(
                div()
                    .text_size(px(11.0))
                    .text_color(theme.muted_foreground)
                    .child(language.text(message)),
            );
        }
        content.into_any_element()
    }

    fn begin_message(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.peek.as_ref().is_none_or(|peek| peek.identity.is_none()) {
            return;
        }
        let language = crate::gpui_shell::config::ui_language(cx);
        let input = cx.new(|cx| {
            InputState::new(window, cx)
                .multi_line(true)
                .rows(2)
                .soft_wrap(true)
                .submit_on_enter(true)
                .placeholder(language.text(Message::CliIslandMessagePlaceholder))
        });
        let subscription = cx.subscribe_in(&input, window, |view, input, event, window, cx| {
            if view
                .peek
                .as_ref()
                .and_then(|peek| peek.draft.as_ref())
                .is_none_or(|draft| draft.input != *input)
            {
                return;
            }
            match event {
                InputEvent::PressEnter { shift: false, .. } => view.send_message(window, cx),
                InputEvent::Blur if !view.hovered => view.hover(false, window, cx),
                InputEvent::Change => cx.notify(),
                _ => {},
            }
        });
        self.draft = None;
        if let Some(peek) = self.peek.as_mut() {
            peek.draft = Some(MessageDraft { input: input.clone(), _subscription: subscription });
            peek.feedback = None;
        }
        window.activate_window();
        input.update(cx, |input, cx| input.focus(window, cx));
        self.resize(window, cx);
        cx.notify();
    }

    fn send_message(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(peek) = self.peek.as_ref() else { return };
        let Some(identity) = peek.identity.clone() else { return };
        let Some(draft) = peek.draft.as_ref() else { return };
        let text = draft.input.read(cx).value();
        if text.trim().is_empty() {
            return;
        }
        let accepted = super::super::super::super::notification_view(peek.pane_id, cx).is_some_and(
            |terminal| {
                terminal.update(cx, |terminal, cx| {
                    terminal.runtime_conversation_check(&identity).is_ok()
                        && !terminal.confirmation_waiting()
                        && terminal
                            .runtime_chat_message(text.to_string(), InputOrigin::User, cx)
                            .is_ok()
                })
            },
        );
        if let Some(peek) = self.peek.as_mut() {
            peek.feedback = Some(if accepted {
                Message::CliIslandMessageSent
            } else {
                Message::CliIslandInputUnavailable
            });
            if accepted {
                peek.draft = None;
            }
        }
        self.resize(window, cx);
        if !self.hovered {
            self.hover(false, window, cx);
        }
        cx.notify();
        cx.defer(super::super::sync);
    }

    fn stop_session(&mut self, cx: &mut Context<Self>) {
        let Some(peek) = self.peek.as_ref() else { return };
        let Some(identity) = peek.identity.clone() else { return };
        let request = Request::Key {
            identity,
            key: RuntimeKey::C,
            modifiers: RuntimeKeyModifiers { control: true, ..Default::default() },
        };
        let accepted = super::super::super::super::notification_view(peek.pane_id, cx).is_some_and(
            |terminal| {
                terminal.update(cx, |terminal, cx| {
                    terminal.sidebar_activity() == SidebarActivity::Running
                        && terminal.runtime_conversation_apply(&request, cx).is_ok()
                })
            },
        );
        if let Some(peek) = self.peek.as_mut() {
            peek.feedback = Some(if accepted {
                Message::CliIslandStopSent
            } else {
                Message::CliIslandInputUnavailable
            });
        }
        cx.notify();
        cx.defer(super::super::sync);
    }

    pub(super) fn hide_temporarily(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.hidden || self.closing {
            return;
        }
        let until = cx.background_executor().now() + Duration::from_secs(10);
        cx.global_mut::<super::super::StatusIsland>().hidden_until = Some(until);
        self.hidden = true;
        // 失效隐藏前尚未送达的帧，恢复时只保留一条动画请求链。
        self.frame_generation = self.frame_generation.wrapping_add(1);
        self.pending_frame = false;
        self.hovered = false;
        self.hover_generation = self.hover_generation.wrapping_add(1);
        self.peek_generation = self.peek_generation.wrapping_add(1);
        self.peek_refresh = None;
        let hwnd = self.hwnd;
        let timer = cx.background_executor().timer(Duration::from_secs(10));
        cx.spawn_in(window, async move |view, cx| {
            // Show/Hide 会同步发送原生窗口消息，必须和 place 一样离开 GPUI 借用。
            if !view.update_in(cx, |view, _, _| view.hidden).unwrap_or(false) {
                return;
            }
            if let Err(error) = native::set_visible(hwnd, false) {
                log::warn!("status island hide failed: {error}");
                let _ = view.update_in(cx, |view, window, cx| {
                    view.failed = true;
                    super::super::retry_later(cx);
                    window.remove_window();
                });
                return;
            }
            timer.await;
            let ready = view
                .update_in(cx, |view, window, cx| {
                    if !view.hidden || view.closing {
                        return false;
                    }
                    view.hidden = false;
                    view.pending_frame = false;
                    view.expanded = view.draft.is_some()
                        || view.peek.as_ref().is_some_and(|peek| peek.draft.is_some());
                    if !view.expanded {
                        view.clear_peek();
                    }
                    view.dimensions = ValueTween::new(view.target_size());
                    view.geometry = None;
                    view.reveal = Tween::new(0.0);
                    view.reveal.animate_role(1.0, MotionRole::Enter, motion_policy(cx));
                    view.resize(window, cx);
                    cx.global_mut::<super::super::StatusIsland>().hidden_until = None;
                    cx.defer(super::super::sync);
                    cx.notify();
                    true
                })
                .unwrap_or(false);
            if ready && let Err(error) = native::set_visible(hwnd, true) {
                log::warn!("status island show failed: {error}");
                let _ = view.update_in(cx, |view, window, cx| {
                    view.failed = true;
                    super::super::retry_later(cx);
                    window.remove_window();
                });
            }
        })
        .detach();
    }
}
