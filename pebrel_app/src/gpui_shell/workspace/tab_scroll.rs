//! 侧栏 TABS 列表的整行滚动（旧壳 `chrome_tab_layout` + `nebula_tabs_scroll`）。
//!
//! 标签多到超出侧栏剩余高度时，只画一个连续窗口，右侧贴覆盖式 thumb
//! （`overlay_scrollbar`）：不占行宽、不压状态徽章。滚轮按整行步进；thumb
//! 仅在列表悬停或拖拽时绘制；连续滚动按实际距离累计，不放大惯性尾段。

use gpui::prelude::FluentBuilder as _;
use gpui::{
    AppContext as _, Bounds, Context, InteractiveElement as _, IntoElement as _, MouseButton,
    MouseDownEvent, ParentElement as _, Pixels, Point, ScrollWheelEvent,
    StatefulInteractiveElement as _, Styled as _, Window, canvas, div, px,
};

use crate::gpui_shell::prelude::*;
use crate::scrollbar::{self, OverlayScrollbar};

use pebrel_settings::DensityName;

use super::NebulaWorkspace;

pub(super) fn tab_row_height(density: DensityName) -> f32 {
    match density {
        DensityName::Standard => 34.0,
        DensityName::Compact => crate::display::ui::tokens::control::MIN_HIT_TARGET,
    }
}

pub(super) fn tab_row_gap(density: DensityName) -> f32 {
    use crate::display::ui::tokens::space;
    match density {
        DensityName::Standard => space::XS,
        DensityName::Compact => space::XXS,
    }
}

/// 旧壳 `tab_right_pad`：给覆盖式滚动条留的恒定沟槽，出现与否都不改行宽。
pub(super) const TAB_SCROLL_GUTTER: f32 = 9.0;

/// n 行占的高度：间距只在行之间，末行后面不留。
pub(super) fn rows_h(n: usize, pitch: f32, gap: f32) -> f32 {
    if n == 0 { 0.0 } else { n as f32 * pitch - gap }
}

/// 视口里能放下几行。尚未量到高度时先展示全部，避免首帧空列表。
///
/// 与旧壳 `chrome_tab_layout` 同一条规则：不够一行就是 0，**绝不**退成
/// 一行。折叠动画若把裁剪高度写回来，强制 1 行会把整列锁成一行滚动区。
pub(super) fn visible_count(want: usize, avail_h: f32, pitch: f32, gap: f32) -> usize {
    if want == 0 {
        return 0;
    }
    if avail_h <= 1.0 {
        return want;
    }
    let mut show = want;
    while show > 0 && rows_h(show, pitch, gap) > avail_h + 0.5 {
        show -= 1;
    }
    show
}

pub(super) fn max_scroll(want: usize, show: usize) -> usize {
    want.saturating_sub(show)
}

pub(super) fn clamp_scroll(scroll: usize, max: usize) -> usize {
    scroll.min(max)
}

pub(super) fn index_visible(ix: usize, scroll: usize, show: usize) -> bool {
    show > 0 && ix >= scroll && ix < scroll + show
}

/// 激活项滚进窗口：在窗口上方则对齐窗口顶，在下方则对齐窗口底。
pub(super) fn reveal_index(ix: usize, scroll: usize, show: usize) -> usize {
    if show == 0 {
        return 0;
    }
    if ix < scroll {
        ix
    } else if ix >= scroll + show {
        ix + 1 - show
    } else {
        scroll
    }
}

#[derive(Default)]
pub(super) struct TabsScrollGesture {
    pub(super) grab: Option<f32>,
    wheel: TabsWheel,
}

/// A phased pixel gesture belongs to the region where it began. Keep its owner
/// through Ended: macOS can follow the finger release with unphased momentum.
/// Phase-less wheels acquire ownership after two consecutive same-direction
/// events in one region; isolated events remain position-routed.
#[derive(Default)]
struct TabsWheel {
    owner: Option<bool>,
    explicit_phase: bool,
    previous_region: Option<bool>,
    direction: i8,
    last_event: Option<std::time::Instant>,
    remainder: f32,
}

impl TabsWheel {
    fn accepts(
        &mut self,
        delta: gpui::ScrollDelta,
        phase: gpui::TouchPhase,
        over_tabs: bool,
    ) -> bool {
        self.accepts_at(delta, phase, over_tabs, std::time::Instant::now())
    }

