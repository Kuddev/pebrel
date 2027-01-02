use std::time::{Duration, Instant};

use gpui::prelude::*;
use gpui::{
    App, Bounds, Context, Entity, Focusable as _, FontWeight, Hsla, IntoElement, MouseButton,
    Render, Subscription, TransformationMatrix, Window, canvas, div, point, px, relative, size,
};

use super::Task;
use crate::gpui_shell::prelude::*;
use crate::gpui_shell::terminal::confirmation::ConfirmationDelivery;
use crate::gpui_shell::terminal::view::SidebarActivity;
use crate::i18n::Message;
use crate::motion::{MotionClock, MotionPolicy, MotionRole, Tween, ValueTween};
use crate::platform::status_island::{self as native, Geometry, WorkArea};
use crate::taskbar::TaskProgress;

#[path = "interaction.rs"]
mod interaction;
use interaction::SessionPeek;

struct AnswerDraft {
    pane_id: u64,
    request_id: u64,
    input: Entity<InputState>,
    _subscription: Subscription,
}

pub(super) struct IslandView {
    tasks: Vec<Task>,
    area: WorkArea,
    hwnd: isize,
    geometry: Option<Geometry>,
    expanded: bool,
    pinned: bool,
    hovered: bool,
    hover_generation: u64,
    closing: bool,
    failed: bool,
    hidden: bool,
    announced_question: u64,
    peek_candidate: Option<u64>,
    peek_generation: u64,
    peek_refresh: Option<gpui::Task<()>>,
    peek: Option<SessionPeek>,
    dimensions: ValueTween<[f32; 2]>,
    reveal: Tween,
    clock: MotionClock,
    started: Instant,
    pending_frame: bool,
    frame_generation: u64,
    reply_feedback: Option<(u64, u64, ConfirmationDelivery)>,
    draft: Option<AnswerDraft>,
}

impl IslandView {
    pub(super) fn new(tasks: Vec<Task>, area: WorkArea, cx: &App) -> Self {
        let mut reveal = Tween::new(0.0);
        reveal.animate_role(1.0, MotionRole::Enter, motion_policy(cx));
        Self {
            tasks,
            area,
            hwnd: 0,
            geometry: None,
            expanded: false,
            pinned: false,
            hovered: false,
            hover_generation: 0,
            closing: false,
            failed: false,
            hidden: false,
            announced_question: 0,
            peek_candidate: None,
            peek_generation: 0,
            peek_refresh: None,
            peek: None,
            dimensions: ValueTween::new(area.fit([330.0, 60.0])),
            reveal,
            clock: MotionClock::default(),
            started: cx.background_executor().now(),
            pending_frame: false,
            frame_generation: 0,
            reply_feedback: None,
            draft: None,
        }
    }

    pub(super) fn mount(&mut self, hwnd: isize, window: &mut Window, cx: &mut Context<'_, Self>) {
        self.hwnd = hwnd;
        self.place(window, cx);
        self.announce_question(window, cx);
        self.arm_frame(window, cx);
    }

    pub(super) fn failed(&self) -> bool {
        self.failed
    }

    pub(super) fn update_tasks(
        &mut self,
        tasks: Vec<Task>,
        area: WorkArea,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        if self.hidden {
            return;
        }
        if self.closing {
            self.closing = false;
            self.reveal.animate_role(1.0, MotionRole::Enter, motion_policy(cx));
            self.clock.reset();
            cx.notify();
        }
        if self.tasks != tasks || self.area != area {
            if let Some((pane, request, state)) = &mut self.reply_feedback
                && let Some((_, delivery)) = tasks
                    .iter()
                    .find(|task| task.pane_id == *pane)
                    .and_then(|task| task.text_delivery)
                    .filter(|(id, _)| *id == *request)
            {
                *state = delivery;
            }
            if self.draft.as_ref().is_some_and(|draft| {
                !tasks.iter().any(|task| {
                    task.pane_id == draft.pane_id
                        && task
                            .question
                            .as_ref()
                            .is_some_and(|question| question.id == draft.request_id)
                })
            }) {
                self.draft = None;
                if !self.hovered {
                    self.hover(false, window, cx);
                }
            }
            if self.reply_feedback.is_some_and(|(pane, request, _)| {
                !tasks.iter().any(|task| {
                    task.pane_id == pane
                        && matches!(
                            task.activity,
                            SidebarActivity::Attention | SidebarActivity::WaitingInput
                        )
                        && task.question.as_ref().is_none_or(|question| question.id == request)
                })
            }) {
                self.reply_feedback = None;
            }
            self.tasks = tasks;
            self.area = area;
            if self
                .peek
                .as_ref()
                .is_some_and(|peek| !self.tasks.iter().any(|task| task.pane_id == peek.pane_id))
            {
                self.clear_peek();
            }
            self.announce_question(window, cx);
            self.resize(window, cx);
            cx.notify();
        }
        self.arm_frame(window, cx);
    }

