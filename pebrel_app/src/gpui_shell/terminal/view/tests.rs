use gpui::{FontStyle, FontWeight};

use super::{
    OutputFrameTiming, TermMode, cursor_blink_allowed, cursor_blink_silence_pauses,
    output_frame_timing, paste_line_count, paste_needs_confirmation, restart_cursor_blink_phase,
    selection_scroll_lines, typography,
};

#[cfg(feature = "gpui-test-support")]
#[gpui::test]
fn ime_end_after_focus_moves_releases_subsequent_terminal_escapes(cx: &mut gpui::TestAppContext) {
    use gpui::EntityInputHandler as _;
    use pebrel_terminal::event_loop::Msg;

    let (view, window, receiver) = super::startup_tests::open(cx);
    window.update(|window, _| window.activate_window());
    window.run_until_parked();
    let escape = gpui::KeyDownEvent {
        keystroke: gpui::Keystroke::parse("escape").unwrap(),
        is_held: false,
        prefer_character_input: false,
    };
    let writes = || {
        receiver
            .try_iter()
            .filter_map(|message| match message {
                Msg::Input(bytes) => Some(bytes.into_owned()),
                _ => None,
            })
            .collect::<Vec<_>>()
    };
    window.update(|window, cx| {
        view.update(cx, |view, cx| {
            for commit in [None, Some(""), Some("中")] {
                view.replace_and_mark_text_in_range(None, "zh", None, window, cx);
                view.on_key_down(&escape, window, cx);
                view.on_key_down(&escape, window, cx);
                assert!(writes().is_empty(), "active composition owns both Escapes");

                window.blur();
                view.replace_and_mark_text_in_range(None, "other", None, window, cx);
                assert_eq!(view.marked_text.as_deref(), Some("zh"));
                if let Some(text) = commit {
                    view.replace_text_in_range(None, text, window, cx);
                } else {
                    view.replace_and_mark_text_in_range(None, "", None, window, cx);
                }
                view.on_key_down(&escape, window, cx);
                assert!(writes().is_empty(), "no text or keys for the unfocused PTY");

                window.focus(&view.focus_handle, cx);
                view.on_key_down(&escape, window, cx);
                view.on_key_down(&escape, window, cx);
                assert_eq!(writes(), [vec![0x1b], vec![0x1b]], "late IME end: {commit:?}");
            }
        });
    });
}

#[test]
fn ime_preedit_stops_blinking_and_restores_visible_cursor() {
    assert!(!cursor_blink_allowed(true, false, true, true, true, true));

    let (mut visible, mut epoch) = (false, 7);
    assert_eq!(restart_cursor_blink_phase(&mut visible, &mut epoch), 8);
    assert!(visible);
}

/// 空闲停闪只在整段静默满 8s 后触发：阈值内照常翻转（用户盯着看时不能
/// 突然停），满阈值后断链保持常亮（静止终端归零渲染帧）。
#[test]
fn blink_silence_pauses_only_after_the_full_threshold() {
    assert!(!cursor_blink_silence_pauses(std::time::Duration::from_millis(750)));
    assert!(!cursor_blink_silence_pauses(std::time::Duration::from_secs(7)));
    assert!(!cursor_blink_silence_pauses(std::time::Duration::from_millis(7999)));
    assert!(cursor_blink_silence_pauses(std::time::Duration::from_secs(8)));
    assert!(cursor_blink_silence_pauses(std::time::Duration::from_secs(60)));
}

