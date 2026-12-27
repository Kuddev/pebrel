use super::*;
use pebrel_terminal::event::VoidListener;
use pebrel_terminal::index::{Column, Point, Side};
use pebrel_terminal::render::SnapshotConfig;
use pebrel_terminal::selection::{Selection, SelectionType};
use pebrel_terminal::term::test::TermSize;
use pebrel_terminal::vte::ansi::Processor;

const HIVE_SESSION: &str = "Hive Session ID = e055c180-1ce2-4f89-8f45-15438971b656";
const SIZE: SnapshotConfig = SnapshotConfig { cols: 80, rows: 8 };

fn terminal(text: &str) -> Term<VoidListener> {
    let size = TermSize::new(SIZE.cols.into(), SIZE.rows.into());
    let mut term = Term::new(Default::default(), &size, VoidListener);
    let mut parser: Processor = Processor::new();
    parser.advance(&mut term, text.as_bytes());
    term
}

fn chips(term: &Term<VoidListener>) -> Vec<Chip> {
    capture(term, &RenderSnapshot::capture(term, &SIZE), true)
}

#[test]
fn live_prompt_tints_only_the_prefix_including_the_closing_angle() {
    for prefix in
        ["hive>", "hive (default)>", "hive (sales_2)>", "hbase(main):001:0>", "hbase(main):1035:0>"]
    {
        let term = terminal(&format!("{prefix}\x1b[4m \x1b[0mselect \x1b[31m1;"));
        let mut snap = RenderSnapshot::capture(&term, &SIZE);
        let spans = capture(&term, &snap, true);
        let [chip] = spans.as_slice() else { panic!("expected one chip for {prefix}") };
        assert_eq!((chip.row, chip.end), (0, prefix.len()));
        chip.tint(&mut snap.segments);
        let fg = |col| {
            snap.segments
                .iter()
                .flat_map(|s| &s.cells)
                .find(|c| usize::from(c.col) == col)
                .unwrap()
                .fg
        };
        for (col, ch) in prefix.chars().enumerate() {
            if ch != ' ' {
                assert_eq!(fg(col), Color::Spec(Rgb { r: 0xa6, g: 0xdc, b: 0xff }));
            }
            assert_eq!(term.grid()[Line(0)][Column(col)].fg, Color::Named(NamedColor::Foreground));
        }
        assert_eq!(fg(chip.end), Color::Named(NamedColor::Foreground));
        assert_eq!(fg(chip.end + 1), Color::Named(NamedColor::Foreground));
        assert_eq!(fg(chip.end + 8), Color::Named(NamedColor::Red));
        assert!(usize::from(snap.cursor.unwrap().col) > chip.end);
    }
}

#[test]
fn historical_prompts_require_a_matching_exact_banner() {
    let term = terminal(&format!(
        "{HIVE_SESSION}\r\nhive> show tables;\r\nhive (default)> quit;\r\n\
         hbase(main):001:0> list\r\nHBase Shell\r\nhbase(main):002:0> list\r\nhive> example\r\n"
    ));
    let matches: Vec<_> = chips(&term).iter().map(|chip| (chip.row, chip.end)).collect();
    assert_eq!(matches, [(1, 5), (2, 15), (5, 18)]);

    for sample in [
        "hive> select 1;",
        "Hive Session ID = not-an-id\r\nhive> example",
        "Hive Session ID = e055c180-1ce2-4f89-8f45-15438971b65x\r\nhive>",
        "INFO HBase Shell\r\nhbase(main):001:0> example",
        "HBase Shell documentation\r\nhbase(main):001:0> example",
        "HBase Shell\r\nhive>",
    ] {
        assert!(chips(&terminal(&format!("{sample}\r\n"))).is_empty(), "{sample}");
    }
}

#[test]
fn live_fallback_rejects_lookalikes_wraps_hidden_cursors_and_styled_prompts() {
    for sample in [
        " hive>",
        "HIVE>",
        "hive>>",
        "hive>text",
        "hive (default) >",
        "hive ()>",
        "hbase(main):1:0>",
        "hbase(main):00a:0>",
        "hbase(other):001:0>",
        "hbase(main):001:1>",
        "\x1b[?25lhive> ",
        "hive> \r",
        "\x1b[31mhive>\x1b[0m ",
        "hiv\x1b[44me>\x1b[0m ",
        "hive\x1b[7m>\x1b[0m ",
        "hive\u{301}> ",
    ] {
        assert!(chips(&terminal(sample)).is_empty(), "{sample:?}");
    }
    assert!(chips(&terminal(&format!("{}hive> ", "x".repeat(80)))).is_empty());
    assert_eq!(chips(&terminal(&format!("hive> {}", "x".repeat(75)))).len(), 1);
    assert!(
        chips(&terminal(&format!(
            "{}HBase Shell{}hbase(main):001:0> list\r\n",
            "x".repeat(80),
            "\r\n".repeat(64)
        )))
        .is_empty()
    );
    assert_eq!(chips(&terminal("hello\r\nordinary terminal output\r\n$ ")).capacity(), 0);
}

#[test]
fn selection_cursor_clipping_and_native_coverage_take_priority() {
    let mut term = terminal(&format!("{HIVE_SESSION}\r\nhive> select 1;"));
    let snap = RenderSnapshot::capture_rows(&term, &SIZE, |row| row != 1);
    assert!(capture(&term, &snap, true).is_empty());
    let clipped = RenderSnapshot::capture(&term, &SnapshotConfig { cols: 4, ..SIZE });
    assert!(capture(&term, &clipped, true).is_empty());
    for col in [4, 5, 6] {
        let point = Point::new(Line(1), Column(col));
        let mut selection = Selection::new(SelectionType::Simple, point, Side::Left);
        selection.update(point, Side::Right);
        term.selection = Some(selection);
        assert_eq!(chips(&term).is_empty(), col < 5);
    }
    term.selection = None;
    term.grid_mut().cursor.point.column = Column(4);
    assert!(chips(&term).is_empty());
    term.grid_mut().cursor.point.column = Column(5);
    assert_eq!(chips(&term).len(), 1);
}

#[test]
fn only_nearby_scrollback_is_evidence() {
    for gap in [CONTEXT_ROWS - 1, CONTEXT_ROWS] {
        let term = terminal(&format!(
            "{HIVE_SESSION}\r\n{}hive> select 1;\r\n",
            "\r\n".repeat(gap as usize)
        ));
        assert_eq!(chips(&term).len(), usize::from(gap < CONTEXT_ROWS));
    }
}

#[test]
fn automatic_views_and_application_modes_gate_the_entire_chip() {
    let mut term = terminal("hive> ");
    assert_eq!(chips(&term).len(), 1);
    assert!(capture(&term, &RenderSnapshot::capture(&term, &SIZE), false).is_empty());
    term.toggle_vi_mode();
    assert!(chips(&term).is_empty());
    for mode in ["?1049", "?1000", "?1002", "?1003"] {
        let term = terminal(&format!("\x1b[{mode}hhive> "));
        assert!(chips(&term).is_empty(), "{mode}");
    }
}
