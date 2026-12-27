use super::*;
use pebrel_terminal::inline_content::Packet;

#[gpui::test]
fn shift_drag_copies_exact_tui_id_across_a_same_row_status_refresh(cx: &mut TestAppContext) {
    let (view, mut cx, receiver, proxy) = open(cx);
    let sample = "0199a213-c2a4-7cf5-8f6b-d746fbb6e86c";
    let line = format!("\x1b[?1049h\x1b[?1003h\x1b[?1006h\x1b[2J\x1b[2;1H    {sample}   idle");
    feed(&view, &mut cx, &proxy, line.as_bytes());
    draw(&mut cx);
    let (start, end) = view.read_with(&cx, |v, _| {
        let at = |col| point(v.origin.x + v.cell_width * col, v.origin.y + v.line_height * 1.5);
        (at(4.2_f32), at(39.8_f32))
    });
    let shift = Modifiers { shift: true, ..Default::default() };
    cx.simulate_mouse_down(start, MouseButton::Left, shift);
    cx.simulate_mouse_move(end, Some(MouseButton::Left), shift);
    cx.simulate_mouse_up(end, MouseButton::Left, shift);
    draw(&mut cx);
    feed(&view, &mut cx, &proxy, b"\x1b[2;41H\x1b[K   ready");
    draw(&mut cx);
    cx.simulate_keystrokes("ctrl-shift-c");
    assert_eq!(clipboard(&mut cx).as_deref(), Some(sample));
    assert!(input(&receiver).is_empty());
    // The next unmodified click still belongs to the application.
    cx.simulate_mouse_down(start, MouseButton::Left, Modifiers::default());
    cx.simulate_mouse_up(start, MouseButton::Left, Modifiers::default());
    assert!(input(&receiver).starts_with(b"\x1b[<"));
}

#[gpui::test]
fn raw_json_copies_only_the_dragged_source_with_its_original_line_endings(cx: &mut TestAppContext) {
    let (view, mut cx, receiver, proxy) = open(cx);
    let source = "{\r\n\"data\": \"广东  <&>\",\r\n\r\n  \"ok\": true\r\n}";
    let wire = format!(
        "{}\r\n{}{}",
        Packet::Begin {
            wire_id: 208,
            rows: 2,
            mime: "application/json".into(),
            title: "result.json".into(),
        }
        .encode(),
        Packet::Append { wire_id: 208, text: source.into() }.encode(),
        Packet::End { wire_id: 208, code: 0 }.encode(),
    );
    feed(&view, &mut cx, &proxy, wire.as_bytes());
    for _ in 0..6 {
        draw(&mut cx);
    }
    let bounds = cx.debug_bounds("native-result").unwrap();
    cx.simulate_mouse_move(bounds.origin + point(px(6.0), px(6.0)), None, Modifiers::default());
    draw(&mut cx);
    let raw = cx.debug_bounds("native-result-raw").unwrap();
    cx.simulate_click(raw.center(), Modifiers::default());
    draw(&mut cx);

    let body = cx.debug_bounds("native-result-raw-content").unwrap();
    let row = body.size.height / 5.0;
    let start = body.origin + point(px(8.0), row * 1.5);
    let end = body.origin + point(px(300.0), row * 3.5);
    cx.simulate_mouse_down(start, MouseButton::Left, Modifiers::default());
    cx.simulate_mouse_move(end, Some(MouseButton::Left), Modifiers::default());
    cx.simulate_mouse_up(end, MouseButton::Left, Modifiers::default());
    draw(&mut cx);
    assert!(cx.update(|window, cx| window.selected_text(cx)).contains("广东  <&>"));
    cx.simulate_keystrokes(if cfg!(target_os = "macos") { "cmd-c" } else { "ctrl-c" });
    assert_eq!(
        clipboard(&mut cx).as_deref(),
        Some("\"data\": \"广东  <&>\",\r\n\r\n  \"ok\": true")
    );
    assert!(input(&receiver).is_empty());
}
