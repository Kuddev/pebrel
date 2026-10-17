//! 真实事件派发验证手势所有权；不把直接调用模型等同于命中测试。
use super::*;

#[gpui::test]
fn shift_before_tui_start_does_not_grant_future_mouse_bypass(cx: &mut TestAppContext) {
    let (view, mut cx, receiver, proxy) = open(cx);
    let at = point_in_grid(&view, &cx);
    let shift = Modifiers { shift: true, ..Modifiers::default() };
    cx.simulate_mouse_down(at, MouseButton::Middle, shift);
    cx.simulate_mouse_up(at, MouseButton::Middle, shift);
    draw(&mut cx);
    assert!(view.read_with(&cx, |view, _| view.reading.auto_scroll.active()));
    feed(&view, &mut cx, &proxy, b"\x1b[?1000h");
    draw(&mut cx);
    assert!(!view.read_with(&cx, |view, _| view.reading.auto_scroll.active()));
    assert!(input(&receiver).is_empty());
}

#[gpui::test]
fn ime_text_input_cancels_local_scroll_and_still_reaches_terminal(cx: &mut TestAppContext) {
    let (view, mut cx, receiver, _) = open(cx);
    let at = point_in_grid(&view, &cx);
    cx.simulate_mouse_down(at, MouseButton::Middle, Modifiers::default());
    cx.simulate_mouse_up(at, MouseButton::Middle, Modifiers::default());
    draw(&mut cx);
    assert!(view.read_with(&cx, |view, _| view.reading.auto_scroll.active()));
    cx.simulate_input("中");
    assert!(!view.read_with(&cx, |view, _| view.reading.auto_scroll.active()));
    assert_eq!(input(&receiver), "中".as_bytes());
}

fn point_in_grid(view: &Entity<TerminalView>, cx: &VisualTestContext) -> Point<Pixels> {
    view.read_with(cx, |view, _| view.origin + point(view.cell_width * 2.0, view.line_height * 5.0))
}
fn wheel(cx: &mut VisualTestContext, position: Point<Pixels>) {
    cx.simulate_event(ScrollWheelEvent {
        position,
        delta: gpui::ScrollDelta::Pixels(point(px(0.0), px(20.0))),
        modifiers: Modifiers::default(),
        touch_phase: gpui::TouchPhase::Moved,
    });
}

#[gpui::test]
fn explicit_search_overlay_blocks_right_middle_motion_and_wheel(cx: &mut TestAppContext) {
    let (view, mut cx, receiver, proxy) = open(cx);
    feed(&view, &mut cx, &proxy, b"\x1b[?1003h\x1b[?1006h");
    cx.update(|window, cx| view.update(cx, |view, cx| view.open_reading(false, window, cx)));
    draw(&mut cx);
    let at = cx.debug_bounds("terminal-reading-overlay").unwrap().center();
    for button in [MouseButton::Right, MouseButton::Middle] {
        cx.simulate_mouse_down(at, button, Modifiers::default());
        cx.simulate_mouse_up(at, button, Modifiers::default());
    }
    cx.simulate_mouse_move(at, None, Modifiers::default());
    wheel(&mut cx, at);
    assert!(input(&receiver).is_empty());
    assert!(!view.read_with(&cx, |view, _| view.reading.auto_scroll.active()));
}

#[gpui::test]
fn wheel_cancels_latched_scrolling_and_exit_clears_pending_feedback(cx: &mut TestAppContext) {
    let (view, mut cx, _, _) = open(cx);
    let at = point_in_grid(&view, &cx);
    cx.simulate_mouse_down(at, MouseButton::Middle, Modifiers::default());
    cx.simulate_mouse_up(at, MouseButton::Middle, Modifiers::default());
    draw(&mut cx);
    assert!(view.read_with(&cx, |view, _| view.reading.auto_scroll.active()));
    wheel(&mut cx, at);
    assert!(!view.read_with(&cx, |view, _| view.reading.auto_scroll.active()));
    cx.update(|window, cx| view.update(cx, |view, cx| view.open_reading(false, window, cx)));
    view.update(&mut cx, |view, cx| {
        let panel = view.reading.panel.as_mut().unwrap();
        panel.running = true;
        panel.feedback.update(cx, |feedback, cx| feedback.mark_pending(cx));
        view.process_event(TermEvent::Exit, cx);
    });
    assert!(view.read_with(&cx, |view, cx| {
        let panel = view.reading.panel.as_ref().unwrap();
        !panel.running && !panel.feedback.read(cx).is_pending()
    }));
}

#[gpui::test]
fn local_cancellation_does_not_release_application_middle_and_shift_up_is_paired(
    cx: &mut TestAppContext,
) {
    let (view, mut cx, receiver, proxy) = open(cx);
    feed(&view, &mut cx, &proxy, b"\x1b[?1000h\x1b[?1006h");
    let at = point_in_grid(&view, &cx);
    cx.simulate_mouse_down(at, MouseButton::Middle, Modifiers::default());
    assert!(String::from_utf8(input(&receiver)).unwrap().ends_with('M'));
    view.update(&mut cx, |view, cx| view.stop_auto_scroll(cx));
    assert!(input(&receiver).is_empty());
    cx.simulate_mouse_up(
        at,
        MouseButton::Middle,
        Modifiers { shift: true, ..Modifiers::default() },
    );
    let release = String::from_utf8(input(&receiver)).unwrap();
    assert!(release.starts_with("\x1b[<1;"));
    assert!(release.ends_with('m'));
}

#[gpui::test]
fn changed_mouse_protocol_or_screen_never_receives_old_middle_release(cx: &mut TestAppContext) {
    let (view, mut cx, receiver, proxy) = open(cx);
    let at = point_in_grid(&view, &cx);
    for change in [b"\x1b[?1000l".as_slice(), b"\x1b[?1049h"] {
        feed(&view, &mut cx, &proxy, b"\x1b[?1049l\x1b[?1000h\x1b[?1006h");
        cx.simulate_mouse_down(at, MouseButton::Middle, Modifiers::default());
        assert!(!input(&receiver).is_empty());
        feed(&view, &mut cx, &proxy, change);
        cx.simulate_mouse_up(at, MouseButton::Middle, Modifiers::default());
        assert!(input(&receiver).is_empty());
    }
}

#[gpui::test]
fn click_exiting_latched_gesture_consumes_both_edges_without_selection(cx: &mut TestAppContext) {
    let (view, mut cx, receiver, _) = open(cx);
    let at = point_in_grid(&view, &cx);
    cx.simulate_mouse_down(at, MouseButton::Middle, Modifiers::default());
    cx.simulate_mouse_up(at, MouseButton::Middle, Modifiers::default());
    draw(&mut cx);
    cx.simulate_mouse_down(at, MouseButton::Left, Modifiers::default());
    draw(&mut cx);
    cx.simulate_mouse_up(at, MouseButton::Left, Modifiers::default());
    assert!(!view.read_with(&cx, |view, _| view.selecting || view.reading.auto_scroll.active()));
    assert!(
        view.read_with(&cx, |view, _| view
            .session
            .as_ref()
            .unwrap()
            .term
            .lock()
            .selection
            .is_none())
    );
    assert!(input(&receiver).is_empty());
}
