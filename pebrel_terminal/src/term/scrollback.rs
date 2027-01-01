use std::mem::size_of;

use super::{Cell, Column, Dimensions, Line, Term, TermMode};
use crate::grid::{Grid, GridCell as _, Row};

/// A compact, in-memory copy of terminal output for a replacement PTY.
/// Each row stores just the prefix through its last non-default cell.
#[derive(Clone)]
#[cfg_attr(feature = "serde", derive(serde::Serialize))]
pub struct Scrollback {
    columns: usize,
    rows: Vec<Vec<Cell>>,
    truncated: bool,
}

#[cfg(feature = "serde")]
impl<'de> serde::Deserialize<'de> for Scrollback {
    fn deserialize<D: serde::Deserializer<'de>>(source: D) -> Result<Self, D::Error> {
        // A short row omits default padding. Its encoded byte count does not
        // bound the memory needed to reconstruct a full-width reflow grid.
        #[derive(serde::Deserialize)]
        #[serde(rename = "Scrollback")]
        struct Wire {
            columns: usize,
            #[serde(deserialize_with = "read_rows")]
            rows: Vec<Vec<Cell>>,
            truncated: bool,
        }
        let Wire { columns, rows, truncated } = Wire::deserialize(source)?;
        if !(crate::term::MIN_COLUMNS..=usize::from(u16::MAX)).contains(&columns)
            || rows.len() > crate::term::checkpoint::MAX_CELLS / columns
            || rows.iter().any(|row| row.len() > columns)
        {
            return Err(serde::de::Error::custom("invalid scrollback geometry"));
        }
        Ok(Self { columns, rows, truncated })
    }
}

#[cfg(feature = "serde")]
fn read_rows<'de, D: serde::Deserializer<'de>>(source: D) -> Result<Vec<Vec<Cell>>, D::Error> {
    struct Rows;
    impl<'de> serde::de::Visitor<'de> for Rows {
        type Value = Vec<Vec<Cell>>;

        fn expecting(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
            f.write_str("terminal scrollback rows")
        }

        fn visit_seq<A: serde::de::SeqAccess<'de>>(
            self,
            mut input: A,
        ) -> Result<Self::Value, A::Error> {
            // Output preceding the live prompt can include the current screen.
            let max = crate::term::checkpoint::MAX_HISTORY + usize::from(u16::MAX);
            let mut rows = Vec::new();
            while let Some(row) = input.next_element::<Vec<Cell>>()? {
                if rows.len() >= max || row.len() > usize::from(u16::MAX) {
                    return Err(serde::de::Error::custom("scrollback exceeds terminal limits"));
                }
                rows.push(row);
            }
            Ok(rows)
        }
    }
    source.deserialize_seq(Rows)
}

impl Scrollback {
    pub fn was_truncated(&self) -> bool {
        self.truncated
    }
}

impl<T> Term<T> {
    fn primary_grid_mut(&mut self) -> &mut Grid<Cell> {
        if self.mode.contains(TermMode::ALT_SCREEN) {
            &mut self.inactive_grid
        } else {
            &mut self.grid
        }
    }

    /// Compact new primary history as it scrolls off screen or is restored.
    /// Existing rows are left alone. Enable before seeding or feeding PTY output.
    pub fn enable_scrollback_compaction(&mut self) {
        self.primary_grid_mut().enable_history_compaction();
    }

    /// Compact one bounded batch of primary history, without changing live
    /// screen contents. Start at zero and release the lock between batches.
    pub fn compact_scrollback_batch(&mut self, offset: usize) -> Option<usize> {
        self.primary_grid_mut().compact_history_batch(offset)
    }