    fn accepts_at(
        &mut self,
        delta: gpui::ScrollDelta,
        phase: gpui::TouchPhase,
        over_tabs: bool,
        now: std::time::Instant,
    ) -> bool {
        use gpui::{ScrollDelta, TouchPhase};
        let delta_y = match delta {
            ScrollDelta::Lines(lines) => lines.y,
            ScrollDelta::Pixels(pixels) => f32::from(pixels.y),
        };
        if phase == TouchPhase::Cancelled || !delta_y.is_finite() {
            *self = Self::default();
            return false;
        }
        // No device identity is supplied. A quiet interval separates independent
        // streams; frequent momentum keeps the previous region's ownership.
        if self.last_event.is_some_and(|last| {
            now.saturating_duration_since(last) > std::time::Duration::from_millis(250)
        }) {
            *self = Self::default();
        }
        self.last_event = Some(now);
        let direction = if delta_y > 0.0 {
            1
        } else if delta_y < 0.0 {
            -1
        } else {
            0
        };
        if phase == TouchPhase::Started {
            self.owner = Some(over_tabs);
            self.explicit_phase = true;
        } else if !self.explicit_phase && direction != 0 {
            if self.direction != 0 && direction != self.direction {
                self.owner = None;
                self.previous_region = None;
                self.remainder = 0.0;
            }
            // One event may be an isolated notch. Two events in the same region
            // establish a burst before a later event can cross the boundary.
            if self.owner.is_none()
                && self.previous_region == Some(over_tabs)
                && self.direction == direction
            {
                self.owner = Some(over_tabs);
            }
            self.previous_region = Some(over_tabs);
        }
        if direction != 0 {
            self.direction = direction;
        }
        if matches!(phase, TouchPhase::Started | TouchPhase::Ended) {
            self.remainder = 0.0;
        }
        self.owner.is_none_or(|owner| owner == over_tabs)
    }

    fn line_rows(&mut self, lines: f32) -> i32 {
        // Preserve the sidebar's one-step notch behavior, while high-resolution
        // fractional line events accumulate instead of each advancing a row.
        self.rows(lines.clamp(-1.0, 1.0), 1.0)
    }

    fn rows(&mut self, delta_y: f32, pitch: f32) -> i32 {
        if !delta_y.is_finite() {
            return 0;
        }
        self.remainder += delta_y / pitch.max(1.0);
        let rows = self.remainder.trunc() as i32;
        self.remainder -= rows as f32;
        rows.saturating_neg()
    }
}

pub(super) fn apply_wheel(scroll: usize, max: usize, rows: i32) -> usize {
    scroll.saturating_add_signed(rows as isize).min(max)
}

fn point_in_rect((rx, ry, rw, rh): (f32, f32, f32, f32), x: f32, y: f32) -> bool {
    x >= rx && y >= ry && x < rx + rw && y < ry + rh
}

fn tabs_scroll_thumb(bar: &OverlayScrollbar, color: gpui::Hsla) -> gpui::Div {
    // 滑块只负责绘制，命中由独立轨道处理；遮挡父列表会形成 hover 显隐反馈循环。
    div()
        .debug_selector(|| "sidebar-tabs-scroll-thumb".to_owned())
        .absolute()
        .left(px(bar.thumb.0))
        .top(px(bar.thumb.1))
        .w(px(bar.thumb.2))
        .h(px(bar.thumb.3))
        .rounded_full()
        .bg(color)
}

struct TabsWindow {
    scroll: usize,
    show: usize,
    max: usize,
    want: usize,
}

impl NebulaWorkspace {
    pub(super) fn tab_row_pitch(&self) -> f32 {
        tab_row_height(self.density) + tab_row_gap(self.density)
    }

    fn tabs_window(&self) -> TabsWindow {
        let want = self.tabs.len();
        let show = visible_count(
            want,
            self.tabs_viewport_h,
            self.tab_row_pitch(),
            tab_row_gap(self.density),
        );
        let max = max_scroll(want, show);
        let scroll = clamp_scroll(self.tabs_scroll, max);
        TabsWindow { scroll, show, max, want }
    }

    pub(super) fn tabs_visible_window(&self) -> (usize, usize) {
        let window = self.tabs_window();
        (window.scroll, window.show)
    }