    pub(super) fn close(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) {
        if self.hidden {
            window.remove_window();
            return;
        }
        if self.closing {
            return;
        }
        self.closing = true;
        self.reveal.animate_role(0.0, MotionRole::Exit, motion_policy(cx));
        self.clock.reset();
        if self.reveal.is_active() {
            self.arm_frame(window, cx);
        } else {
            window.remove_window();
        }
    }

    fn target_size(&self) -> [f32; 2] {
        self.area.fit(if self.expanded {
            let rows =
                self.tasks
                    .iter()
                    .map(|task| {
                        72.0 + task.question.as_ref().map_or(0.0, |question| {
                            104.0 + question.choices.len().max(2) as f32 * 40.0
                        })
                    })
                    .sum::<f32>();
            let editor = if self.draft.is_some() { 120.0 } else { 0.0 };
            let preview = self
                .peek
                .as_ref()
                .map_or(0.0, |peek| 232.0 + if peek.draft.is_some() { 116.0 } else { 0.0 });
            [430.0, 104.0 + (rows + editor + preview).min(560.0)]
        } else {
            [330.0, 60.0]
        })
    }

    fn resize(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) {
        self.dimensions.animate_to(self.target_size(), MotionRole::Relocate, motion_policy(cx));
        self.clock.reset();
        self.place(window, cx);
        self.arm_frame(window, cx);
    }

    fn set_expanded(&mut self, expanded: bool, window: &mut Window, cx: &mut Context<'_, Self>) {
        if self.expanded == expanded || self.closing {
            return;
        }
        self.expanded = expanded;
        if !expanded {
            self.clear_peek();
        }
        self.resize(window, cx);
        cx.notify();
    }

    fn hover(&mut self, hovered: bool, window: &mut Window, cx: &mut Context<'_, Self>) {
        self.hovered = hovered;
        self.hover_generation = self.hover_generation.wrapping_add(1);
        if hovered {
            self.set_expanded(true, window, cx);
        } else if !self.pinned {
            let generation = self.hover_generation;
            let timer = cx.background_executor().timer(Duration::from_millis(180));
            cx.spawn_in(window, async move |view, cx| {
                timer.await;
                let _ = view.update_in(cx, |view, window, cx| {
                    // 短暂越过圆角或原生 resize 边界不触发收起，旧回调不能覆盖重新进入。
                    let editing =
                        view.draft.as_ref().is_some_and(|draft| {
                            draft.input.read(cx).focus_handle(cx).is_focused(window)
                        }) || view.peek.as_ref().and_then(|peek| peek.draft.as_ref()).is_some_and(
                            |draft| draft.input.read(cx).focus_handle(cx).is_focused(window),
                        );
                    if view.hover_generation == generation
                        && !view.hovered
                        && !view.pinned
                        && !editing
                    {
                        view.set_expanded(false, window, cx);
                    }
                });
            })
            .detach();
        }
    }