    /// The start of the live prompt is the last row excluded from the snapshot.
    fn scrollback_cutoff(&self) -> Option<i32> {
        if self.reading.prompt_edited {
            return None;
        }
        let prompt = self.nebula_prompt_input_point()?;
        if self.mode.intersects(TermMode::ALT_SCREEN | TermMode::VI) {
            return None;
        }
        let input_cursor = &self.grid.cursor;
        let insertion_column = if input_cursor.input_needs_wrap {
            self.columns()
        } else {
            input_cursor.point.column.0
        };
        if input_cursor.point.line != prompt.line || insertion_column != prompt.column.0 {
            return None;
        }
        // Moving the cursor back to the start of an unsubmitted buffer does not
        // make it empty. Refuse any visible input to the right of the boundary.
        if self.grid[prompt.line][Column(prompt.column.0.min(self.columns()))..]
            .iter()
            .any(|cell| cell.c != ' ' || cell.zerowidth().is_some())
        {
            return None;
        }
        let top = self.grid.topmost_line().0;
        let last_prompt = self.reading.prompt_marks.back().copied()?;
        let before_prompt = i32::try_from(
            last_prompt as i64 - self.grid.scrolled_out() as i64 - self.grid.history_size() as i64,
        )
        .ok()?;
        if before_prompt > prompt.line.0 || before_prompt < top {
            return None;
        }
        Some(before_prompt)
    }

    pub fn at_unedited_prompt(&self) -> bool {
        self.scrollback_cutoff().is_some()
    }

    /// Capture the most recent output, excluding the live prompt and transient
    /// image/reader data. Exceeding the budget omits older rows.
    pub fn capture_scrollback(&self, max_bytes: usize) -> Option<Scrollback> {
        let before_prompt = self.scrollback_cutoff()?;
        let top = self.grid.topmost_line().0;
        let mut rows = Vec::new();
        let mut used = 0usize;
        let mut truncated = false;
        let blank = Cell::default();
        // A cancelled sleep leaves the source grid live. Keep its history compact.
        let mut scratch = Row::default();
        for line in (top..before_prompt).rev() {
            let row = &self.grid[Line(line)].for_text(&mut scratch)[..];
            let length = row.iter().rposition(|cell| *cell != blank).map_or(0, |i| i + 1);
            let mut bytes = size_of::<Vec<Cell>>() + length * size_of::<Cell>();
            for cell in &row[..length] {
                bytes = bytes.saturating_add(
                    cell.zerowidth().map_or(0, |chars| size_of::<char>() * chars.len()),
                );
                if let Some(link) = cell.hyperlink() {
                    bytes = bytes.saturating_add(link.id().len() + link.uri().len());
                }
            }
            if bytes > max_bytes.saturating_sub(used) {
                truncated = true;
                break;
            }
            used += bytes;
            let mut cells = row[..length].to_vec();
            for cell in &mut cells {
                cell.discard();
            }
            rows.push(cells);
        }
        rows.reverse();
        Some(Scrollback { columns: self.columns(), rows, truncated })
    }

    pub(in crate::term) fn install_scrollback(&mut self, scrollback: Scrollback) {
        self.grid.seed_scrollback(scrollback.columns, scrollback.rows);
        self.mark_fully_damaged();
    }
}

#[cfg(test)]
#[path = "scrollback/parity.rs"]
mod parity;

#[cfg(test)]
mod tests {
    use crate::event::VoidListener;
    use crate::index::Point;
    use crate::term::{Config, test::TermSize};
    use crate::vte::ansi::{Processor, StdSyncHandler};

    use super::*;

    #[cfg(feature = "serde")]
    #[test]
    fn automatic_compaction_matches_dense_checkpoints_through_rotation_and_reset() {
        use crate::event_loop::StreamProcessor;

        let size = TermSize::new(80, 4);
        let config = Config { scrolling_history: 5, ..Default::default() };
        let mut dense = Term::new(config.clone(), &size, VoidListener);
        let mut compact = Term::new(config, &size, VoidListener);
        compact.enable_scrollback_compaction();
        let mut ordinary = StreamProcessor::default();
        let mut hosted = StreamProcessor::default();
        let wire = |term: &Term<VoidListener>| serde_json::to_vec(&term.checkpoint()).unwrap();
        let wrapped = format!("{}界e\u{301}\r\n", "w".repeat(79));
        for input in [
            "first\r\nsecond\r\n\x1b[31mthird\x1b[0m\r\nfourth\r\n",
            wrapped.as_str(),
            "\x1b[?1049hfull screen\r\neditor",
            "\x1b[?1049l\x1b[2S",
            "\x1b[2;4r\x1b[2S\x1b[r",
            "\x1b[44m\x1b[4S\x1b[0m",
            "\x1b[3Jafter clear\r\n1\r\n2\r\n3\r\n4\r\n",
            "\x1bcafter reset\r\none\r\ntwo\r\nthree\r\nfour\r\n",
        ] {
            ordinary.feed(&mut dense, &VoidListener, input.as_bytes());
            for chunk in input.as_bytes().chunks(2) {
                hosted.feed(&mut compact, &VoidListener, chunk);
            }
            assert_eq!(wire(&compact), wire(&dense));
        }
        for columns in [60, 90] {
            dense.resize(TermSize::new(columns, 5));
            compact.resize(TermSize::new(columns, 5));
            assert_eq!(wire(&compact), wire(&dense));
        }
    }