/// 输出驱动帧的最小间隔：首帧立即渲染；间隔内的批次并入一次尾帧（等待
/// 剩余时长），间隔外立即渲染。高频输出风暴由此收敛到 ≤125fps，尾延迟
/// 被 Trail 的等待时长封顶（≤ 8ms）。
#[test]
fn output_frames_coalesce_inside_the_minimum_interval() {
    use std::time::Duration;
    assert!(matches!(output_frame_timing(None), OutputFrameTiming::Now));
    assert!(matches!(output_frame_timing(Some(Duration::from_millis(8))), OutputFrameTiming::Now));
    assert!(matches!(output_frame_timing(Some(Duration::from_secs(1))), OutputFrameTiming::Now));
    match output_frame_timing(Some(Duration::from_millis(3))) {
        OutputFrameTiming::Trail(wait) => assert_eq!(wait, Duration::from_millis(5)),
        other => panic!("3ms 内的批次应并入尾帧，得到 {other:?}"),
    }
    assert!(matches!(
        output_frame_timing(Some(Duration::from_millis(7))),
        OutputFrameTiming::Trail(wait) if wait == Duration::from_millis(1)
    ));
}

#[test]
fn unfocused_cursor_does_not_blink_and_stays_visible() {
    assert!(!cursor_blink_allowed(true, false, true, false, false, true));
    assert!(!cursor_blink_allowed(true, false, true, false, true, false));

    let (mut visible, mut epoch) = (false, 2);
    restart_cursor_blink_phase(&mut visible, &mut epoch);
    assert!(visible);
}

#[test]
fn restoring_focus_restarts_blinking_immediately() {
    assert!(!cursor_blink_allowed(true, false, true, false, true, false));
    assert!(cursor_blink_allowed(true, false, true, false, true, true));

    let (mut visible, mut epoch) = (false, 11);
    assert_eq!(restart_cursor_blink_phase(&mut visible, &mut epoch), 12);
    assert!(visible, "restart must restore the visible phase before the next tick");
}

/// 拖选自动回滚的判据（旧壳 `update_selection_scrolling` 的数值合同）：
/// 网格内不滚，越过上边界往回滚历史、越过下边界往前滚，贴边 1 行、每远离
/// 20px 加一档，并且封顶在一屏——指针甩出窗口不该一抖到底。
#[test]
fn selection_scroll_speed_scales_with_distance_past_the_grid() {
    let (top, bottom, rows) = (100.0, 500.0, 30);
    assert_eq!(selection_scroll_lines(300.0, top, bottom, rows), 0, "网格内不滚");
    assert_eq!(selection_scroll_lines(top, top, bottom, rows), 0, "上边界本身仍在网格内");
    assert_eq!(selection_scroll_lines(top - 1.0, top, bottom, rows), 1, "刚越界＝最慢一档");
    assert_eq!(selection_scroll_lines(top - 20.0, top, bottom, rows), 2);
    assert_eq!(selection_scroll_lines(top - 40.0, top, bottom, rows), 3);
    assert_eq!(selection_scroll_lines(bottom, top, bottom, rows), -1, "底边像素属于下方");
    assert_eq!(selection_scroll_lines(bottom + 20.0, top, bottom, rows), -2);
    assert_eq!(
        selection_scroll_lines(-10_000.0, top, bottom, rows),
        rows,
        "甩到屏幕外也每 tick 最多一屏"
    );
    assert_eq!(selection_scroll_lines(10_000.0, top, bottom, rows), -rows);
}

/// 行数判据数的是「落到终端算几行」，不是 `str::lines`：CRLF 一次换行、
/// 裸 CR 也是换行（`str::lines` 会把它整段算成 1 行）、末尾那个换行不多
/// 算一行。这个值用于风险粘贴确认文案。
#[test]
fn paste_line_count_counts_terminal_rows_not_str_lines() {
    assert_eq!(paste_line_count(""), 0);
    assert_eq!(paste_line_count("one"), 1);
    assert_eq!(paste_line_count("one\n"), 1, "末尾换行不额外多算一行");
    assert_eq!(paste_line_count("a\r\nb"), 2, "CRLF 只算一次换行");
    assert_eq!(paste_line_count("a\rb\rc"), 3, "裸 CR 也是换行");
    assert_eq!(paste_line_count("a\r\nb\r\n"), 2);
}