    pub(super) fn clamp_tabs_scroll(&mut self) {
        let max = self.tabs_window().max;
        let next = clamp_scroll(self.tabs_scroll, max);
        if next != self.tabs_scroll {
            self.tabs_scroll = next;
        }
    }

    pub(super) fn reveal_active_tab(&mut self) {
        let window = self.tabs_window();
        let next = reveal_index(self.active, window.scroll, window.show);
        self.tabs_scroll = clamp_scroll(next, window.max);
        self.top_tabs_scroll.scroll_to_item(if self.settings_open {
            self.tabs.len()
        } else {
            self.active
        });
    }

    fn tabs_overlay_bar(&self) -> Option<OverlayScrollbar> {
        if self.tabs_section_collapsed {
            return None;
        }
        let window = self.tabs_window();
        if window.show == 0 || window.want <= window.show {
            return None;
        }
        let viewport =
            rows_h(window.show, self.tab_row_pitch(), tab_row_gap(self.density)).max(1.0);
        let content = rows_h(window.want, self.tab_row_pitch(), tab_row_gap(self.density));
        let width = self.tabs_list_width.max(1.0);
        let height = self.tabs_viewport_h.max(viewport);
        scrollbar::overlay_scrollbar(
            (0.0, 0.0, width, height),
            viewport,
            content,
            window.scroll as f32 * self.tab_row_pitch(),
            1.0,
        )
    }

    fn local_tabs_point(&self, position: Point<Pixels>) -> (f32, f32) {
        (
            f32::from(position.x - self.tabs_list_origin.x),
            f32::from(position.y - self.tabs_list_origin.y),
        )
    }

    fn press_tabs_scrollbar(&mut self, event: &MouseDownEvent) -> bool {
        let Some(bar) = self.tabs_overlay_bar() else { return false };
        let (x, y) = self.local_tabs_point(event.position);
        if !bar.hit_test(x, y) {
            return false;
        }
        let grab = if point_in_rect(bar.thumb, x, y) { y - bar.thumb.1 } else { bar.thumb.3 * 0.5 };
        self.tabs_scroll_gesture.grab = Some(grab);
        self.tabs_scroll = bar.target_offset(y, grab, self.tabs_window().max);
        true
    }

    fn drag_tabs_scrollbar_to(&mut self, position: Point<Pixels>) -> bool {
        let Some(grab) = self.tabs_scroll_gesture.grab else { return false };
        let Some(bar) = self.tabs_overlay_bar() else { return false };
        let (_, y) = self.local_tabs_point(position);
        let next = bar.target_offset(y, grab, self.tabs_window().max);
        if next == self.tabs_scroll {
            return false;
        }
        self.tabs_scroll = next;
        true
    }

    fn end_tabs_scrollbar_drag(&mut self) -> bool {
        self.tabs_scroll_gesture.grab.take().is_some()
    }

    fn on_tabs_wheel(
        &mut self,
        event: &ScrollWheelEvent,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let delta_y = f32::from(event.delta.pixel_delta(px(self.tab_row_pitch())).y);
        let rows = match event.delta {
            gpui::ScrollDelta::Lines(lines) => self.tabs_scroll_gesture.wheel.line_rows(lines.y),
            gpui::ScrollDelta::Pixels(_) => {
                self.tabs_scroll_gesture.wheel.rows(delta_y, self.tab_row_pitch())
            },
        };
        if rows == 0 {
            return;
        }
        let max = self.tabs_window().max;
        let next = apply_wheel(self.tabs_scroll, max, rows);
        if next != self.tabs_scroll {
            self.tabs_scroll = next;
            cx.notify();
        }
        cx.stop_propagation();
    }