    fn place(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) {
        if self.hidden {
            return;
        }
        let geometry = self.area.geometry(self.dimensions.value(), self.reveal.value());
        if self.geometry == Some(geometry) {
            return;
        }
        self.geometry = Some(geometry);
        let hwnd = self.hwnd;
        // SetWindowPos 同步发送 WM_SIZE/WM_MOVE；离开 App/Window 的借用后再调用，
        // 否则 GPUI 的 bounds_changed 回调会因重入借用失败而保留旧 viewport。
        cx.spawn_in(window, async move |view, cx| {
            // detached 任务可能晚于窗口关闭；检查完成后释放借用，原生调用仍在借用外。
            let current = view
                .update_in(cx, |view, _, _| {
                    !view.failed && !view.hidden && view.geometry == Some(geometry)
                })
                .unwrap_or(false);
            if !current {
                return;
            }
            if let Err(error) = native::place(hwnd, geometry) {
                let _ = view.update_in(cx, |view, window, cx| {
                    view.failed = true;
                    super::retry_later(cx);
                    log::warn!("status island geometry failed: {error}");
                    window.remove_window();
                });
            }
        })
        .detach();
    }

    fn moving(&self) -> bool {
        self.dimensions.is_active() || self.reveal.is_active()
    }

    fn running(&self) -> bool {
        !self.closing && self.tasks.iter().any(|task| task.activity == SidebarActivity::Running)
    }

    fn phase(&self, cx: &App) -> f32 {
        cx.background_executor().now().saturating_duration_since(self.started).subsec_nanos() as f32
            * 1e-9
    }

    fn arm_frame(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) {
        if self.failed
            || self.hidden
            || self.pending_frame
            || (!self.moving() && (!self.running() || cx.reduce_motion()))
        {
            return;
        }
        // on_next_frame 已跟随显示帧；再加 timer 会串联等待并为每帧分配异步任务。
        self.pending_frame = true;
        let generation = self.frame_generation;
        let view = cx.weak_entity();
        window.on_next_frame(move |window, cx| {
            let _ = view.update(cx, |view, cx| {
                if view.frame_generation != generation {
                    return;
                }
                view.pending_frame = false;
                if view.hidden {
                    return;
                }
                let moving = view.moving();
                let frame = view.clock.tick();
                view.dimensions.step(frame);
                view.reveal.step(frame);
                if view.closing && !view.reveal.is_active() {
                    window.remove_window();
                    return;
                }
                if moving {
                    view.place(window, cx);
                    cx.notify();
                } else if !cx.reduce_motion() {
                    // 合成器接管或没有可见弧时停止；下一次真实重绘再探测。
                    if !window.advance_svg_rotations(view.phase(cx)) {
                        return;
                    }
                }
                view.arm_frame(window, cx);
            });
        });
    }