#[test]
fn paste_confirmation_follows_execution_risk_not_volume() {
    let plain = TermMode::empty();
    assert!(!paste_needs_confirmation("echo safe", plain));
    assert!(paste_needs_confirmation("echo one\necho two", plain));
    assert!(paste_needs_confirmation("sudo cargo test", plain));
    assert!(paste_needs_confirmation("su -", plain));
    assert!(paste_needs_confirmation("echo safe\u{3}", plain));

    let many_lines = "echo safe\n".repeat(100);
    assert!(!paste_needs_confirmation(&many_lines, TermMode::BRACKETED_PASTE));
    assert!(!paste_needs_confirmation(&many_lines, TermMode::ALT_SCREEN));
}

#[cfg(feature = "gpui-test-support")]
#[gpui::test]
fn terminal_font_weight_applies_at_startup_and_on_reload_without_replacing_the_session(
    cx: &mut gpui::TestAppContext,
) {
    use pebrel_settings::{RawSettings, RuntimeSettings};

    let runtime = RuntimeSettings::from_raw(&RawSettings::from_text("font_weight=600"));
    let (view, window, _receiver) = super::startup_tests::open_with_runtime(cx, None, runtime);
    view.update(window, |view, cx| {
        let check_faces = |view: &super::TerminalView, weight: FontWeight, bold: FontWeight| {
            assert_eq!((view.font.weight, view.font.style), (weight, FontStyle::Normal));
            assert_eq!(
                (view.font_italic.weight, view.font_italic.style),
                (weight, FontStyle::Italic)
            );
            assert_eq!(view.font_bold.weight, bold);
            assert_eq!(view.font_bold_italic.weight, bold);
        };
        check_faces(view, FontWeight::SEMIBOLD, FontWeight::BLACK);
        let term = view.session.as_ref().unwrap().term.clone();

        for (regular, bold) in [
            (100.0, 400.0),
            (300.0, 600.0),
            (400.0, 700.0),
            (550.0, 850.0),
            (700.0, 900.0),
            (800.0, 900.0),
            (900.0, 900.0),
        ] {
            cx.global_mut::<super::Settings>().font_weight = regular;
            view.apply_settings(cx);
            check_faces(view, FontWeight(regular), FontWeight(bold));
        }
        assert!(std::sync::Arc::ptr_eq(&term, &view.session.as_ref().unwrap().term));
    });
}

#[test]
fn all_font_faces_explicitly_control_ligatures_without_enabling_kerning() {
    for enabled in [true, false] {
        for weight in [FontWeight::NORMAL, FontWeight::BOLD] {
            for style in [FontStyle::Normal, FontStyle::Italic] {
                let font = typography::mono_font(
                    crate::font_install::REQUIRED_FONT_FAMILY,
                    weight,
                    style,
                    enabled,
                );
                assert_eq!(
                    font.features.tag_value_list(),
                    &[
                        ("calt".to_owned(), u32::from(enabled)),
                        ("liga".to_owned(), u32::from(enabled)),
                        ("clig".to_owned(), u32::from(enabled)),
                        ("kern".to_owned(), 0),
                    ]
                );
            }
        }
    }
}

