//! 阅读交互的捕获和高亮；只在本窗格持有中键手势时注册全窗捕获。
use super::*;
use gpui::MouseDownEvent;
use gpui_component::Colorize as _;

impl TerminalElement {
    pub(super) fn capture_reading_gesture(&self, window: &mut Window, cx: &App) {
        if !self.view.read(cx).middle_capture_active() {
            return;
        }
        let view = self.view.downgrade();
        window.on_mouse_event(move |event: &MouseMoveEvent, phase, window, cx| {
            if phase == DispatchPhase::Capture
                && view
                    .update(cx, |view, cx| view.move_auto_scroll(event, window, cx))
                    .unwrap_or(false)
            {
                cx.stop_propagation();
            }
        });
        let view = self.view.downgrade();
        window.on_mouse_event(move |event: &MouseUpEvent, phase, window, cx| {
            if phase == DispatchPhase::Capture
                && view
                    .update(cx, |view, cx| view.finish_middle_capture(event, window, cx))
                    .unwrap_or(false)
            {
                cx.stop_propagation();
            }
        });
        let view = self.view.downgrade();
        window.on_mouse_event(move |event: &MouseDownEvent, phase, _, cx| {
            if phase == DispatchPhase::Capture
                && view
                    .update(cx, |view, cx| {
                        let active = view.reading.auto_scroll.active();
                        if active {
                            view.stop_auto_scroll(cx);
                            view.reading.suppressed_button = Some(event.button);
                        }
                        active
                    })
                    .unwrap_or(false)
            {
                // 退出本地手势的这一击不顺便选区、打开链接或触发 TUI 按键。
                cx.stop_propagation();
            }
        });
    }
    pub(super) fn paint_auto_scroll_indicator(
        &self,
        bounds: Bounds<Pixels>,
        window: &mut Window,
        cx: &App,
    ) {
        let Some(origin) = self.view.read(cx).reading.auto_scroll.origin() else { return };
        let Some(marker) = auto_scroll_marker_bounds(origin, bounds) else { return };
        let radius = marker.size.width.as_f32() * 0.5;
        let center = marker.center();
        window.paint_quad(fill(marker, cx.theme().border).corner_radii(px(radius)));
        window.paint_quad(
            fill(
                Bounds::new(
                    marker.origin + point(px(1.0), px(1.0)),
                    marker.size - size(px(2.0), px(2.0)),
                ),
                cx.theme().popover,
            )
            .corner_radii(px(radius - 1.0)),
        );
        let mut arrows = PathBuilder::fill();
        for direction in [-1.0, 1.0] {
            arrows.move_to(center + point(px(0.0), px(direction * radius * 0.65)));
            arrows.line_to(center + point(px(-radius * 0.3), px(direction * radius * 0.25)));
            arrows.line_to(center + point(px(radius * 0.3), px(direction * radius * 0.25)));
            arrows.close();
        }
        if let Ok(path) = arrows.build() {
            window.paint_path(path, cx.theme().foreground);
        }
    }

    pub(super) fn paint_reading_highlight(
        &self,
        bounds: Bounds<Pixels>,
        layout: &TermLayout,
        viewport_top: i64,
        window: &mut Window,
        cx: &App,
    ) {
        let view = self.view.read(cx);
        let Some(span) = view.reading.panel.as_ref().and_then(|p| p.highlight) else {
            return;
        };
        let Some(session) = &view.session else {
            return;
        };
        if session.term.lock().reading_epoch() != span.epoch {
            return;
        }
        let color = cx.theme().primary.opacity(0.30);
        for row in 0..layout.rows {
            let absolute = viewport_top + row as i64;
            if absolute < 0 {
                continue;
            }
            let line = absolute as usize;
            if line < span.start.line || line > span.end.line {
                continue;
            }
            let start =
                if line == span.start.line { span.start.column } else { 0 }.min(layout.cols);
            let end =
                if line == span.end.line { span.end.column } else { layout.cols }.min(layout.cols);
            if start >= end {
                continue;
            }
            window.paint_quad(fill(
                Bounds::new(
                    point(
                        bounds.origin.x + layout.cell_width * start as f32,
                        bounds.origin.y + layout.line_height * row as f32,
                    ),
                    size(layout.cell_width * (end - start) as f32, layout.line_height),
                ),
                color,
            ));
        }
    }
}

fn auto_scroll_marker_bounds(origin: (f32, f32), bounds: Bounds<Pixels>) -> Option<Bounds<Pixels>> {
    let radius =
        12.0_f32.min(bounds.size.width.as_f32() * 0.5).min(bounds.size.height.as_f32() * 0.5);
    if radius < 4.0 || !origin.0.is_finite() || !origin.1.is_finite() {
        return None;
    }
    let x = origin.0.clamp(
        bounds.origin.x.as_f32() + radius,
        (bounds.origin.x + bounds.size.width).as_f32() - radius,
    );
    let y = origin.1.clamp(
        bounds.origin.y.as_f32() + radius,
        (bounds.origin.y + bounds.size.height).as_f32() - radius,
    );
    Some(Bounds::new(
        point(px(x - radius), px(y - radius)),
        size(px(radius * 2.0), px(radius * 2.0)),
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn auto_scroll_marker_stays_inside_grid_without_layout_space() {
        let bounds = Bounds::new(point(px(10.0), px(20.0)), size(px(100.0), px(80.0)));
        let marker = auto_scroll_marker_bounds((-100.0, 900.0), bounds).unwrap();
        assert_eq!(marker.origin, point(px(10.0), px(76.0)));
        assert_eq!(marker.size, size(px(24.0), px(24.0)));
        assert!(auto_scroll_marker_bounds((f32::NAN, 0.0), bounds).is_none());
        assert!(auto_scroll_marker_bounds((0.0, 0.0), Bounds::default()).is_none());
    }
}