    #[test]
    fn compact_history_keeps_the_same_terminal_through_output_alt_screen_and_resize() {
        let mut term = Term::new(Config::default(), &TermSize::new(80, 5), VoidListener);
        let mut parser = Processor::<StdSyncHandler>::default();
        for n in 0..300 {
            let row = format!("line {n}\x1b[31m界e\u{301}\x1b[0m\r\n");
            parser.advance(&mut term, row.as_bytes());
        }
        let original = term.grid.clone();
        parser.advance(&mut term, b"\x1b[?1049hbusy");
        let alt = term.grid.clone();
        let mut next = term.compact_scrollback_batch(0);
        assert!(next.is_some());
        while let Some(offset) = next {
            next = term.compact_scrollback_batch(offset);
        }
        assert_eq!(term.grid[Line(0)], alt[Line(0)]);
        parser.advance(&mut term, b"\x1b[?1049l");
        assert_eq!(term.history_size(), original.history_size());
        for line in original.topmost_line().0..0 {
            assert_eq!(term.grid[Line(line)], original[Line(line)]);
        }
        let mut next = Some(0);
        while let Some(offset) = next {
            next = term.compact_scrollback_batch(offset);
        }
        parser.advance(&mut term, b"resumed\r\n");
        term.resize(TermSize::new(60, 8));
        let history = term.bounds_to_string(
            Point::new(term.grid.topmost_line(), Column(0)),
            Point::new(Line(7), Column(59)),
        );
        assert!(history.contains("line 0界e\u{301}"));
        assert!(history.contains("line 299界e\u{301}"));
        assert!(history.contains("resumed"));
    }

    #[test]
    fn snapshot_preserves_output_and_leaves_a_fresh_pty_screen() {
        let mut source = Term::new(Config::default(), &TermSize::new(28, 4), VoidListener);
        let mut parser = Processor::<StdSyncHandler>::default();
        parser.advance(&mut source, "an older line\r\n\x1b[31m中文 🙂\x1b[0m\r\n".as_bytes());
        source.nebula_add_prompt_mark();
        parser.advance(&mut source, b"shell> ");
        source.nebula_mark_prompt_input();
        let snapshot = source.capture_scrollback(1024 * 1024).unwrap();
        let mut resumed = Term::new(Config::default(), &TermSize::new(28, 5), VoidListener);
        resumed.seed_scrollback(snapshot);
        resumed.nebula_add_prompt_mark();
        parser.advance(&mut resumed, b"new shell> ");

        assert_eq!(resumed.history_size(), 2);
        assert_eq!(resumed.grid.cursor.point, Point::new(Line(0), Column(11)));
        let history = resumed
            .bounds_to_string(Point::new(Line(-2), Column(0)), Point::new(Line(-1), Column(27)));
        assert_eq!(history, "an older line\n中文 🙂");
        assert_ne!(resumed.grid[Line(-1)][Column(0)].fg, Cell::default().fg);
    }

    fn two_saved_lines() -> Scrollback {
        let mut source = Term::new(Config::default(), &TermSize::new(12, 3), VoidListener);
        let mut parser = Processor::<StdSyncHandler>::default();
        parser.advance(&mut source, b"old first\r\nold second\r\n");
        source.nebula_add_prompt_mark();
        source.nebula_mark_prompt_input();
        source.capture_scrollback(2048).unwrap()
    }

