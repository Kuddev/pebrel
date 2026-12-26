use super::*;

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
fn fenced_examples_do_not_steal_language_or_highlight_numbers() {
    let section = "## 9.1.0\n### English\n#### Added\n- Added `--before`.\n\n\
        ```text\n- ignored\n### 中文\n- 代码示例\n```\n\n\
        - Fixed a command with **two** flags\n  on separate lines. Addresses [#1](url).\n\n\
        ### 简体中文\n- 新增 `--before`。\n\n~~~\n### English\n- not a change\n~~~\n\n\
        - 修复换行。对应 [#1](url)。\n### Contributors\n- person\n";
    assert_eq!(
        entries(section, true),
        ["Added --before.", "Fixed a command with two flags on separate lines."]
    );
    assert_eq!(entries(section, false), ["新增 --before。", "修复换行。"]);
}

#[test]
fn only_top_level_changes_count_and_inline_code_is_literal() {
    let section = "### English\n- Added `Addresses [#` search.\n  - nested example\n- Improved [history](url) lookup.\n\n> - quote\n\n### 中文\n- 新增 `对应 [#` 搜索。\n";
    assert_eq!(entries(section, true), ["Added Addresses [# search.", "Improved history lookup."]);
    assert_eq!(entries(section, false), ["新增 对应 [# 搜索。"]);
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
    let pixels = image::load_from_memory(&bytes).unwrap().to_rgba8();
    assert_eq!(pixels.dimensions(), (19, 7));
    assert!(pixels.pixels().all(|p| p.0 == [240, 12, 6, 255]));
    let stats = |value: &str| value.chars().count();
    for english in [true, false] {
        let rows = entries(
            &crate::update_check::release_notes::current_version_section().unwrap(),
            english,
        );
        assert_eq!(rows.len(), 29);
        let max = rows.iter().map(|line| stats(line)).max().unwrap();
        assert!(max > 60);
        for entry in &rows {
            for width in [512, 850, 1096, 1316, 1800] {
                let mut image = RgbaImage::new(width + 112, 620);
                composition::check_caption(&mut image, entry).expect("complete release caption");
            }
        }
        let request = Request { changes: true, highlight: Some(1), english, ..Default::default() };
        let result = render(7, frame(), &request).unwrap();
        assert_eq!(result["highlight"], result["changes"][0]);
        assert!(result["highlight"].as_str().is_some_and(|s| !s.is_empty()));
        assert!(result["height"].as_u64().unwrap() > 7);
        let bad = Request { highlight: Some(usize::MAX), ..request };
        assert_eq!(render(7, frame(), &bad).unwrap_err().code, "invalid_params");
    }
}
