use std::time::{Duration, Instant};

use gpui::prelude::*;
use gpui::{
    App, Bounds, Context, FontWeight, Hsla, IntoElement, Render, Task as GpuiTask,
    TransformationMatrix, Window, canvas, div, point, px, relative, size,
};

use super::Task;
use crate::gpui_shell::prelude::*;
use crate::gpui_shell::terminal::view::SidebarActivity;
use crate::i18n::Message;
use crate::motion::{MotionClock, MotionPolicy, MotionRole, Tween, ValueTween};
use crate::platform::status_island::{self as native, Geometry, WorkArea};
use crate::taskbar::TaskProgress;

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
    dimensions: ValueTween<[f32; 2]>,
    reveal: Tween,
    clock: MotionClock,
    started: Instant,
    pending_frame: Option<GpuiTask<()>>,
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
            dimensions: ValueTween::new(area.fit([330.0, 60.0])),
            reveal,
            clock: MotionClock::default(),
            started: cx.background_executor().now(),
            pending_frame: None,
        }
    }

    pub(super) fn mount(&mut self, hwnd: isize, window: &mut Window, cx: &mut Context<'_, Self>) {
        self.hwnd = hwnd;
        self.place(window, cx);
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
        if self.closing {
            self.closing = false;
            self.reveal.animate_role(1.0, MotionRole::Enter, motion_policy(cx));
            self.clock.reset();
            cx.notify();
        }
        if self.tasks != tasks || self.area != area {
            self.tasks = tasks;
            self.area = area;
            self.resize(window, cx);
            cx.notify();
        }
        self.arm_frame(window, cx);
    }

    pub(super) fn close(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) {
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
            [430.0, 104.0 + self.tasks.len().min(5) as f32 * 72.0]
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
                    if view.hover_generation == generation && !view.hovered && !view.pinned {
                        view.set_expanded(false, window, cx);
                    }
                });
            })
            .detach();
        }
    }

    fn place(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) {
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
                .update_in(cx, |view, _, _| !view.failed && view.geometry == Some(geometry))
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
            || self.pending_frame.is_some()
            || (!self.moving() && (!self.running() || cx.reduce_motion()))
        {
            return;
        }
        let delay = if self.moving() { 16 } else { 33 };
        let timer = cx.background_executor().timer(Duration::from_millis(delay));
        self.pending_frame = Some(cx.spawn_in(window, async move |view, cx| {
            timer.await;
            let _ = view.update_in(cx, |_, window, cx| {
                let view = cx.weak_entity();
                window.on_next_frame(move |window, cx| {
                    let _ = view.update(cx, |view, cx| {
                        view.pending_frame = None;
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
                            // 主窗口最小化后自己的帧链已停止；岛只推进自身保留的 SVG 弧。
                            if !window.advance_svg_rotations(view.phase(cx)) {
                                // 合成器接管或没有可见弧时停止；下一次真实重绘再探测。
                                return;
                            }
                        }
                        view.arm_frame(window, cx);
                    });
                });
            });
        }));
    }

    fn task_row(&self, task: &Task, cx: &Context<'_, Self>) -> impl IntoElement {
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
        h_flex()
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
            })
    }
}

impl Render for IslandView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) -> impl IntoElement {
        // Windows 的离开通知只刷新窗口，元素命中测试仍保留最后一个鼠标坐标。
        // 整个岛以原生窗口 hover 为准，避免 on_hover 卡在旧命中结果上。
        let hovered = window.is_window_hovered();
        if self.hovered != hovered {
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
                        .child(language.text(Message::CliIslandReturnHint)),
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
