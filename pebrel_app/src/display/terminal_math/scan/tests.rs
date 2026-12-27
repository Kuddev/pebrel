use super::*;

#[test]
fn excluded_row_blocks_formula_extraction_without_reading_cells() {
    let mut term = pebrel_terminal::term::test::mock_term("\\[\r\nx^2\r\n\\]");
    let size = SizeInfo::new(3.0, 3.0, 1.0, 1.0, 0.0, 0.0, false);
    // An empty backing makes any cell access on the excluded row fail.
    term.grid_mut()[Line(1)] = Row::default();
    let grid = TextGrid::from_term(&term, &size, &|row| row != 1);

    assert_eq!(grid.rows[1], vec![Some(OBJECT); 3]);
    assert!(!grid.wrapped[1]);
    assert_eq!(grid.row_ink_columns(1), Some((0, 3)));
    assert!(scan_grid(&grid).is_empty());
}

#[test]
fn clipped_formula_keeps_probed_and_retained_history_compact() {
    use pebrel_terminal::event::VoidListener;
    use pebrel_terminal::term::test::TermSize;
    use pebrel_terminal::vte::ansi::Processor;

    let mut term = Term::new(Default::default(), &TermSize::new(120, 2), VoidListener);
    let mut parser: Processor = Processor::new();
    parser.advance(&mut term, b"a\r\nb\r\nc\r\n\\[\r\nx^2\r\n\\]\r\nd\r\ne\r\nf\r\nlive\r\n");
    assert_eq!(term.history_size(), 9);
    assert_eq!(term.compact_scrollback_batch(0), None);
    term.set_presentation_origin(Some(Line(-5)));
    let size = SizeInfo::new(120.0, 1.0, 1.0, 1.0, 0.0, 0.0, false);
    let grid = TextGrid::from_term(&term, &size, &|row| row == 0);
    let formulas = scan_grid(&grid);
    assert_eq!(formulas.len(), 1);
    assert_eq!(formulas[0].source.as_ref(), "x^2");

    // Only still-packed rows return the scratch buffer from for_text.
    let mut scratch = Row::default();
    for line in -9..0 {
        let row = &term.grid()[Line(line)];
        assert!(!std::ptr::eq(row, row.for_text(&mut scratch)), "expanded line {line}");
    }
}
