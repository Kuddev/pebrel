//! Inject only the device identity. GPUI owns focus, hit testing and dispatch.
use super::super::super::touch::{HOLD, TestTouch};
use super::*;
use std::sync::mpsc::Receiver;

fn fixture(
    cx: &mut TestAppContext,
    bytes: &[u8],
) -> (Entity<TerminalView>, VisualTestContext, Receiver<Msg>) {
    let (view, mut window, receiver) = link_fixture(cx, bytes);
    window.update(|_, cx| cx.set_global(TestTouch));
    view.update(&mut window, |view, _| view.mark_structural_resize());
    draw(&mut window);
    (view, window, receiver)
}

#[gpui::test]
fn remote_drag_mode_is_opt_in_and_cancels_an_unfinished_press(cx: &mut TestAppContext) {
    let (view, mut window, receiver) = link_fixture(cx, b"\x1b[?1049h\x1b[?1002h\x1b[?1006h");
    let start = cell(&view, &window, 2);
    let height = view.update(&mut window, |view, _| {
        assert!(!view.drag_to_scroll());
        view.set_drag_to_scroll(true);
        view.line_height
    });
    let end = start + point(px(0.0), height * 1.5);
    window.simulate_mouse_down(start, MouseButton::Left, Modifiers::default());
    window.simulate_mouse_move(end, Some(MouseButton::Left), Modifiers::default());
    window.simulate_mouse_up(end, MouseButton::Left, Modifiers::default());
    assert_eq!(input_bytes(&receiver), b"\x1b[<64;3;1M");
    window.simulate_mouse_down(start, MouseButton::Left, Modifiers::default());
    view.update(&mut window, |view, _| view.set_drag_to_scroll(false));
    window.executor().advance_clock(HOLD);
    draw(&mut window);
    assert!(view.read_with(&window, |view, _| !view.selecting && view.touch.is_none()));
    window.simulate_mouse_up(start, MouseButton::Left, Modifiers::default());
    assert!(input_bytes(&receiver).is_empty());
    window.simulate_mouse_down(start, MouseButton::Left, Modifiers::default());
    assert_eq!(input_bytes(&receiver), b"\x1b[<0;3;1M");
    window.simulate_mouse_up(start, MouseButton::Left, Modifiers::default());
    assert_eq!(input_bytes(&receiver), b"\x1b[<0;3;1m");
}

#[gpui::test]
fn pan_preserves_focus_selection_and_trackpad_remainder(cx: &mut TestAppContext) {
    let (view, mut window, receiver) = fixture(cx, &b"history\r\n".repeat(200));
    let start = cell(&view, &window, 4);
    let height = view.update(&mut window, |view, _| {
        view.scroll_px = 3.0;
        view.line_height
    });
    let end = start + point(px(1.0), height * 2.5);
    window.simulate_mouse_down(start, MouseButton::Left, Modifiers::default());
    window.update(|window, cx| assert!(!view.read(cx).focus_handle.is_focused(window)));
    window.simulate_mouse_move(end, Some(MouseButton::Left), Modifiers::default());
    window.executor().advance_clock(HOLD);
    draw(&mut window);
    window.simulate_mouse_up(end, MouseButton::Left, Modifiers::default());
    window.update(|window, cx| {
        let view = view.read(cx);
        assert!(!view.focus_handle.is_focused(window));
        assert_eq!(view.scroll_state().0, 2);
        assert_eq!(view.scroll_px, 3.0);
        assert!(view.session.as_ref().unwrap().term.lock().selection.is_none());
        assert!(!view.selecting && !view.selection_scroll_active && view.touch.is_none());
    });
    assert!(input_bytes(&receiver).is_empty());
}

#[gpui::test]
fn tui_gets_only_wheel_for_pan_and_balanced_click_for_tap(cx: &mut TestAppContext) {
    let (view, mut window, receiver) = fixture(cx, b"\x1b[?1049h\x1b[?1002h\x1b[?1006h");
    let start = cell(&view, &window, 2);
    let height = view.read_with(&window, |view, _| view.line_height);
    let end = start + point(px(0.0), height * 1.5);
    window.simulate_mouse_down(start, MouseButton::Left, Modifiers::default());
    assert!(input_bytes(&receiver).is_empty());
    window.simulate_mouse_move(end, Some(MouseButton::Left), Modifiers::default());
    window.simulate_mouse_up(end, MouseButton::Left, Modifiers::default());
    assert_eq!(input_bytes(&receiver), b"\x1b[<64;3;1M");
    window.simulate_mouse_down(start, MouseButton::Left, Modifiers::default());
    assert!(input_bytes(&receiver).is_empty());
    window.simulate_mouse_up(start, MouseButton::Left, Modifiers::default());
    assert_eq!(input_bytes(&receiver), b"\x1b[<0;3;1M\x1b[<0;3;1m");
    window.update(|window, cx| assert!(view.read(cx).focus_handle.is_focused(window)));
}

