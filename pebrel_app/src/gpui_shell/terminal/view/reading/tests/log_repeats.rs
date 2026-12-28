use super::*;

const COUNT: usize = 12;
const AFTER: usize = COUNT + 1;

fn warnings(count: usize) -> String {
    (391..391 + count).map(|ms| format!("2026-12-23 20:38:35,{ms} WARN repeated log\r\n")).collect()
}

fn output(count: usize) -> String {
    format!("before\r\n{}after", warnings(count))
}

fn open_logs(
    cx: &mut TestAppContext,
) -> (Entity<TerminalView>, VisualTestContext, Receiver<Msg>, session::EventProxy) {
    let (view, mut cx, receiver, proxy) = open(cx);
    cx.update(|_, cx| cx.global_mut::<Settings>().automatic_command_views = true);
    feed(&view, &mut cx, &proxy, output(COUNT).as_bytes());
    draw(&mut cx);
    assert_visible(&view, &mut cx, 1);
    assert!(cx.debug_bounds("terminal-repeat-toggle").is_some());
    (view, cx, receiver, proxy)
}

fn assert_visible(view: &Entity<TerminalView>, cx: &mut VisualTestContext, count: usize) {
    // The paint probe concatenates glyphs and omits blank cells.
    let painted = cx.update(|_, cx| snapshot_probe::last(view.entity_id(), cx));
    assert_eq!(painted.text, output(count).split_whitespace().collect::<String>());
    view.read_with(cx, |view, _| {
        let projection = view.native_results.projection.borrow();
        for row in 0..=AFTER {
            assert_eq!(projection.covers(row), (count + 1..AFTER).contains(&row), "row {row}");
        }
        assert_eq!(projection.row(AFTER as f32), (count + 1) as f32);
    });
}

#[gpui::test]
fn folding_starts_at_the_fourth_consecutive_warning(cx: &mut TestAppContext) {
    let (view, mut cx, receiver, proxy) = open(cx);
    cx.update(|_, cx| cx.global_mut::<Settings>().automatic_command_views = true);
    let separated = format!("{}break\r\n{}", warnings(3), warnings(3));
    feed(&view, &mut cx, &proxy, separated.as_bytes());
    draw(&mut cx);
    assert!(cx.debug_bounds("terminal-repeat-toggle").is_none());

    feed(&view, &mut cx, &proxy, b"2026-12-23 20:38:35,394 WARN repeated log\r\n");
    draw(&mut cx);
    assert!(cx.debug_bounds("terminal-repeat-toggle").is_some());
    view.read_with(&cx, |view, _| {
        let projection = view.native_results.projection.borrow();
        for row in 0..8 {
            assert_eq!(projection.covers(row), row >= 5, "row {row}");
        }
        assert_eq!(projection.row(8.0), 5.0);
    });
    assert!(input(&receiver).is_empty());
}

#[gpui::test]
fn repeat_pill_toggles_twelve_warnings_in_place(cx: &mut TestAppContext) {
    let (view, mut cx, receiver, _) = open_logs(cx);
    let pill = cx.debug_bounds("terminal-repeat-toggle").expect("×12 repeat control");
    view.read_with(&cx, |view, _| {
        let text_width = view.cell_width * warnings(1).trim_end().len() as f32;
        assert!(pill.left() >= view.origin.x + text_width);
        let first = view.origin.y + view.line_height;
        assert!((first..first + view.line_height).contains(&pill.center().y));
    });
    cx.simulate_mouse_move(pill.center(), None, Modifiers::default());
    draw(&mut cx);
    cx.simulate_click(pill.center(), Modifiers::default());
    draw(&mut cx);
    assert_visible(&view, &mut cx, COUNT);

    let collapse = cx.debug_bounds("terminal-repeat-toggle").expect("collapse control");
    cx.simulate_click(collapse.center(), Modifiers::default());
    draw(&mut cx);
    assert_visible(&view, &mut cx, 1);
    assert!(cx.debug_bounds("terminal-repeat-toggle").is_some());
    assert!(input(&receiver).is_empty());
}

#[gpui::test]
fn dragging_to_the_next_visible_row_copies_every_original_warning(cx: &mut TestAppContext) {
    let (view, mut cx, receiver, _) = open_logs(cx);
    let (start, end) = view.read_with(&cx, |view, _| {
        // Hit the third visible row independently of the projection under test.
        let start = view.origin + point(view.cell_width * 0.25, view.line_height * 0.5);
        let end = view.origin + point(view.cell_width * 4.75, view.line_height * 2.5);
        assert_eq!(view.grid_point(end).0, TermPoint::new(Line(AFTER as i32), Column(4)));
        (start, end)
    });
    cx.simulate_mouse_down(start, MouseButton::Left, Modifiers::default());
    cx.simulate_mouse_move(end, Some(MouseButton::Left), Modifiers::default());
    cx.simulate_mouse_up(end, MouseButton::Left, Modifiers::default());
    draw(&mut cx);
    cx.simulate_keystrokes("ctrl-shift-c");
    assert_eq!(clipboard(&mut cx).unwrap(), output(COUNT).replace("\r\n", "\n"));
    assert!(input(&receiver).is_empty());
}

#[gpui::test]
fn disabling_automatic_views_or_opening_search_reveals_the_group(cx: &mut TestAppContext) {
    let (view, mut cx, receiver, _) = open_logs(cx);
    cx.update(|_, cx| cx.global_mut::<Settings>().automatic_command_views = false);
    draw(&mut cx);
    assert_visible(&view, &mut cx, COUNT);
    assert!(cx.debug_bounds("terminal-repeat-toggle").is_none());

    cx.update(|_, cx| cx.global_mut::<Settings>().automatic_command_views = true);
    draw(&mut cx);
    assert_visible(&view, &mut cx, 1);
    cx.simulate_keystrokes("ctrl-shift-h");
    draw(&mut cx);
    assert!(cx.debug_bounds("terminal-reading-overlay").is_some());
    assert_visible(&view, &mut cx, COUNT);
    assert!(cx.debug_bounds("terminal-repeat-toggle").is_none());

    cx.simulate_keystrokes("escape");
    draw(&mut cx);
    assert_visible(&view, &mut cx, 1);
    assert!(cx.debug_bounds("terminal-repeat-toggle").is_some());
    assert!(input(&receiver).is_empty());
}

#[gpui::test]
fn identical_output_on_the_alternate_screen_stays_unfolded(cx: &mut TestAppContext) {
    let (view, mut cx, receiver, proxy) = open_logs(cx);
    let alternate = format!("\x1b[?1049h\x1b[H{}", output(COUNT));
    feed(&view, &mut cx, &proxy, alternate.as_bytes());
    draw(&mut cx);
    assert_visible(&view, &mut cx, COUNT);
    assert!(cx.debug_bounds("terminal-repeat-toggle").is_none());

    feed(&view, &mut cx, &proxy, b"\x1b[?1049l");
    draw(&mut cx);
    assert_visible(&view, &mut cx, 1);
    assert!(cx.debug_bounds("terminal-repeat-toggle").is_some());
    assert!(input(&receiver).is_empty());
}