    fn task_row(&self, task: &Task, cx: &Context<'_, Self>) -> gpui::AnyElement {
        let theme = cx.theme();
        let language = crate::gpui_shell::config::ui_language(cx);
        let (label, color) = activity_style(task.activity, cx);
        let pane_id = task.pane_id;
        let percent = percentage(task.progress);
        let status = percent.map_or_else(
            || language.text(label).to_owned(),
            |value| format!("{} · {value}%", language.text(label)),
        );
        let mut content = v_flex()
            .flex_1()
            .min_w_0()
            .gap(px(5.0))
            .child(
                h_flex()
                    .gap(px(12.0))
                    .justify_between()
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .truncate()
                            .font_weight(FontWeight::MEDIUM)
                            .text_size(px(13.0))
                            .child(task.title.clone()),
                    )
                    .child(
                        div().flex_shrink_0().text_size(px(11.0)).text_color(color).child(status),
                    ),
            )
            .child(
                div()
                    .truncate()
                    .text_size(px(11.0))
                    .text_color(theme.muted_foreground)
                    .child(task.detail.clone()),
            );
        if let Some(value) = percent {
            content =
                content.child(div().w_full().h(px(3.0)).rounded_full().bg(theme.muted).child(
                    div().h_full().w(relative(f32::from(value) / 100.0)).rounded_full().bg(color),
                ));
        }
        let header = h_flex()
            .id(("cli-island-task", pane_id))
            .h(px(72.0))
            .flex_shrink_0()
            .px(px(12.0))
            .gap(px(12.0))
            .rounded(px(12.0))
            .cursor_pointer()
            .hover(|row| row.bg(theme.muted.opacity(0.65)))
            .active(|row| row.bg(theme.muted))
            .child(activity_icon(task.activity, self.phase(cx), cx))
            .child(content)
            .child(
                Icon::new(IconName::ChevronRight).size(px(13.0)).text_color(theme.muted_foreground),
            )
            .on_click(move |_, _, cx| {
                cx.stop_propagation();
                cx.defer(move |cx| {
                    super::super::super::focus_notification(Some(pane_id), cx);
                    super::sync(cx);
                });
            });
        let feedback = self.reply_feedback.filter(|(pane, _, _)| *pane == pane_id);
        let mut card = v_flex()
            .id(("cli-island-question", pane_id))
            .w_full()
            .flex_shrink_0()
            .rounded(px(12.0))
            .bg(theme.muted.opacity(0.35))
            .mb(px(6.0))
            .on_hover(cx.listener(move |view, hovered: &bool, window, cx| {
                view.hover_task(pane_id, *hovered, window, cx);
            }))
            .child(header);
        if let Some(question) = &task.question {
            let request_id = question.id;
            let labels = if question.choices.is_empty() {
                vec![
                    language.text(Message::CommonYes).to_owned(),
                    language.text(Message::CommonNo).to_owned(),
                ]
            } else {
                question.choices.clone()
            };
            card = card.child(
                v_flex()
                    .px(px(12.0))
                    .pb(px(12.0))
                    .gap(px(6.0))
                    .child(div().text_size(px(13.0)).mb(px(3.0)).child(question.question.clone()))
                    .children(labels.into_iter().enumerate().map(|(choice, label)| {
                        h_flex()
                            .id(("cli-island-choice", choice))
                            .min_h(px(34.0))
                            .w_full()
                            .px(px(10.0))
                            .py(px(7.0))
                            .gap(px(9.0))
                            .rounded(px(8.0))
                            .border_1()
                            .border_color(theme.border)
                            .bg(theme.popover)
                            .cursor_pointer()
                            .hover(|option| option.bg(theme.muted))
                            .active(|option| option.bg(theme.primary.opacity(0.16)))
                            .child(
                                div()
                                    .text_size(px(11.0))
                                    .text_color(theme.muted_foreground)
                                    .child((choice + 1).to_string()),
                            )
                            .child(div().flex_1().min_w_0().text_size(px(12.0)).child(label))
                            .on_click(cx.listener(move |view, _, _, cx| {
                                cx.stop_propagation();
                                view.reply(pane_id, request_id, choice, cx);
                            }))
                    })),
            );
            if let Some(draft) = self
                .draft
                .as_ref()
                .filter(|draft| draft.pane_id == pane_id && draft.request_id == request_id)
            {
                card = card.child(
                    v_flex()
                        .px(px(12.0))
                        .pb(px(12.0))
                        .gap(px(8.0))
                        .child(Input::new(&draft.input).h(px(76.0)).w_full())
                        .child(
                            h_flex()
                                .justify_end()
                                .gap(px(8.0))
                                .child(
                                    Button::new("cli-island-cancel-answer")
                                        .label(language.text(Message::CommonCancel))
                                        .small()
                                        .on_click(cx.listener(|view, _, window, cx| {
                                            view.draft = None;
                                            view.resize(window, cx);
                                            cx.notify();
                                        })),
                                )
                                .child(
                                    Button::new("cli-island-send-answer")
                                        .label(language.text(Message::CliIslandSendAnswer))
                                        .small()
                                        .primary()
                                        .disabled(draft.input.read(cx).value().trim().is_empty())
                                        .on_click(cx.listener(|view, _, window, cx| {
                                            view.submit_text(window, cx)
                                        })),
                                ),
                        ),
                );
            } else if task.text_answer {
                card = card.child(
                    div().px(px(12.0)).pb(px(12.0)).child(
                        Button::new(("cli-island-write-answer", pane_id))
                            .label(language.text(Message::CliIslandWriteAnswer))
                            .small()
                            .w_full()
                            .on_click(cx.listener(move |view, _, window, cx| {
                                view.begin_answer(pane_id, request_id, window, cx)
                            })),
                    ),
                );
            }
        }
        if let Some((_, _, delivery)) = feedback {
            let (message, color) = match delivery {
                ConfirmationDelivery::Pending => {
                    (Message::CliIslandSendingAnswer, theme.muted_foreground)
                },
                ConfirmationDelivery::Sent => (Message::CliIslandAnswerSent, theme.success),
                ConfirmationDelivery::Expired => {
                    (Message::CommonConfirmationExpired, theme.warning)
                },
            };
            card = card.child(
                div()
                    .px(px(12.0))
                    .pb(px(10.0))
                    .text_size(px(11.0))
                    .text_color(color)
                    .child(language.text(message)),
            );
        }
        if let Some(peek) = self.peek.as_ref().filter(|peek| peek.pane_id == pane_id) {
            card = card.child(self.peek_content(peek, task.question.is_none(), cx));
        }
        card.into_any_element()
    }

    fn reply(&mut self, pane_id: u64, request_id: u64, choice: usize, cx: &mut Context<'_, Self>) {
        // 不走通知的还原窗口入口；选项点击保留前台应用，终端会再次校验当前请求。
        let accepted =
            super::super::super::notification_view(pane_id, cx).is_some_and(|terminal| {
                terminal.update(cx, |terminal, cx| terminal.answer_choice(request_id, choice, cx))
            });
        self.reply_feedback = Some((
            pane_id,
            request_id,
            if accepted { ConfirmationDelivery::Sent } else { ConfirmationDelivery::Expired },
        ));
        if let Some(task) = self.tasks.iter_mut().find(|task| task.pane_id == pane_id)
            && task.question.as_ref().is_some_and(|question| question.id == request_id)
        {
            task.question = None;
        }
        cx.notify();
        cx.defer(super::sync);
    }

    fn begin_answer(
        &mut self,
        pane_id: u64,
        request_id: u64,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        if let Some(peek) = self.peek.as_mut() {
            peek.draft = None;
        }
        let language = crate::gpui_shell::config::ui_language(cx);
        let input = cx.new(|cx| {
            InputState::new(window, cx)
                .multi_line(true)
                .rows(2)
                .soft_wrap(true)
                .submit_on_enter(true)
                .placeholder(language.text(Message::CliIslandAnswerPlaceholder))
        });
        let subscription = cx.subscribe_in(&input, window, |view, input, event, window, cx| {
            if view.draft.as_ref().is_none_or(|draft| draft.input != *input) {
                return;
            }
            match event {
                InputEvent::PressEnter { shift: false, .. } => view.submit_text(window, cx),
                InputEvent::Blur if !view.hovered => view.hover(false, window, cx),
                InputEvent::Change => cx.notify(),
                _ => {},
            }
        });
        self.draft = Some(AnswerDraft {
            pane_id,
            request_id,
            input: input.clone(),
            _subscription: subscription,
        });
        // 仅用户明确选择输入文字时获取键盘焦点；hover 和选项点击仍不激活窗口。
        window.activate_window();
        input.update(cx, |input, cx| input.focus(window, cx));
        self.resize(window, cx);
        cx.notify();
    }

    fn submit_text(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) {
        let Some(draft) = self.draft.as_ref() else { return };
        let (pane_id, request_id) = (draft.pane_id, draft.request_id);
        let text = draft.input.read(cx).value();
        if text.trim().is_empty() {
            return;
        }
        let accepted =
            super::super::super::notification_view(pane_id, cx).is_some_and(|terminal| {
                terminal.update(cx, |terminal, cx| {
                    terminal.answer_confirmation_text(request_id, &text, cx)
                })
            });
        self.reply_feedback = Some((
            pane_id,
            request_id,
            if accepted { ConfirmationDelivery::Pending } else { ConfirmationDelivery::Expired },
        ));
        self.draft = None;
        if let Some(task) = self.tasks.iter_mut().find(|task| task.pane_id == pane_id) {
            task.question = None;
        }
        // 编辑期间已离开鼠标的计时器会被焦点挡住；提交后重新安排收起。
        if !self.hovered {
            self.hover(false, window, cx);
        }
        self.resize(window, cx);
        cx.notify();
        cx.defer(super::sync);
    }
}

