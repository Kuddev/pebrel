use super::*;
use image::Rgba;

#[test]
fn capture_request_rejects_invalid_ids_and_server_paths() {
    let request = Request::parse(&json!({"window_id": 9, "highlight": 1})).unwrap();
    assert_eq!(request.window_id, Some(9));
    assert!(!request.changes && !request.promo && !request.english);
    for params in [
        json!({"window_id": 0}),
        json!({"highlight": 0}),
        json!({"promo": "yes"}),
        json!({"output": "anything.png"}),
        json!({"before": "prior.png"}),
        json!({"hwnd": 1}),
        json!({"pane_id": 9}),
    ] {
        assert_eq!(Request::parse(&params).unwrap_err().code, "invalid_params");
    }
}

#[test]
fn release_entries_are_scoped_and_do_not_include_contributor_lists() {
    let section = "## 1.0.0\n### English\n#### Added\n- Added `Tab`. Addresses [#1](url).\n\
                   ### 中文\n#### 修复\n- 修复输入。对应 [#1](url)。\n### Contributors\n- name\n";
    assert_eq!(entries(section, true), ["Added Tab."]);
    assert_eq!(entries(section, false), ["修复输入。"]);
}

#[test]
fn output_never_overwrites_a_baseline_or_decodes_non_png_input() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("original.png");
    let image = RgbaImage::from_pixel(8, 7, Rgba([6, 7, 8, 255]));
    save_new(&file, &encode(&image).unwrap()).unwrap();
    assert!(save_new(&file, b"not a png").is_err());
    assert_eq!(baseline(&file).unwrap(), image);
    assert!(baseline(dir.path()).is_err());
    assert!(decode(b"not a png").is_err());
}

#[cfg(feature = "gpui-shell")]
#[test]
fn raw_pixels_and_annotated_release_frames_have_distinct_contracts() {
    let frame = || crate::platform::window_capture::ClientFrame {
        width: 19,
        height: 7,
        bgra: [6, 12, 240, 255].repeat(19 * 7),
    };
    let request = Request::default();
    let raw = render(7, frame(), &request).unwrap();
    assert_eq!(raw["window_id"], 7);
    assert!(raw.get("changes").is_none());
    let bytes = STANDARD.decode(raw["png_base64"].as_str().unwrap()).unwrap();
    let pixels = decode(&bytes).unwrap();
    assert_eq!(pixels.dimensions(), (19, 7));
    assert!(pixels.pixels().all(|p| p.0 == [240, 12, 6, 255]));
    for english in [true, false] {
        let request = Request { changes: true, highlight: Some(1), english, ..Default::default() };
        let result = render(7, frame(), &request).unwrap();
        assert_eq!(result["highlight"], result["changes"][0]);
        assert!(result["highlight"].as_str().is_some_and(|s| !s.is_empty()));
        assert!(result["height"].as_u64().unwrap() > 7);
        let bad = Request { highlight: Some(usize::MAX), ..request };
        assert_eq!(render(7, frame(), &bad).unwrap_err().code, "invalid_params");
    }
}
