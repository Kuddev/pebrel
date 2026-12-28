use crate::event::VoidListener;
use crate::index::{Column, Line, Point, Side};
use crate::selection::{Selection, SelectionType};
use crate::term::{Config, Term, test::TermSize};
use crate::vte::ansi::Processor;

const ID: &str = "0199a213-c2a4-7cf5-8f6b-d746fbb6e86c";

fn fixture() -> Term<VoidListener> {
    let mut term = Term::new(Config::default(), &TermSize::new(64, 6), VoidListener);
    let mut parser: Processor = Processor::new();
    let screen = format!("\x1b[?1049h\x1b[?1003h\x1b[?1006h\x1b[2;1H    {ID}   idle");
    parser.advance(&mut term, screen.as_bytes());
    term
}

fn select(term: &mut Term<VoidListener>, kind: SelectionType, reverse: bool) {
    let a = (Point::new(Line(1), Column(4)), Side::Left);
    let b = (Point::new(Line(1), Column(40)), Side::Left);
    let (start, end) = if reverse { (b, a) } else { (a, b) };
    let mut selection = Selection::new(kind, start.0, start.1);
    selection.update(end.0, end.1);
    term.selection = Some(selection);
    assert_eq!(term.selection_to_string().as_deref(), Some(ID));
}

#[test]
fn status_redraw_preserves_exact_thread_id_outside_the_erase() {
    for sequence in [
        "\x1b[2;41H\x1b[K  working",
        "\x1b[2;4H\x1b[1K",
        "\x1b[2;41H\x1b[J",
        "\x1b[2;4H\x1b[1J",
        "\x1b[2;41H\x1b[5X",
    ] {
        for reverse in [false, true] {
            for kind in [SelectionType::Simple, SelectionType::Block] {
                for split in 1..=sequence.len() {
                    let mut term = fixture();
                    select(&mut term, kind, reverse);
                    let mut parser: Processor = Processor::new();
                    for bytes in sequence.as_bytes().chunks(split) {
                        parser.advance(&mut term, bytes);
                    }
                    assert_eq!(term.selection_to_string().as_deref(), Some(ID), "{sequence:?}");
                }
            }
        }
    }
}

#[test]
fn touching_either_edge_or_a_fully_erased_row_invalidates_selection() {
    for sequence in [
        "\x1b[2;40H\x1b[K",
        "\x1b[2;5H\x1b[1K",
        "\x1b[2;40H\x1b[J",
        "\x1b[2;5H\x1b[1J",
        "\x1b[2;4H\x1b[2X",
        "\x1b[2;60H\x1b[2K",
        "\x1b[1;60H\x1b[J",
        "\x1b[3;1H\x1b[1J",
        "\x1b[2J",
    ] {
        let mut term = fixture();
        select(&mut term, SelectionType::Simple, false);
        let mut parser: Processor = Processor::new();
        parser.advance(&mut term, sequence.as_bytes());
        assert!(term.selection.is_none(), "{sequence:?}");
    }
}

#[test]
fn a_redraw_between_press_and_drag_keeps_the_unfinished_anchor() {
    let mut term = fixture();
    let mut parser: Processor = Processor::new();
    term.selection =
        Some(Selection::new(SelectionType::Simple, Point::new(Line(1), Column(4)), Side::Left));
    parser.advance(&mut term, b"\x1b[2;43H\x1b[K");
    term.selection.as_mut().unwrap().update(Point::new(Line(1), Column(40)), Side::Left);
    assert_eq!(term.selection_to_string().as_deref(), Some(ID));
}

#[test]
fn block_and_stream_selections_disagree_about_middle_row_coverage() {
    for kind in [SelectionType::Simple, SelectionType::Block] {
        let mut term = fixture();
        let mut selection = Selection::new(kind, Point::new(Line(0), Column(4)), Side::Left);
        selection.update(Point::new(Line(2), Column(39)), Side::Right);
        term.selection = Some(selection);
        let mut parser: Processor = Processor::new();
        parser.advance(&mut term, b"\x1b[2;41H\x1b[K");
        assert_eq!(term.selection.is_some(), kind == SelectionType::Block);
    }
}

#[test]
fn erasing_below_an_exclusive_column_zero_endpoint_keeps_the_last_selected_row() {
    let mut term = fixture();
    let mut selection =
        Selection::new(SelectionType::Simple, Point::new(Line(1), Column(4)), Side::Left);
    selection.update(Point::new(Line(2), Column(0)), Side::Left);
    term.selection = Some(selection);
    let before = term.selection_to_string().unwrap();
    let mut parser: Processor = Processor::new();
    parser.advance(&mut term, b"\x1b[3;1H\x1b[J");
    assert_eq!(term.selection_to_string(), Some(before));
    parser.advance(&mut term, b"\x1b[2;5H\x1b[J");
    assert!(term.selection.is_none());
}

#[test]
fn erasing_the_other_half_of_a_wide_character_invalidates_the_selection() {
    for (col, erase) in [(1, 2), (2, 1)] {
        let mut term = fixture();
        let mut parser: Processor = Processor::new();
        parser.advance(&mut term, "\x1b[1;2H界".as_bytes());
        let at = Point::new(Line(0), Column(col));
        let mut selection = Selection::new(SelectionType::Simple, at, Side::Left);
        selection.update(at, Side::Right);
        term.selection = Some(selection);
        assert_eq!(term.selection_to_string().as_deref(), Some("界"));
        parser.advance(&mut term, format!("\x1b[1;{}H\x1b[X", erase + 1).as_bytes());
        assert!(term.selection.is_none());
    }
}
