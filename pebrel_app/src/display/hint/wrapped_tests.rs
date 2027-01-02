use super::*;
use pebrel_terminal::event::VoidListener;
use pebrel_terminal::term::{Config, test::TermSize};
use pebrel_terminal::vte::ansi::{Processor, StdSyncHandler};

fn grid(columns: usize, text: &str) -> Term<VoidListener> {
    let mut term = Term::new(Config::default(), &TermSize::new(columns, 6), VoidListener);
    Processor::<StdSyncHandler>::default().advance(&mut term, text.as_bytes());
    term
}

fn at(row: i32, col: usize) -> Point {
    Point::new(Line(row), Column(col))
}

fn check(term: &Term<VoidListener>, expected: &str, fragments: &[Match]) {
    let config = UiConfig::default();
    let ranges = visible_clickable_matches(term, &config);
    for row in 0..term.screen_lines() as i32 {
        for column in 0..term.columns() {
            let point = at(row, column);
            let linked = fragments.iter().any(|r| r.contains(&point));
            assert_eq!(
                ranges.iter().any(|r| r.contains(&point)),
                linked,
                "dash: {point:?} {expected}"
            );
        }
    }
    for fragment in fragments {
        for point in [*fragment.start(), *fragment.end()] {
            let hit = highlighted_at_with_mouse_override(
                term,
                &config,
                point,
                ModifiersState::CONTROL,
                true,
            )
            .unwrap();
            assert_eq!(hit.text(term).as_deref(), Some(expected), "click: {point:?}");
            for span in fragments {
                assert!(hit.should_highlight(*span.start(), None));
                assert!(hit.should_highlight(*span.end(), None));
            }
            for gap in [
                fragment.start().sub(term, Boundary::Grid, 1),
                fragment.end().add(term, Boundary::Grid, 1),
            ] {
                if !fragments.iter().any(|r| r.contains(&gap)) {
                    assert!(!hit.should_highlight(gap, None));
                    assert!(
                        highlighted_at(term, &config, gap, ModifiersState::CONTROL).is_none(),
                        "gap: {gap:?}"
                    );
                }
            }
        }
    }
}

