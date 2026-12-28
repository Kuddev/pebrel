//! The count occupies unused space on the last physical row of the first
//! record. It never changes the line's text, grid width or height.
use super::*;
use gpui_component::button::ButtonCustomVariant;

pub(super) const WIDTH: f32 = 48.0;

pub(super) fn element(
    view: &TerminalView,
    start: i64,
    row: f32,
    count: i64,
    expanded: bool,
    cx: &mut Context<TerminalView>,
) -> AnyElement {
    let count = count.to_string();
    let label = crate::gpui_shell::config::ui_language(cx).format(
        if expanded {
            Message::NativeResultRepeatCollapse
        } else {
            Message::NativeResultRepeatExpand
        },
        &[("count", &count)],
    );
    let height = view.line_height.min(px(22.0));
    let id = start as u64;
    let mut badge = div()
        .id(("terminal-repeat", id))
        .absolute()
        .left(px(12.0) + view.native_result_width() - px(WIDTH))
        .top(px(8.0) + view.line_height * row + (view.line_height - height) * 0.5)
        .w(px(WIDTH))
        .h(height)
        .rounded_full()
        .border_1()
        .border_color(gpui::rgb(0x5782a8))
        .bg(gpui::rgb(0x284866))
        .occlude()
        .child(
            Button::new(("terminal-repeat-toggle", id))
                .debug_selector(|| "terminal-repeat-toggle".into())
                .xsmall()
                .w_full()
                .h((height - px(2.0)).max(px(1.0)))
                .px_0()
                .rounded(px(11.0))
                .aria_label(label.clone())
                .tooltip(label)
                .custom(
                    ButtonCustomVariant::new(cx)
                        .foreground(gpui::rgb(0xb8e4ff).into())
                        .hover(gpui::rgb(0x335d82).into())
                        .active(gpui::rgb(0x1c3956).into()),
                )
                .child(div().text_size(px(12.0)).child(format!("×{count}")))
                .on_click(cx.listener(move |view, _, window, cx| {
                    view.native_results.toggle_repeat(start);
                    window.focus(&view.focus_handle, cx);
                    cx.notify();
                })),
        );
    for button in [MouseButton::Left, MouseButton::Middle, MouseButton::Right] {
        badge = badge
            .on_mouse_down(button, |_, _, cx| cx.stop_propagation())
            .on_mouse_up(button, |_, _, cx| cx.stop_propagation());
    }
    badge
        .on_scroll_wheel(cx.listener(|view, event, window, cx| {
            view.on_scroll(event, window, cx);
            cx.stop_propagation();
        }))
        .into_any_element()
}