// Linux's headless platform uses the real text shaper with no display or GPU.
// GPUI's normal test context uses NoopTextSystem and cannot prove ligatures.
#[cfg(target_os = "linux")]
#[test]
fn real_bundled_font_shapes_ligatures_and_preserves_the_cached_natural_layout() {
    use crate::gpui_shell::terminal::ligatures::shape_ascii_span;
    use gpui::{Hsla, TextRun, WindowTextSystem, px};

    let app = gpui_platform::headless();
    let text_system = WindowTextSystem::new(app.text_system());
    text_system
        .add_fonts(vec![std::borrow::Cow::Borrowed(crate::font_install::REQUIRED_FONT_BYTES)])
        .unwrap();
    let run = |enabled| TextRun {
        len: 4,
        font: typography::mono_font(
            crate::font_install::REQUIRED_FONT_FAMILY,
            FontWeight::NORMAL,
            FontStyle::Normal,
            enabled,
        ),
        color: Hsla::default(),
        background_color: None,
        underline: None,
        strikethrough: None,
    };
    let glyph_ids = |line: &gpui::ShapedLine| {
        line.runs.iter().flat_map(|run| &run.glyphs).map(|glyph| glyph.id).collect::<Vec<_>>()
    };
    for sample in ["a->b", "a!=b", "a==b"] {
        let natural = text_system.shape_line(sample.into(), px(15.0), &[run(true)], None);
        let disabled = text_system.shape_line(sample.into(), px(15.0), &[run(false)], None);
        assert_ne!(glyph_ids(&natural), glyph_ids(&disabled), "real font must join {sample}");
        let before: Vec<_> =
            natural.runs.iter().flat_map(|run| &run.glyphs).map(|glyph| glyph.position).collect();
        let aligned = shape_ascii_span(&text_system, sample.into(), px(15.0), run(true), px(8.0));
        assert_eq!(glyph_ids(&aligned), glyph_ids(&natural), "keep contextual substitutions");
        assert_eq!(aligned.width, px(32.0));
        let unit = text_system.shape_line("M".into(), px(15.0), &[run(false)], None).width.as_f32();
        for delta in [-3.0_f32, 3.0] {
            let grid = (unit + delta).max(1.0);
            let spaced =
                shape_ascii_span(&text_system, sample.into(), px(15.0), run(true), px(grid));
            assert_eq!(
                glyph_ids(&spaced),
                glyph_ids(&natural),
                "{sample} must stay joined when the grid is {grid}"
            );
        }
        let last = aligned
            .runs
            .iter()
            .flat_map(|run| &run.glyphs)
            .find(|glyph| glyph.index == 3)
            .expect("cell after the ligature");
        assert_eq!(last.position.x, px(24.0));
        let cached = text_system.shape_line(sample.into(), px(15.0), &[run(true)], None);
        assert_eq!(
            before,
            cached
                .runs
                .iter()
                .flat_map(|run| &run.glyphs)
                .map(|glyph| glyph.position)
                .collect::<Vec<_>>()
        );
    }

    // 用真实 shaper 展开构造的坍缩 cluster；Linux 不解析 Monaco 的 AAT，
    // 此处只模拟它的输入布局，避免把改造字体当作 macOS 原字体的证据。
    for sample in ["fi", "fl", "fifi", "afile", "afl"] {
        let mut template = run(true);
        template.len = sample.len();
        let cached = text_system.shape_line(sample.into(), px(15.0), &[template.clone()], None);
        let before = cached
            .runs
            .iter()
            .flat_map(|r| &r.glyphs)
            .map(|g| (g.id, g.index, g.position))
            .collect::<Vec<_>>();
        let unit = text_system.shape_line("M".into(), px(15.0), &[run(false)], None).width;
        let font_id = cached.runs[0].font_id;
        let glyph = cached.runs[0].glyphs[0].clone();
        let mut glyphs = Vec::new();
        let mut byte = 0;
        while byte < sample.len() {
            let mut glyph = glyph.clone();
            glyph.index = byte;
            glyph.position.x = unit * glyphs.len() as f32;
            glyphs.push(glyph);
            byte += if sample[byte..].starts_with("fi") || sample[byte..].starts_with("fl") {
                2
            } else {
                1
            };
        }
        let layout = gpui::LineLayout {
            font_size: cached.font_size,
            width: unit * glyphs.len() as f32,
            ascent: cached.ascent,
            descent: cached.descent,
            runs: vec![gpui::ShapedRun { font_id, glyphs }],
            len: cached.len(),
        };
        let mut collapsed = cached.clone();
        *collapsed = std::sync::Arc::new(layout);
        let expanded = crate::gpui_shell::terminal::ligatures::expand_collapsed_ligatures(
            &collapsed,
            &text_system,
            px(15.0),
            &template,
        )
        .expect("constructed fi/fl cluster must expand");
        let indices =
            expanded.runs.iter().flat_map(|r| &r.glyphs).map(|g| g.index).collect::<Vec<_>>();
        assert_eq!(indices, (0..sample.len()).collect::<Vec<_>>(), "{sample}");
        assert!(expanded.runs.iter().all(|r| r.font_id == font_id));
        let after = text_system.shape_line(sample.into(), px(15.0), &[template], None);
        assert_eq!(
            before,
            after
                .runs
                .iter()
                .flat_map(|r| &r.glyphs)
                .map(|g| (g.id, g.index, g.position))
                .collect::<Vec<_>>()
        );
    }
}

