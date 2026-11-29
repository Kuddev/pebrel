use super::*;
use nebula_terminal::inline_content::Packet;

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
    cx.simulate_keystrokes(match crate::platform::Platform::current() {
        crate::platform::Platform::MacOS => "cmd-c",
        _ => "ctrl-c",
    });
    assert_eq!(
        clipboard(&mut cx).as_deref(),
        Some("\"data\": \"广东  <&>\",\r\n\r\n  \"ok\": true")
    );
    assert!(input(&receiver).is_empty());
}