#[test]
fn shell_wrappers_are_not_part_of_the_target() {
    for (text, expected) in [
        ("disk_usage('E:/').free)", "E:/"),
        (r#"disk_usage("E:\").free"#, r"E:\"),
        ("links['https://example.org/doc?q=1']", "https://example.org/doc?q=1"),
        ("open('https://example.org/it's_(ok)').read()", "https://example.org/it's_(ok)"),
        (r#"read("D:/O'Brien/with space (1).txt")"#, "D:/O'Brien/with space (1).txt"),
        ("open(D:/dir/file.txt,)", "D:/dir/file.txt"),
    ] {
        let start = text.find(expected).unwrap();
        check(&grid(64, text), expected, &[at(0, start)..=at(0, start + expected.len() - 1)]);
    }
}

#[test]
fn bare_web_links_exclude_only_trailing_cjk_notes() {
    for url in ["https://example.org/test", "http://example.org/a(v2)?x=1&y=2#top"] {
        for note in ["（说明）", "【说明】", "《说明》", "“说明”", "‘说明’", "【说明】."]
        {
            for width in [17, url.len() + 1, 80] {
                let end = url.len() - 1;
                check(
                    &grid(width, &format!("{url}{note}")),
                    url,
                    &[at(0, 0)..=at((end / width) as i32, end % width)],
                );
            }
        }
    }
    let url = "https://example.org/a";
    for note in
        ["(121 行)", "(121行)", "（121 行）", "【附加 说明】", "“附加 说明”", "（说明，次要）"]
    {
        for width in [17, url.len() + 1, 80] {
            let end = url.len() - 1;
            check(
                &grid(width, &format!("{url}{note}")),
                url,
                &[at(0, 0)..=at((end / width) as i32, end % width)],
            );
        }
    }
    for url in [
        "https://example.org/a(121)",
        "https://example.org/a(v2)",
        "https://example.org/a(121行)/a",
        "https://example.org/?q=(121行)",
        "https://example.org/未闭合（字",
        "https://example.org/资料（版本）/a",
        "https://example.org/%E3%80%90",
        "https://example.org/?q=【词】&page=1",
        "https://example.org/?q=【词】",
        "https://example.org/#（章节）",
    ] {
        let end = url.chars().map(|c| if c.is_ascii() { 1 } else { 2 }).sum::<usize>() - 1;
        check(&grid(80, url), url, &[at(0, 0)..=at(0, end)]);
        assert_eq!(crate::file_uri::extract_link_target(url), url);
    }
}

#[test]
fn soft_wrapped_urls_keep_internal_punctuation_and_exclude_the_closing_quote() {
    let url = "https://example.org/a(b)/file?t=x&y=2";
    let text = format!("get('{url}').read");
    for width in [11, 16, 21, 28, 42] {
        let end = 5 + url.len() - 1;
        check(&grid(width, &text), url, &[at(0, 5)..=at((end / width) as i32, end % width)]);
    }
}

#[test]
fn padded_tui_rows_activate_only_the_text_of_each_fragment() {
    let first = "  https://example.org/src/";
    let second = "  very/long/path/to/file";
    let last = "  .rs?x=1&y=2。说明";
    let term = grid(first.len(), &format!("{first}\r\n{second}\r\n{last}"));
    check(
        &term,
        "https://example.org/src/very/long/path/to/file.rs?x=1&y=2",
        &[
            at(0, 2)..=at(0, first.len() - 1),
            at(1, 2)..=at(1, second.len() - 1),
            at(2, 2)..=at(2, 12),
        ],
    );
}

#[test]
fn quoted_hard_wrapped_path_retains_spaces_and_revalidates_after_redraw() {
    let first = "  open('D:/My Project/pebrel/sr";
    let text = format!("{first}\r\n  c/long path/file (1).rs').read");
    let mut term = grid(first.len(), &text);
    check(
        &term,
        "D:/My Project/pebrel/src/long path/file (1).rs",
        &[at(0, 8)..=at(0, first.len() - 1), at(1, 2)..=at(1, 24)],
    );
    let hit =
        highlighted_at(&term, &UiConfig::default(), at(1, 4), ModifiersState::CONTROL).unwrap();
    term.grid_mut()[at(1, 2)].c = 'X';
    assert!(hit.text(&term).is_none());
}

#[test]
fn a_visible_continuation_keeps_its_scrolled_out_prefix_and_ignores_padding() {
    let first = "  https://example.org/docs/";
    let mut term = Term::new(Config::default(), &TermSize::new(first.len(), 2), VoidListener);
    let source = format!("{first}\r\n  manual/install.html\r\nnext");
    Processor::<StdSyncHandler>::default().advance(&mut term, source.as_bytes());
    assert_eq!(term.history_size(), 1);
    check(&term, "https://example.org/docs/manual/install.html", &[at(0, 2)..=at(0, 20)]);
}

#[test]
fn wrapped_targets_do_not_expand_into_distinct_records() {
    let url = "https://example.org/docs/";
    for suffix in [
        "  next command",
        "  value=42",
        "  /var/log/system.log",
        "  ../another/file.rs",
        "  mailto:person@example.org",
        "  %.2f",
        "  $PWD/src/main.rs",
    ] {
        let term = grid(url.len(), &format!("{url}\r\n{suffix}"));
        let hit =
            highlighted_at(&term, &UiConfig::default(), at(0, 2), ModifiersState::CONTROL).unwrap();
        assert_eq!(hit.text(&term).as_deref(), Some(url), "{suffix}");
    }
}

#[test]
fn unquoted_hard_breaks_never_change_a_web_origin() {
    let first = "https://example.org";
    let term = grid(first.len(), &format!("{first}\r\n  other.org/path"));
    check(&term, first, &[at(0, 0)..=at(0, first.len() - 1)]);
}

#[test]
fn too_many_continuations_never_offer_a_truncated_prefix() {
    let first = "https://example.org/docs";
    let continuation = format!("\r\n  /{}", "x".repeat(first.len() - 3));
    let mut term = Term::new(Config::default(), &TermSize::new(first.len(), 40), VoidListener);
    let text = format!("{first}{}", continuation.repeat(32));
    Processor::<StdSyncHandler>::default().advance(&mut term, text.as_bytes());
    let config = UiConfig::default();
    assert!(visible_clickable_matches(&term, &config).is_empty());
    assert!(highlighted_at(&term, &config, at(0, 3), ModifiersState::CONTROL).is_none());
}

#[test]
fn do_not_join_unrelated_output_or_osc8_labels() {
    for suffix in [
        "7",
        "next command",
        "  normal text",
        "  https://two.dev/b",
        "  E:/separate",
        "  │ /message │",
        "  \x1b]8;;https://other.dev\x1b\\docs/file\x1b]8;;\x1b\\",
    ] {
        let url = "https://example.org/project";
        let term = grid(url.len(), &format!("{url}\r\n{suffix}"));
        let hit =
            highlighted_at(&term, &UiConfig::default(), at(0, 3), ModifiersState::CONTROL).unwrap();
        assert_eq!(hit.text(&term).as_deref(), Some(url), "{suffix}");
    }
    let term = grid(50, "  https://example.org/project\r\n  src/other.txt");
    check(&term, "https://example.org/project", &[at(0, 2)..=at(0, 28)]);
}