    /// 列表槽：恒定右沟槽 + 覆盖 thumb + 滚轮。`items` 已是可见窗口。
    pub(super) fn wrap_tabs_scroll_list(
        &self,
        items: impl IntoIterator<Item = gpui::AnyElement>,
        cx: &mut Context<Self>,
    ) -> gpui::AnyElement {
        let bar = self.tabs_overlay_bar();
        let dragging = self.tabs_scroll_gesture.grab.is_some();
        let show_thumb = bar.is_some() && (self.tabs_list_hot || dragging);
        let workspace = cx.entity().downgrade();
        let wheel_workspace = workspace.clone();
        let thumb_color = {
            let theme = cx.theme();
            let alpha = if dragging {
                0.78
            } else if self.tabs_list_hot {
                0.64
            } else {
                0.46
            };
            theme.scrollbar_thumb.opacity(alpha)
        };

        div()
            .id("sidebar-tabs-list")
            .flex_1()
            .w_full()
            .min_h_0()
            .relative()
            .overflow_hidden()
            .pr(px(TAB_SCROLL_GUTTER))
            .on_scroll_wheel(cx.listener(Self::on_tabs_wheel))
            .on_hover(cx.listener(|this, hovered: &bool, _, cx| {
                if this.tabs_list_hot != *hovered {
                    this.tabs_list_hot = *hovered;
                    this.tabs_scroll_gesture.wheel.remainder = 0.0;
                    cx.notify();
                }
            }))
            .child(
                canvas(
                    move |bounds, _, cx| {
                        let _ = workspace.update(cx, |this, cx| {
                            this.remember_tabs_list_bounds(bounds, cx);
                        });
                    },
                    move |bounds, _, window, _| {
                        let workspace = wheel_workspace.clone();
                        window.on_mouse_event(move |event: &ScrollWheelEvent, phase, _, cx| {
                            if phase != gpui::DispatchPhase::Capture {
                                return;
                            }
                            let _ = workspace.update(cx, |this, cx| {
                                if !this.tabs_scroll_gesture.wheel.accepts(
                                    event.delta,
                                    event.touch_phase,
                                    bounds.contains(&event.position),
                                ) {
                                    cx.stop_propagation();
                                }
                            });
                        });
                    },
                )
                .absolute()
                .size_full(),
            )
            .child(v_flex().w_full().gap(px(tab_row_gap(self.density))).children(items))
            .when_some(bar.filter(|_| show_thumb), |list, bar| {
                list.child(tabs_scroll_thumb(&bar, thumb_color))
            })
            .when_some(bar, |list, bar| {
                list.child(
                    div()
                        .id("sidebar-tabs-scrollbar")
                        .absolute()
                        .left(px(bar.hit.0))
                        .top(px(bar.hit.1))
                        .w(px(bar.hit.2))
                        .h(px(bar.hit.3))
                        .cursor_pointer()
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(|this, event: &MouseDownEvent, _, cx| {
                                if this.press_tabs_scrollbar(event) {
                                    cx.stop_propagation();
                                    cx.notify();
                                }
                            }),
                        ),
                )
            })
            .into_any_element()
    }

    fn remember_tabs_list_bounds(&mut self, bounds: Bounds<Pixels>, cx: &mut Context<Self>) {
        let h = f32::from(bounds.size.height);
        let w = f32::from(bounds.size.width);
        let origin = bounds.origin;
        let height_changed = (self.tabs_viewport_h - h).abs() > 0.5;
        let width_changed = (self.tabs_list_width - w).abs() > 0.5;
        self.tabs_list_origin = origin;
        if !height_changed && !width_changed {
            return;
        }
        // 折叠中/已折叠：裁剪高度不是 `tabs_avail`。写回去会让
        // `visible_count` 按 20–40px 算出 0/1 行，展开后整列锁死。
        if !self.tabs_section_collapsed
            && !self.tabs_fold_frozen
            && h >= tab_row_height(self.density)
        {
            self.tabs_viewport_h = h;
        }
        self.tabs_list_width = w;
        self.clamp_tabs_scroll();
        cx.notify();
    }

    pub(super) fn tabs_scrollbar_drag_overlay(
        &self,
        cx: &mut Context<Self>,
    ) -> Option<gpui::AnyElement> {
        if self.tabs_scroll_gesture.grab.is_none() {
            return None;
        }
        Some(
            div()
                .absolute()
                .inset_0()
                .occlude()
                .on_mouse_move(cx.listener(|this, event: &gpui::MouseMoveEvent, _, cx| {
                    if this.drag_tabs_scrollbar_to(event.position) {
                        cx.notify();
                    }
                }))
                .on_mouse_up(
                    MouseButton::Left,
                    cx.listener(|this, _, _, cx| {
                        if this.end_tabs_scrollbar_drag() {
                            cx.notify();
                        }
                    }),
                )
                .into_any_element(),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::{
        TabsWheel, apply_wheel, clamp_scroll, index_visible, max_scroll, reveal_index, rows_h,
        visible_count,
    };

    #[test]
    fn compact_rows_fit_more_tabs_without_shrinking_hit_targets() {
        use super::{DensityName, tab_row_gap, tab_row_height};
        for (density, expected_height, expected_show) in
            [(DensityName::Standard, 34.0, 2), (DensityName::Compact, 32.0, 3)]
        {
            let height = tab_row_height(density);
            let gap = tab_row_gap(density);
            let pitch = height + gap;
            assert_eq!(height, expected_height);
            assert!(height >= crate::display::ui::tokens::control::MIN_HIT_TARGET);
            assert_eq!(rows_h(1, pitch, gap), height);
            let show = visible_count(10, 104.0, pitch, gap);
            assert_eq!(show, expected_show);
            assert_eq!(reveal_index(9, 0, show), max_scroll(10, show));
        }
    }

    const PITCH: f32 = 42.0;
    const GAP: f32 = 8.0;

    #[test]
    fn row_height_drops_the_trailing_gap() {
        assert_eq!(rows_h(0, PITCH, GAP), 0.0);
        assert_eq!(rows_h(1, PITCH, GAP), 34.0);
        assert_eq!(rows_h(3, PITCH, GAP), 3.0 * PITCH - GAP);
    }

    #[test]
    fn visible_count_fits_whole_rows_into_the_band() {
        // 100px 放下 2 行（76px），放不下 3 行（118px）。
        assert_eq!(visible_count(10, 100.0, PITCH, GAP), 2);
        assert_eq!(visible_count(2, 100.0, PITCH, GAP), 2);
        assert_eq!(visible_count(10, 0.0, PITCH, GAP), 10);
        assert_eq!(visible_count(0, 100.0, PITCH, GAP), 0);
        // 旧壳：不够一行就是 0，不能退成「一行滚动区」。
        assert_eq!(visible_count(10, 20.0, PITCH, GAP), 0);
    }

    #[test]
    fn scrollbar_only_exists_when_the_window_overflows() {
        assert_eq!(max_scroll(10, 10), 0);
        assert_eq!(max_scroll(10, 3), 7);
        assert_eq!(clamp_scroll(9, 7), 7);
        assert!(!index_visible(0, 2, 3));
        assert!(index_visible(2, 2, 3));
        assert!(index_visible(4, 2, 3));
        assert!(!index_visible(5, 2, 3));
    }

    #[test]
    fn activating_a_scrolled_out_tab_moves_the_window() {
        assert_eq!(reveal_index(0, 2, 3), 0);
        assert_eq!(reveal_index(3, 2, 3), 2);
        assert_eq!(reveal_index(9, 0, 3), 7);
    }

    #[test]
    fn wheel_steps_one_row_and_clamps() {
        let mut wheel = TabsWheel::default();
        assert_eq!(wheel.rows(12.0, 12.0), -1);
        assert_eq!(wheel.rows(-36.0, 12.0), 3);
        assert_eq!(wheel.rows(0.0, 12.0), 0);
        assert_eq!(apply_wheel(0, 5, -1), 0);
        assert_eq!(apply_wheel(5, 5, 1), 5);
        assert_eq!(apply_wheel(2, 5, 1), 3);
    }

    #[test]
    fn tiny_pixel_tail_does_not_become_one_row_per_event() {
        let mut wheel = TabsWheel::default();
        let rows: i32 = (0..100).map(|_| wheel.rows(-0.125, 40.0)).sum();
        assert_eq!(rows, 0);
        assert_eq!(wheel.rows(-27.5, 40.0), 1);
        assert_eq!(wheel.rows(f32::NAN, 40.0), 0);
    }

    #[test]
    fn phased_gesture_cannot_cross_into_or_out_of_tabs() {
        use gpui::{ScrollDelta, TouchPhase, point, px};
        let pixels = ScrollDelta::Pixels(point(px(0.0), px(-800.0)));
        let mut wheel = TabsWheel::default();
        for starts_over_tabs in [false, true] {
            assert!(wheel.accepts(pixels, TouchPhase::Started, starts_over_tabs));
            assert!(!wheel.accepts(pixels, TouchPhase::Moved, !starts_over_tabs));
            assert!(!wheel.accepts(pixels, TouchPhase::Ended, !starts_over_tabs));
            assert!(!wheel.accepts(pixels, TouchPhase::Moved, !starts_over_tabs));
            assert!(wheel.accepts(pixels, TouchPhase::Moved, starts_over_tabs));
        }
    }

    #[test]
    fn phase_less_wheels_remain_position_routed() {
        use gpui::{ScrollDelta, TouchPhase, point, px};
        let pixels = ScrollDelta::Pixels(point(px(0.0), px(-40.0)));
        let lines = ScrollDelta::Lines(point(0.0, -1.0));
        let mut wheel = TabsWheel::default();
        assert!(wheel.accepts(pixels, TouchPhase::Moved, true));
        assert!(wheel.accepts(pixels, TouchPhase::Moved, false));
        assert!(wheel.accepts(pixels, TouchPhase::Started, false));
        assert!(wheel.accepts_at(
            lines,
            TouchPhase::Moved,
            true,
            std::time::Instant::now() + std::time::Duration::from_millis(251),
        ));
        assert_eq!(wheel.rows(-40.0, 40.0), 1);
        assert!(wheel.accepts(pixels, TouchPhase::Started, true));
        assert_eq!(wheel.remainder, 0.0);
    }

    #[test]
    fn immediate_momentum_stays_owned_but_a_quiet_interval_releases_it() {
        use gpui::{ScrollDelta, TouchPhase, point, px};
        use std::time::{Duration, Instant};
        let pixels = ScrollDelta::Pixels(point(px(0.0), px(-800.0)));
        let mut wheel = TabsWheel::default();
        let start = Instant::now();
        assert!(wheel.accepts_at(pixels, TouchPhase::Started, false, start));
        assert!(wheel.accepts_at(
            pixels,
            TouchPhase::Ended,
            false,
            start + Duration::from_millis(10)
        ));
        for elapsed in [20, 120, 240, 360] {
            assert!(!wheel.accepts_at(
                pixels,
                TouchPhase::Moved,
                true,
                start + Duration::from_millis(elapsed)
            ));
        }
        // Even a long momentum stream stays owned while events keep arriving;
        // the next independent phase-less device works after the stream is quiet.
        assert!(wheel.accepts_at(
            pixels,
            TouchPhase::Moved,
            true,
            start + Duration::from_millis(611)
        ));
    }

    #[test]
    fn line_notches_stay_one_row_and_fractional_lines_accumulate() {
        let mut wheel = TabsWheel::default();
        assert_eq!(wheel.line_rows(3.0), -1);
        assert_eq!(wheel.line_rows(-3.0), 1);
        assert_eq!(wheel.line_rows(-0.25), 0);
        assert_eq!(wheel.line_rows(-0.25), 0);
        assert_eq!(wheel.line_rows(-0.5), 1);
        assert_eq!(wheel.rows(-120.0, 40.0), 3);
    }

    #[test]
    fn rapid_phase_less_bursts_do_not_transfer_between_content_and_tabs() {
        use gpui::{ScrollDelta, TouchPhase, point, px};
        use std::time::{Duration, Instant};
        for delta in
            [ScrollDelta::Lines(point(0.0, -3.0)), ScrollDelta::Pixels(point(px(0.0), px(-120.0)))]
        {
            for origin in [false, true] {
                let mut wheel = TabsWheel::default();
                let now = Instant::now();
                assert!(wheel.accepts_at(delta, TouchPhase::Moved, origin, now));
                assert!(wheel.accepts_at(
                    delta,
                    TouchPhase::Moved,
                    origin,
                    now + Duration::from_millis(10)
                ));
                assert!(!wheel.accepts_at(
                    delta,
                    TouchPhase::Moved,
                    !origin,
                    now + Duration::from_millis(20)
                ));
                assert!(!wheel.accepts_at(
                    delta,
                    TouchPhase::Moved,
                    !origin,
                    now + Duration::from_millis(30)
                ));
            }
        }
    }

    #[test]
    fn isolated_wheels_reverse_direction_idle_and_new_start_can_scroll_here() {
        use gpui::{ScrollDelta, TouchPhase, point};
        use std::time::{Duration, Instant};
        let down = ScrollDelta::Lines(point(0.0, -3.0));
        let up = ScrollDelta::Lines(point(0.0, 3.0));
        let now = Instant::now();
        let mut wheel = TabsWheel::default();
        assert!(wheel.accepts_at(down, TouchPhase::Moved, false, now));
        // A single preceding event in another region is not a captured burst.
        assert!(wheel.accepts_at(down, TouchPhase::Moved, true, now + Duration::from_millis(10)));
        assert!(wheel.accepts_at(down, TouchPhase::Moved, true, now + Duration::from_millis(20)));
        assert!(!wheel.accepts_at(down, TouchPhase::Moved, false, now + Duration::from_millis(30)));
        assert!(wheel.accepts_at(up, TouchPhase::Moved, false, now + Duration::from_millis(40)));
        assert!(wheel.accepts_at(up, TouchPhase::Moved, false, now + Duration::from_millis(50)));
        assert!(wheel.accepts_at(up, TouchPhase::Moved, true, now + Duration::from_millis(301)));
        assert!(wheel.accepts_at(
            down,
            TouchPhase::Started,
            false,
            now + Duration::from_millis(310)
        ));
    }

    #[cfg(feature = "gpui-test-support")]
    mod hover {
        use super::super::{scrollbar, tabs_scroll_thumb};
        use gpui::prelude::*;
        use gpui::{Context, MouseButton, Render, TestAppContext, Window, div, point, px};

        #[derive(Default)]
        struct ScrollHoverProbe {
            hovered: bool,
            presses: usize,
            hover_transitions: usize,
        }

        impl Render for ScrollHoverProbe {
            fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
                let bar =
                    scrollbar::overlay_scrollbar((0.0, 0.0, 200.0, 200.0), 200.0, 800.0, 0.0, 1.0)
                        .unwrap();
                div()
                    .id("tabs-hover-probe")
                    .relative()
                    .w(px(200.0))
                    .h(px(200.0))
                    .on_hover(cx.listener(|this, hovered, _, cx| {
                        if this.hovered != *hovered {
                            this.hovered = *hovered;
                            this.hover_transitions += 1;
                            // 本场景只进出列表各一次；直接拦住反馈循环，避免回归时挂住测试。
                            assert!(
                                this.hover_transitions <= 2,
                                "ancestor hover keeps oscillating"
                            );
                            cx.notify();
                        }
                    }))
                    .when(self.hovered, |list| list.child(tabs_scroll_thumb(&bar, gpui::black())))
                    .child(
                        div()
                            .id("tabs-hover-track")
                            .absolute()
                            .left(px(bar.hit.0))
                            .top(px(bar.hit.1))
                            .w(px(bar.hit.2))
                            .h(px(bar.hit.3))
                            .on_mouse_down(
                                MouseButton::Left,
                                cx.listener(|this, _, _, cx| {
                                    this.presses += 1;
                                    cx.stop_propagation();
                                }),
                            ),
                    )
            }
        }

        #[gpui::test]
        fn thumb_keeps_parent_hover_stable_and_track_clickable(cx: &mut TestAppContext) {
            let (probe, cx) = cx.add_window_view(|_, _| ScrollHoverProbe::default());
            let draw = |cx: &mut gpui::VisualTestContext| {
                cx.update(|window, cx| {
                    window.refresh();
                    window.draw(cx).clear(cx);
                });
            };
            cx.simulate_mouse_move(point(px(195.0), px(190.0)), None, Default::default());
            draw(cx);
            let thumb = cx.debug_bounds("sidebar-tabs-scroll-thumb").expect("hover shows thumb");
            cx.simulate_mouse_move(thumb.center(), None, Default::default());
            // 鼠标保持不动、连续重绘，复现遮挡父 hover 导致的显示/隐藏反馈循环。
            for frame in 0..8 {
                draw(cx);
                assert!(probe.read_with(cx, |probe, _| probe.hovered), "frame {frame}");
                assert_eq!(cx.debug_bounds("sidebar-tabs-scroll-thumb"), Some(thumb));
            }
            cx.simulate_mouse_down(thumb.center(), MouseButton::Left, Default::default());
            cx.simulate_mouse_up(thumb.center(), MouseButton::Left, Default::default());
            assert_eq!(probe.read_with(cx, |probe, _| probe.presses), 1);
            cx.simulate_mouse_move(point(px(220.0), px(100.0)), None, Default::default());
            draw(cx);
            assert!(!probe.read_with(cx, |probe, _| probe.hovered));
            assert!(cx.debug_bounds("sidebar-tabs-scroll-thumb").is_none());
        }
    }
}