#[test]
fn cell_width_mode_matches_the_legacy_grid_rounding_contract() {
    assert_eq!(
        f32::from(typography::effective_cell_width(
            10.8,
            pebrel_settings::CellWidthModeName::Compact,
            1.0,
            0.0,
        )),
        10.0
    );
    assert_eq!(
        f32::from(typography::effective_cell_width(
            10.8,
            pebrel_settings::CellWidthModeName::Relaxed,
            1.0,
            0.0,
        )),
        11.0
    );

    let compact = f32::from(typography::effective_cell_width(
        9.2,
        pebrel_settings::CellWidthModeName::Compact,
        1.5,
        0.0,
    ));
    assert!((compact - 13.0 / 1.5).abs() < f32::EPSILON);

    let relaxed = f32::from(typography::effective_cell_width(
        9.2,
        pebrel_settings::CellWidthModeName::Relaxed,
        1.5,
        0.0,
    ));
    assert!((relaxed - 14.0 / 1.5).abs() < f32::EPSILON);
}

#[test]
fn explicit_line_height_offset_is_still_measured_in_device_pixels() {
    // Preserve the offset formula, independently of the default row spacing.
    let height = typography::effective_line_height(15.0 * 1.32, 4.0, 1.5);
    assert!((f32::from(height) - 22.0).abs() < f32::EPSILON);
}

#[test]
fn default_line_height_matches_2_2_2_natural_metrics_across_dpi_and_zoom() {
    for font_size in [10.0, 13.0, 14.0, 15.0, 18.0, 24.0] {
        for scale in [1.0, 1.25, 1.5, 1.75, 2.0, 2.5] {
            for metric_ratio in [1.2, 1.32, 1.6] {
                for offset in [0.0, 4.0] {
                    let natural = font_size * metric_ratio;
                    let height = typography::effective_line_height_with_theme(
                        natural, font_size, None, offset, scale,
                    );
                    assert_eq!(height, typography::effective_line_height(natural, offset, scale));
                }
            }
        }
    }
}

#[test]
fn theme_line_height_uses_font_size_and_keeps_device_pixel_flooring() {
    // 15px * 1.5 = 22.5 logical px; at 150% DPI with a 4px device offset,
    // floor(22.5 * 1.5 + 4) = 37 device px, or 37 / 1.5 logical px.
    let height =
        typography::effective_line_height_with_theme(15.0 * 1.32, 15.0, Some(1.5), 4.0, 1.5);

    assert!((f32::from(height) - 37.0 / 1.5).abs() < f32::EPSILON);
}

#[test]
fn maple_reading_rows_restore_2_2_2_height_without_changing_columns() {
    use gpui::px;
    for (font_size, expected_device_height) in [(13.0, 29.0), (14.0, 31.0)] {
        let width = typography::effective_cell_width(
            font_size * 0.6,
            pebrel_settings::CellWidthModeName::Compact,
            1.5,
            0.0,
        );
        let height =
            typography::line_height_for_view(px(font_size), None, font_size * 1.32, 4.0, 1.5);
        assert!((height.as_f32() * 1.5 - expected_device_height).abs() < 1e-5);
        assert!(
            height > width * 2.0,
            "reading space must not be tied to character-art proportions"
        );
    }
}