    #[cfg(feature = "serde")]
    #[test]
    fn scrollback_wire_rejects_impossible_geometry_before_seeding() {
        let encode = |columns, rows| {
            serde_json::to_vec(&Scrollback { columns, rows, truncated: false }).unwrap()
        };
        for columns in [0, 1, usize::from(u16::MAX) + 1, usize::MAX] {
            assert!(serde_json::from_slice::<Scrollback>(&encode(columns, vec![])).is_err());
        }
        let bad = encode(2, vec![vec![], vec![Cell::default(); 3]]);
        assert!(serde_json::from_slice::<Scrollback>(&bad).is_err());
        let sparse = encode(65_535, vec![vec![]; 257]);
        assert!(serde_json::from_slice::<Scrollback>(&sparse).is_err());
        let mut saved = two_saved_lines();
        saved.truncated = true;
        let json = serde_json::to_vec(&saved).unwrap();
        let decoded: Scrollback = serde_json::from_slice(&json).unwrap();
        assert!(decoded.was_truncated());
        assert_eq!(serde_json::to_vec(&decoded).unwrap(), json);
        let mut target = Term::new(Config::default(), &TermSize::new(8, 3), VoidListener);
        target.install_scrollback(decoded);
        assert!(target.history_size() >= 2);
    }

    #[test]
    fn conpty_startup_erase_restores_rows_once() {
        for split in 0..=8 {
            let mut term = Term::new(Config::default(), &TermSize::new(12, 3), VoidListener);
            term.pty_startup.scrollback = Some(two_saved_lines());
            let mut parser = Processor::<StdSyncHandler>::default();
            parser.advance(&mut term, b"\x1b[?1049h\x1b[3J\x1b[?1049l");
            let clears = b"\x1b[2J\x1b[3J";
            parser.advance(&mut term, &clears[..split]);
            parser.advance(&mut term, &clears[split..]);
            term.nebula_add_prompt_mark();
            assert_eq!(term.history_size(), 2);
            assert_eq!(
                term.bounds_to_string(
                    Point::new(Line(-2), Column(0)),
                    Point::new(Line(-1), Column(11))
                ),
                "old first\nold second"
            );
            parser.advance(&mut term, b"\x1b[3J");
            assert_eq!(term.history_size(), 0);
        }
    }

    #[test]
    fn first_prompt_prepends_only_rows_that_fit_before_startup_output() {
        let config = Config { scrolling_history: 2, ..Default::default() };
        let mut term = Term::new(config, &TermSize::new(12, 2), VoidListener);
        term.pty_startup.scrollback = Some(two_saved_lines());
        let mut parser = Processor::<StdSyncHandler>::default();
        parser.advance(&mut term, b"banner one\r\nbanner two\r\n");
        assert_eq!(term.history_size(), 1);
        term.nebula_add_prompt_mark();
        assert_eq!(term.history_size(), 2);
        assert_eq!(
            term.bounds_to_string(Point::new(Line(-2), Column(0)), Point::new(Line(0), Column(11))),
            "old second\nbanner one\nbanner two"
        );
        assert_eq!(term.grid.cursor.point, Point::new(Line(1), Column(0)));
        parser.advance(&mut term, b"\x1b[3J");
        assert_eq!(term.history_size(), 0);
    }

    #[test]
    fn empty_budget_and_unsubmitted_input_do_not_copy_terminal_state() {
        let mut source = Term::new(Config::default(), &TermSize::new(28, 4), VoidListener);
        let mut parser = Processor::<StdSyncHandler>::default();
        parser.advance(&mut source, b"visible history\r\n");
        source.nebula_add_prompt_mark();
        parser.advance(&mut source, b"shell> ");
        source.nebula_mark_prompt_input();
        source.note_prompt_input(false);
        // Windows line editors can keep an edited buffer while drawing a new prompt.
        source.nebula_add_prompt_mark();
        source.nebula_mark_prompt_input();
        assert!(source.capture_scrollback(1024 * 1024).is_none());
        source.note_prompt_input(true);
        let snapshot = source.capture_scrollback(0).unwrap();
        assert!(snapshot.rows.is_empty());
        assert!(snapshot.was_truncated());
        parser.advance(&mut source, b"draft\x1b[5D");
        assert!(source.capture_scrollback(1024 * 1024).is_none());
    }
}
