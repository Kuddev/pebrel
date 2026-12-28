use super::*;
use gpui::{ScrollDelta, ScrollWheelEvent, TouchPhase::*};

#[gpui::test]
fn main_scroll_cannot_take_the_left_tab_list_with_it(cx: &mut TestAppContext) {
    let (workspace, terminals, _receivers, mut window) = open_painted_workspace(&[1; 12], cx);
    window.simulate_resize(size(px(900.0), px(360.0)));
    draw(&mut window);
    let terminal = &terminals[0];
    terminal.update(&mut window, |view, cx| {
        feed(view, &b"history\r\n".repeat(180));
        view.remote_files_test_event(Event::Wakeup, cx);
    });
    workspace.update(&mut window, |ws, cx| {
        ws.tabs_scroll = 2;
        cx.notify();
    });
    draw(&mut window);
    let row = window.debug_bounds("sidebar-tab-2").unwrap().center();
    let snap = painted(terminal, &mut window);
    let content = snap.origin + point(snap.cell_size.width * 3.5, snap.cell_size.height * 3.5);
    let offset = |window: &VisualTestContext| {
        terminal.read_with(window, |view, _| {
            view.session.as_ref().unwrap().term.lock().grid().display_offset()
        })
    };
    let tabs = |window: &VisualTestContext| workspace.read_with(window, |ws, _| ws.tabs_scroll);
    let scroll = |window: &mut VisualTestContext, position, phase, dy| {
        window.simulate_event(ScrollWheelEvent {
            position,
            delta: ScrollDelta::Pixels(point(px(0.0), px(dy))),
            touch_phase: phase,
            ..Default::default()
        });
        draw(window);
    };
    window.simulate_mouse_move(content, None, Modifiers::default());
    scroll(&mut window, content, Started, 0.0);
    scroll(&mut window, content, Moved, 60.0);
    let moved = offset(&window);
    assert!(moved > 0);
    window.simulate_mouse_move(row, None, Modifiers::default());
    for phase in [Moved, Ended, Moved, Moved] {
        scroll(&mut window, row, phase, 80.0);
        assert_eq!(tabs(&window), 2);
    }
    assert_eq!(offset(&window), moved);
    scroll(&mut window, row, Started, 80.0);
    assert_eq!(tabs(&window), 1);
    assert_eq!(offset(&window), moved);

    // A press may have begun in the terminal before the first wheel event.
    window.simulate_mouse_down(content, MouseButton::Left, Modifiers::default());
    window.simulate_mouse_move(row, Some(MouseButton::Left), Modifiers::default());
    window.executor().advance_clock(Duration::from_millis(250));
    scroll(&mut window, row, Moved, -80.0);
    assert_eq!(tabs(&window), 1);
    window.simulate_mouse_up(row, MouseButton::Left, Modifiers::default());
    scroll(&mut window, row, Moved, -80.0);
    assert_eq!(tabs(&window), 2);
    assert_eq!(workspace.read_with(&window, |ws, _| ws.active), 0);
}

#[gpui::test]
fn sidebar_accumulates_small_deltas_and_releases_unphased_wheels(cx: &mut TestAppContext) {
    let (workspace, terminals, _receivers, mut window) = open_painted_workspace(&[1; 12], cx);
    window.simulate_resize(size(px(900.0), px(360.0)));
    draw(&mut window);
    let row = window.debug_bounds("sidebar-tab-0").unwrap().center();
    let pitch = workspace.read_with(&window, |ws, _| ws.tab_row_pitch());
    let send = |window: &mut VisualTestContext, position, delta, touch_phase| {
        window.simulate_event(ScrollWheelEvent {
            position,
            delta,
            touch_phase,
            ..Default::default()
        });
        draw(window);
        workspace.read_with(window, |ws, _| ws.tabs_scroll)
    };
    let notch = ScrollDelta::Lines(point(0.0, -3.0));
    let main = painted(&terminals[0], &mut window).origin + point(px(35.), px(35.));
    window.simulate_mouse_move(main, None, Modifiers::default());
    send(&mut window, main, notch, Moved);
    window.simulate_mouse_move(row, None, Modifiers::default());
    assert_eq!(send(&mut window, row, notch, Moved), 0);
    window.executor().advance_clock(Duration::from_millis(200));
    for expected in [1, 2, 2, 3, 4] {
        assert_eq!(send(&mut window, row, notch, Moved), expected);
    }
    let small = ScrollDelta::Pixels(point(px(0.0), px(pitch / 4.0)));
    assert_eq!(send(&mut window, row, small, Started), 4);
    for expected in [4, 4, 4, 3] {
        assert_eq!(send(&mut window, row, small, Moved), expected);
    }
    assert_eq!(send(&mut window, row, small, Cancelled), 3);
    assert_eq!(send(&mut window, row, notch, Moved), 4);
}
