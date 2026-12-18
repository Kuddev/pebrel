use super::*;
use crate::display::color::Rgb;

fn parse(params: Value) -> Result<RuntimeCommand, ApiError> {
    RuntimeCommand::from_request(&ApiRequest::new("token".into(), "tab.color", params))
}

#[test]
fn tab_color_accepts_six_hex_digits_with_or_without_hash() {
    for color in ["#FfFfFf", "ffffff"] {
        assert!(matches!(
            parse(json!({ "window_id": 7, "tab_index": 2, "color": color })),
            Ok(RuntimeCommand::ColorTab { window_id: Some(7), tab_index: 2, color: Some(rgb) })
                if rgb == Rgb::new(0xff, 0xff, 0xff)
        ));
    }
    assert!(matches!(
        parse(json!({ "tab_index": 0, "color": "#56b6c2" })),
        Ok(RuntimeCommand::ColorTab { window_id: None, color: Some(rgb), .. })
            if rgb == Rgb::new(0x56, 0xb6, 0xc2)
    ));
}

#[test]
fn tab_color_null_clears_but_the_field_is_required() {
    assert!(matches!(
        parse(json!({ "tab_index": 0, "color": null })),
        Ok(RuntimeCommand::ColorTab { color: None, .. })
    ));
    // An omitted color would make a typo silently clear the label.
    assert!(parse(json!({ "tab_index": 0 })).is_err());
}

#[test]
fn tab_color_rejects_values_the_hex_parser_would_otherwise_accept() {
    // `Rgb::from_str` takes `0x…` and `u32::from_str_radix` takes a sign.
    for color in [
        json!("0xffffff"),
        json!("#+fffff"),
        json!("+ffffff"),
        json!("#fff"),
        json!("#fffffff"),
        json!("#gggggg"),
        json!(""),
        json!("none"),
        // Six bytes but two non-ASCII characters: must not reach byte slicing.
        json!("ﬀﬀ"),
        json!(16777215),
        json!(["#ffffff"]),
    ] {
        assert!(parse(json!({ "tab_index": 0, "color": color })).is_err(), "{color} accepted");
    }
    assert!(parse(json!({ "tab_index": 0, "color": "#ffffff", "extra": 1 })).is_err());
}