impl Render for IslandView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) -> impl IntoElement {
        // Windows 的离开通知只刷新窗口，元素命中测试仍保留最后一个鼠标坐标。
        // 整个岛以原生窗口 hover 为准，避免 on_hover 卡在旧命中结果上。
        let hovered = window.is_window_hovered();
        if !self.hidden && self.hovered != hovered {
            self.hover(hovered, window, cx);
        }
        self.arm_frame(window, cx);
        let theme = cx.theme();
        let language = crate::gpui_shell::config::ui_language(cx);
        let first = self.tasks.first();
        let height = self.dimensions.value()[1];
        let showing_rows = self.expanded || height > 61.0;
        let activity = first.map_or(SidebarActivity::Idle, |task| task.activity);
        let (message, color) = activity_style(activity, cx);
        let title: gpui::SharedString = if self.expanded {
            language.text(Message::CliIslandTitle).into()
        } else {
            first.map_or_else(
                || language.text(Message::CliIslandTitle).into(),
                |task| task.title.clone(),
            )
        };
        let count =
            language.format(Message::CliIslandCount, &[("count", &self.tasks.len().to_string())]);
        let subtitle =
            if self.expanded { count } else { format!("{} · {count}", language.text(message)) };
        let mut surface = v_flex()
            .id("cli-status-island")
            .size_full()
            .overflow_hidden()
            .rounded(px(native::corner_radius(height)))
            .border_1()
            .border_color(theme.border)
            .bg(theme.popover)
            .text_color(theme.foreground)
            .font_family(crate::gpui_shell::typography::UI_FONT_FAMILY)
            .opacity(self.reveal.value())
            .on_mouse_down(
                MouseButton::Right,
                cx.listener(|view, _, window, cx| {
                    cx.stop_propagation();
                    view.hide_temporarily(window, cx);
                }),
            )
            .child(
                h_flex()
                    .id("cli-island-summary")
                    .h(px(58.0))
                    .w_full()
                    .flex_shrink_0()
                    .px(px(18.0))
                    .gap(px(12.0))
                    .cursor_pointer()
                    .hover(|header| header.bg(theme.muted.opacity(0.4)))
                    .active(|header| header.bg(theme.muted))
                    .child(activity_icon(activity, self.phase(cx), cx))
                    .child(
                        v_flex()
                            .flex_1()
                            .min_w_0()
                            .gap(px(3.0))
                            .child(
                                div()
                                    .truncate()
                                    .text_size(px(14.0))
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .child(title),
                            )
                            .child(
                                div()
                                    .truncate()
                                    .text_size(px(11.0))
                                    .text_color(color)
                                    .child(subtitle),
                            ),
                    )
                    .child(
                        div()
                            .flex_shrink_0()
                            .text_size(px(11.0))
                            .text_color(theme.muted_foreground)
                            .child(language.text(if self.pinned {
                                Message::CliIslandCollapse
                            } else {
                                Message::CliIslandPin
                            })),
                    )
                    .child(
                        Icon::new(if self.pinned {
                            IconName::ChevronUp
                        } else {
                            IconName::ChevronDown
                        })
                        .size(px(14.0))
                        .text_color(theme.muted_foreground),
                    )
                    .on_click(cx.listener(|view, _, window, cx| {
                        view.pinned = !view.pinned;
                        view.set_expanded(view.pinned, window, cx);
                        cx.notify();
                    })),
            );
        if showing_rows {
            surface = surface
                .child(div().mx(px(18.0)).h(px(1.0)).flex_shrink_0().bg(theme.border))
                .child(
                    v_flex()
                        .id("cli-island-tasks")
                        .flex_1()
                        .min_h_0()
                        .w_full()
                        .px(px(8.0))
                        .py(px(4.0))
                        .overflow_y_scroll()
                        .children(self.tasks.iter().map(|task| self.task_row(task, cx))),
                )
                .child(
                    h_flex()
                        .h(px(35.0))
                        .flex_shrink_0()
                        .px(px(20.0))
                        .w_full()
                        .text_size(px(11.0))
                        .text_color(theme.muted_foreground)
                        .justify_between()
                        .child(language.text(Message::CliIslandReturnHint))
                        .child(
                            Button::new("cli-island-hide")
                                .label(language.text(Message::CliIslandHideTemporarily))
                                .small()
                                .ghost()
                                .on_click(cx.listener(|view, _, window, cx| {
                                    view.hide_temporarily(window, cx)
                                })),
                        ),
                );
        }
        surface
    }
}