#[gpui::test]
fn hold_selects_locally_then_drag_extends_the_selection(cx: &mut TestAppContext) {
    let (view, mut window, receiver) = fixture(cx, b"\x1b[?1002h\x1b[?1006hhello world");
    let start = cell(&view, &window, 2);
    let end = cell(&view, &window, 8);
    window.simulate_mouse_down(start, MouseButton::Left, Modifiers::default());
    window.executor().advance_clock(HOLD);
    draw(&mut window);
    view.read_with(&window, |view, _| {
        assert!(view.selecting);
        assert_eq!(
            view.session.as_ref().unwrap().term.lock().selection_to_string().as_deref(),
            Some("hello")
        );
    });
    window.simulate_mouse_move(end, Some(MouseButton::Left), Modifiers::default());
    window.simulate_mouse_up(end, MouseButton::Left, Modifiers::default());
    view.read_with(&window, |view, _| {
        assert!(!view.selecting && !view.selection_scroll_active);
        assert_eq!(
            view.session.as_ref().unwrap().term.lock().selection_to_string().as_deref(),
            Some("hello world")
        );
    });
    assert!(input_bytes(&receiver).is_empty());
}

#[gpui::test]
fn outside_release_lost_button_and_hide_cancel_pending_hold(cx: &mut TestAppContext) {
    let (view, mut window, receiver) = fixture(cx, b"\x1b[?1002h\x1b[?1006h");
    let start = cell(&view, &window, 2);
    window.simulate_mouse_down(start, MouseButton::Left, Modifiers::default());
    window.simulate_mouse_up(point(start.x, px(10.0)), MouseButton::Left, Modifiers::default());
    assert!(view.read_with(&window, |view, _| view.touch.is_none()));
    window.simulate_mouse_down(start, MouseButton::Left, Modifiers::default());
    window.simulate_mouse_move(start, None, Modifiers::default());
    assert!(view.read_with(&window, |view, _| view.touch.is_none()));
    window.simulate_mouse_down(start, MouseButton::Left, Modifiers::default());
    view.update(&mut window, |view, cx| view.set_output_visible(false, cx));
    window.executor().advance_clock(HOLD);
    draw(&mut window);
    window.simulate_mouse_up(start, MouseButton::Left, Modifiers::default());
    window.update(|window, cx| {
        let view = view.read(cx);
        assert!(!view.focus_handle.is_focused(window));
        assert!(view.touch.is_none() && !view.selecting);
    });
    assert!(input_bytes(&receiver).is_empty());
}

#[gpui::test]
fn visible_scrollbar_grabs_touch_immediately(cx: &mut TestAppContext) {
    let (view, mut window, _receiver) = fixture(cx, &b"history\r\n".repeat(200));
    let thumb = view.update(&mut window, |view, _| {
        view.scrollbar_visibility = pebrel_settings::ScrollbarVisibility::Always;
        let (offset, history) = view.scroll_state();
        view.scrollbar_thumb(offset, history).unwrap().center()
    });
    window.simulate_mouse_down(thumb, MouseButton::Left, Modifiers::default());
    assert!(view.read_with(&window, |view, _| view.scrollbar_dragging() && view.touch.is_none()));
    window.simulate_mouse_up(thumb, MouseButton::Left, Modifiers::default());
    assert!(!view.read_with(&window, |view, _| view.scrollbar_dragging()));
}

#[gpui::test]
fn popup_scrollbar_keeps_its_own_drag(cx: &mut TestAppContext) {
    // Paint derives the completion query from the grid. An empty prompt would
    // correctly discard all injected candidates on the first focus redraw.
    let (view, mut window, _) = fixture(cx, b"");
    let receiver = view.update(&mut window, |view, cx| {
        let receiver = view.install_completion_test_session();
        view.ghost_enabled = true;
        view.completion_style = crate::display::CompletionStyle::Popup;
        super::super::super::startup_tests::feed(view, "❯ systemc".as_bytes());
        cx.notify();
        receiver
    });
    draw(&mut window);
    view.update(&mut window, |view, cx| {
        assert_eq!(view.suggest.screen_line, "systemc");
        // Keep the real query identity. Supply a deterministic long result list
        // instead of relying on the contents of the test machine's PATH.
        view.suggestion_task = None;
        view.suggest.finish_completion_query();
        view.suggest.completion_items = (0..20)
            .map(|index| crate::display::NebulaCompletionItem {
                label: format!("example-{index}"),
                insert: "example".into(),
                replace_chars: 0,
                replace_after_chars: 0,
                kind: crate::display::NebulaCompletionKind::History,
            })
            .collect();
        cx.notify();
    });
    draw(&mut window);
    let thumb = view.read_with(&window, |view, _| {
        let center = view
            .completion_popup_geometry()
            .unwrap()
            .scrollbar_bounds(view.origin, 20)
            .unwrap()
            .1
            .center();
        assert!(view.completion_popup_contains(center));
        assert!(view.completion_popup_scrollbar_grab(center).is_some());
        center
    });
    window.simulate_mouse_down(thumb, MouseButton::Left, Modifiers::default());
    assert!(view.read_with(&window, |view, _| {
        view.completion_viewport.scrollbar_grab.is_some() && view.touch.is_none()
    }));
    let end = thumb + point(px(0.0), px(80.0));
    window.simulate_mouse_move(end, Some(MouseButton::Left), Modifiers::default());
    assert!(view.read_with(&window, |view, _| view.completion_viewport.offset > 0));
    window.simulate_mouse_up(end, MouseButton::Left, Modifiers::default());
    assert!(view.read_with(&window, |view, _| view.completion_viewport.scrollbar_grab.is_none()));
    assert!(input_bytes(&receiver).is_empty());
}