fn motion_policy(cx: &App) -> MotionPolicy {
    if cx.reduce_motion() { MotionPolicy::Off } else { MotionPolicy::Full }
}

fn percentage(progress: TaskProgress) -> Option<u8> {
    match progress {
        TaskProgress::Value(value)
        | TaskProgress::Error(Some(value))
        | TaskProgress::Paused(Some(value)) => Some(value.min(100)),
        _ => None,
    }
}

fn activity_style(activity: SidebarActivity, cx: &App) -> (Message, Hsla) {
    let theme = cx.theme();
    match activity {
        SidebarActivity::Running => (Message::CliIslandRunning, theme.primary),
        SidebarActivity::Attention => (Message::CliIslandAttention, theme.warning),
        SidebarActivity::WaitingInput => (Message::CliIslandWaiting, theme.primary),
        SidebarActivity::Failed | SidebarActivity::CommandFailed => {
            (Message::CliIslandFailed, theme.danger)
        },
        SidebarActivity::Paused => (Message::CliIslandPaused, theme.warning),
        SidebarActivity::Done => (Message::CliIslandDone, theme.primary),
        SidebarActivity::Completed => (Message::CliIslandCompleted, theme.success),
        SidebarActivity::Idle => (Message::CliIslandReady, theme.muted_foreground),
    }
}

fn activity_icon(activity: SidebarActivity, phase: f32, cx: &App) -> gpui::AnyElement {
    let (_, color) = activity_style(activity, cx);
    let icon = match activity {
        SidebarActivity::Running => {
            let (track, head) = crate::gpui_shell::theme::sidebar_spinner_colors(cx, false);
            return canvas(
                |_, _, _| {},
                move |bounds, _, window, cx| {
                    let side = window.pixel_snap(bounds.size.width.min(bounds.size.height));
                    let origin =
                        window.pixel_snap_point(bounds.center() - point(side / 2.0, side / 2.0));
                    let bounds = Bounds::new(origin, size(side, side));
                    if let Err(error) = window.paint_svg(
                        bounds,
                        "icons/nebula-spinner-track.svg".into(),
                        None,
                        TransformationMatrix::unit(),
                        track.into(),
                        cx,
                    ) {
                        log::warn!("status island spinner track: {error}");
                    }
                    // 停掉 Rust 时钟不会停止 DComp 的循环；减少动态效果时不登记旋转。
                    let arc = if cx.reduce_motion() {
                        window.paint_svg(
                            bounds,
                            "icons/nebula-spinner-arc.svg".into(),
                            None,
                            TransformationMatrix::unit(),
                            head.into(),
                            cx,
                        )
                    } else {
                        window.paint_rotating_svg(
                            bounds,
                            "icons/nebula-spinner-arc.svg".into(),
                            head.into(),
                            phase,
                            cx,
                        )
                    };
                    if let Err(error) = arc {
                        log::warn!("status island spinner arc: {error}");
                    }
                },
            )
            .size(px(18.0))
            .flex_shrink_0()
            .into_any_element();
        },
        SidebarActivity::Attention | SidebarActivity::WaitingInput => {
            return gpui::svg()
                .path("icons/nebula-waiting-hand.svg")
                .size(px(18.0))
                .flex_shrink_0()
                .text_color(color)
                .into_any_element();
        },
        SidebarActivity::Failed => IconName::CircleX,
        SidebarActivity::CommandFailed => IconName::TriangleAlert,
        SidebarActivity::Paused => IconName::Pause,
        SidebarActivity::Completed => IconName::Check,
        SidebarActivity::Done | SidebarActivity::Idle => {
            return h_flex()
                .size(px(18.0))
                .justify_center()
                .child(div().size(px(7.0)).rounded_full().bg(color))
                .into_any_element();
        },
    };
    Icon::new(icon).size(px(18.0)).text_color(color).into_any_element()
}
