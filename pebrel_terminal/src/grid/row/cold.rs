//! Cold rows keep cell attributes as runs. Reading a row restores only that
//! row and releases its compact backing buffers.
use std::ops::{Deref, DerefMut};
use std::sync::OnceLock;

use parking_lot::Mutex;

use super::Row;
use crate::term::cell::Cell;

#[derive(Debug)]
pub(super) struct Cold<T> {
    cells: OnceLock<Vec<T>>,
    // Text scans borrow the backing; the first indexed read takes ownership.
    // A resize has exclusive access and can edit the packed width directly.
    packed: Mutex<Option<Packed<T>>>,
    expand: fn(Packed<T>) -> Vec<T>,
}

#[derive(Debug)]
pub(super) enum Cells<T> {
    Live(Vec<T>),
    Cold(Box<Cold<T>>),
}

impl<T> Default for Cells<T> {
    fn default() -> Self {
        Self::Live(Vec::new())
    }
}

impl<T: Clone> Clone for Cells<T> {
    fn clone(&self) -> Self {
        Self::Live(self.deref().clone())
    }
}

impl<T: PartialEq> PartialEq for Cells<T> {
    fn eq(&self, other: &Self) -> bool {
        self.deref() == other.deref()
    }
}

impl<T> Deref for Cells<T> {
    type Target = Vec<T>;

    #[inline]
    fn deref(&self) -> &Self::Target {
        match self {
            Self::Live(cells) => cells,
            Self::Cold(row) => row.cells.get_or_init(|| {
                let packed = row.packed.lock().take().expect("unexpanded row has a backing");
                (row.expand)(packed)
            }),
        }
    }
}

impl<T> DerefMut for Cells<T> {
    #[inline]
    fn deref_mut(&mut self) -> &mut Self::Target {
        if let Self::Cold(row) = self {
            let cells = row.cells.take().unwrap_or_else(|| {
                let packed = row.packed.get_mut().take().expect("unexpanded row has a backing");
                (row.expand)(packed)
            });
            *self = Self::Live(cells);
        }
        let Self::Live(cells) = self else { unreachable!() };
        cells
    }
}

#[cfg(feature = "serde")]
impl<T: serde::Serialize> serde::Serialize for Cells<T> {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        self.deref().serialize(serializer)
    }
}

#[cfg(feature = "serde")]
impl<'de, T: serde::Deserialize<'de>> serde::Deserialize<'de> for Cells<T> {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        Vec::deserialize(deserializer).map(Self::Live)
    }
}

#[derive(Debug)]
pub(super) struct Packed<T> {
    pub(super) width: usize,
    text: Vec<char>,
    pub(super) styles: Vec<(usize, T)>,
}

impl<T> Packed<T> {
    fn bytes(&self) -> usize {
        size_of::<Cold<T>>()
            + self.text.capacity() * size_of::<char>()
            + self.styles.capacity() * size_of::<(usize, T)>()
    }
}

impl Packed<Cell> {
    fn empty(width: usize) -> Self {
        Self { width, text: Vec::new(), styles: Vec::new() }
    }

    fn encode(row: &[Cell]) -> Option<Self> {
        let mut packed = Self::empty(row.len());
        packed.write(row, row.len())?;
        Some(packed)
    }

    /// Overwrite a discarded backing. On failure the caller resets the slot.
    fn write(&mut self, row: &[Cell], occ: usize) -> Option<()> {
        let blank = Cell::default();
        // Reset padding carries the template background. Only skip it when
        // the first untouched cell is exactly default, including its color.
        let prefix = if row.get(occ) == Some(&blank) { &row[..occ] } else { row };
        let mut used = prefix.len();
        while used != 0 && prefix[used - 1] == blank {
            used -= 1;
        }
        let limit = std::mem::size_of_val(row) / 2;
        let style_bytes = limit.checked_sub(size_of::<Cold<Cell>>() + used * size_of::<char>())?;
        let max_runs = style_bytes / size_of::<(usize, Cell)>();
        self.width = row.len();
        self.styles.clear();
        if self.styles.capacity() > max_runs {
            self.styles = Vec::new();
        }
        // Even one style per cell fits for short lines. Copy their text in
        // the same pass and defer the copy for potentially oversized rows.
        let short = used <= max_runs;
        self.text.clear();
        if short {
            self.text.reserve_exact(used);
        }
        let mut last = &blank;
        for (i, cell) in row[..used].iter().enumerate() {
            if short {
                self.text.push(cell.c);
            }
            // Extra data can carry unique hyperlinks, image tiles or inline markers.
            if cell.fg != last.fg
                || cell.bg != last.bg
                || cell.flags != last.flags
                || cell.extra.is_some()
                || last.extra.is_some()
            {
                // Cap the last growth at the remaining budget. A densely styled
                // row can stop here without copying its text or remaining cells.
                let runs = self.styles.len();
                if runs == max_runs {
                    return None;
                }
                if runs == self.styles.capacity() {
                    self.styles.reserve_exact(runs.max(4).min(max_runs - runs));
                }
                self.styles.push((i, cell.clone()));
                last = cell;
            }
        }
        if !short {
            self.text.reserve_exact(used);
            self.text.extend(row[..used].iter().map(|cell| cell.c));
        }
        // A long or heavily styled predecessor should not pin its capacity
        // once the ring cycles back to short output.
        if self.text.capacity() > 2 * used || self.bytes() > limit {
            self.text.shrink_to_fit();
        }
        if self.styles.capacity() > 2 * self.styles.len() {
            self.styles.shrink_to_fit();
        }
        (self.bytes() <= limit).then_some(())
    }

    fn expand(self) -> Vec<Cell> {
        let mut cells = Vec::new();
        self.expand_into(&mut cells);
        cells
    }

    fn expand_into(&self, cells: &mut Vec<Cell>) {
        cells.clear();
        cells.reserve(self.width);
        let blank = Cell::default();
        let mut style = &blank;
        let mut styles = self.styles.iter().peekable();
        for (i, &c) in self.text.iter().enumerate() {
            if let Some((_, next)) = styles.next_if(|(start, _)| *start == i) {
                style = next;
            }
            cells.push(Cell { c, ..style.clone() });
        }
        cells.resize_with(self.width, Cell::default);
    }
}

impl<T> Row<T> {
    pub(super) fn packed_mut(&mut self) -> Option<&mut Packed<T>> {
        let Cells::Cold(row) = &mut self.inner else { return None };
        row.packed.get_mut().as_mut()
    }

    pub(in crate::grid) fn resize_cold_padding(&mut self, columns: usize) -> bool {
        let Some(packed) = self.packed_mut() else { return false };
        // Only exact default cells were omitted. Keep a default last cell on
        // both sides of the resize so no wrap flag or wide glyph can move.
        if packed.text.len() >= columns.min(packed.width)
            || packed.bytes() > columns.saturating_mul(size_of::<T>()) / 2
        {
            return false;
        }
        packed.width = columns;
        self.occ = self.occ.min(columns);
        true
    }
}

impl Row<Cell> {
    /// Read the marker at column zero without expanding the row during an index rebuild.
    pub fn leading_inline_marker(&self) -> Option<crate::inline_content::Marker> {
        if let Cells::Cold(row) = &self.inner
            && row.cells.get().is_none()
            && let Some(packed) = row.packed.lock().as_ref()
        {
            // A marker always carries extra data, so it starts its own style run.
            let (0, cell) = packed.styles.first()? else { return None };
            return cell.inline_marker().cloned();
        }
        self.inner.first()?.inline_marker().cloned()
    }

    /// Borrow cells for a sequential text scan without caching expanded history.
    /// Pass a dedicated default row as scratch and reuse it across the scan.
    /// Only the returned reference is guaranteed to contain this row.
    pub fn for_text<'a>(&'a self, scratch: &'a mut Self) -> &'a Self {
        if let Cells::Cold(row) = &self.inner
            && row.cells.get().is_none()
            && let Some(packed) = row.packed.lock().as_ref()
        {
            packed.expand_into(&mut scratch.inner);
            scratch.occ = self.occ;
            return scratch;
        }
        // An indexed reader may already own the backing. Use the normal
        // OnceLock path after dropping the guard, including during expansion.
        self
    }

    fn from_packed(packed: Packed<Cell>, occ: usize) -> Self {
        let inner = Cells::Cold(Box::new(Cold {
            cells: OnceLock::new(),
            packed: Mutex::new(Some(packed)),
            expand: Packed::expand,
        }));
        Self { inner, occ }
    }

    pub(in crate::grid) fn new_cold(width: usize) -> Self {
        if size_of::<Cold<Cell>>() > width * size_of::<Cell>() / 2 {
            return Self::new(width);
        }
        Self::from_packed(Packed::empty(width), 0)
    }

    /// Exchange the newly packed history with the screen row about to be
    /// reset. Its old dense allocation needs only the usual dirty-cell reset.
    pub(in crate::grid) fn compact_into(&mut self, blank: &mut Self) {
        if let Cells::Live(cells) = &self.inner
            && let Some(packed) = blank.packed_mut()
        {
            if packed.write(cells, self.occ).is_some() {
                blank.occ = self.occ;
                std::mem::swap(self, blank);
            }
            return;
        }
        self.compact();
    }

    #[cfg(feature = "serde")]
    pub(in crate::grid) fn take_checkpoint_row(&mut self, compact: bool) -> Self {
        if compact {
            let mut packed = Packed::empty(self.len());
            if packed.write(&self.inner, self.occ).is_some() {
                let row = Self::from_packed(packed, self.occ);
                self.reset(&Cell::default());
                return row;
            }
        }
        std::mem::take(self)
    }

    #[cfg(all(test, feature = "serde"))]
    pub(crate) fn dense_capacity(&self) -> usize {
        match &self.inner {
            Cells::Live(cells) => cells.capacity(),
            Cells::Cold(row) => row.cells.get().map_or(0, Vec::capacity),
        }
    }

    pub(in crate::grid) fn compact(&mut self) {
        if let Cells::Cold(row) = &self.inner
            && row.cells.get().is_none()
        {
            return;
        }
        if let Some(packed) = Packed::encode(&self.inner) {
            *self = Self::from_packed(packed, self.occ);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::index::Column;
    use crate::term::cell::Flags;

    #[cfg(feature = "serde")]
    #[test]
    fn checkpoint_reuses_one_buffer_until_a_row_needs_dense_storage() {
        use crate::grid::Grid;
        use crate::index::Line;

        let mut buffer = None;
        let mut n = 0;
        let grid = Grid::new_for_terminal(1, 150, 4)
            .with_checkpoint_rows(4, 0, 0, |row| {
                if n < 4 {
                    let ptr = row[..].as_ptr();
                    assert_eq!(ptr, *buffer.get_or_insert(ptr));
                    assert_eq!(row.occ, 0);
                    assert!(row[..].iter().all(|c| *c == Cell::default()));
                }
                match n {
                    0 => row[Column(149)].c = 'z',
                    1 => row[Column(0)].c = 'a',
                    3 => {
                        for i in (0..150).step_by(2) {
                            row[Column(i)].flags.insert(Flags::BOLD);
                        }
                    },
                    _ => (),
                }
                n += 1;
                Ok::<_, ()>(())
            })
            .unwrap();
        for (line, len) in [(-4, 150), (-3, 1), (-2, 0)] {
            let Cells::Cold(row) = &grid[Line(line)].inner else { panic!() };
            let bytes = row.packed.lock().as_ref().unwrap().bytes();
            assert_eq!(bytes, size_of::<Cold<Cell>>() + len * size_of::<char>());
        }
        assert_eq!(grid[Line(-1)][..].as_ptr(), buffer.unwrap());
        assert!(grid[Line(-1)][Column(148)].flags.contains(Flags::BOLD));
    }

    #[test]
    fn rotation_reuses_the_screen_slab_and_the_evicted_text_buffer() {
        use crate::grid::Grid;
        use crate::index::Line;

        let mut grid = Grid::<Cell>::new(2, 80, 1);
        grid.enable_history_compaction();
        let mut text = None;
        for c in ['a', 'b', 'c'] {
            grid[Line(0)][Column(0)].c = c;
            let slab = grid[Line(0)][..].as_ptr();
            grid.scroll_up(&(Line(0)..Line(2)), 1);
            assert_eq!(grid[Line(1)][..].as_ptr(), slab);
            assert!(grid[Line(1)][..].iter().all(|cell| *cell == Cell::default()));
            let packed = grid[Line(-1)].packed_mut().unwrap();
            assert_eq!(packed.text, [c]);
            assert_eq!(*text.get_or_insert(packed.text.as_ptr()), packed.text.as_ptr());
            // Remove the spare cache so this slot is recycled on the next scroll.
            grid.truncate();
        }
    }

    #[test]
    fn recycling_preserves_reset_padding_and_clears_the_entire_old_background() {
        use crate::vte::ansi::Color;

        for width in [80, 120] {
            let mut row = Row::<Cell>::new(80);
            row.reset(&Cell::from(Color::Indexed(42)));
            row[Column(0)] = Cell { c: 'x', ..Cell::default() };
            row.grow(width);
            let expected = row.clone();
            let mut slot = Row::new_cold(width);
            row.compact_into(&mut slot);
            assert_eq!(row.packed_mut().unwrap().text.len(), 80);
            assert_eq!(row, expected);
            slot.reset(&Cell::default());
            assert!(slot[..].iter().all(|cell| *cell == Cell::default()));
        }
    }

    #[test]
    fn replacing_an_image_row_with_short_output_releases_its_backing() {
        use std::sync::Arc;

        use crate::inline_image::{ImageCell, ImageIdentity};

        let mut slot = Row::<Cell>::new(80);
        let image = ImageIdentity::new();
        let owner = Arc::downgrade(&image);
        slot[Column(79)].set_image(ImageCell { image, column: 0, row: 0, placement: None });
        slot.compact();
        let mut row = Row::<Cell>::new(80);
        row[Column(0)].c = 'x';
        row.compact_into(&mut slot);
        assert!(owner.upgrade().is_none());
        let packed = row.packed_mut().unwrap();
        assert_eq!(packed.text, ['x']);
        assert!(packed.text.capacity() < 80);
        assert_eq!(packed.styles.capacity(), 0);
    }

    #[test]
    fn incompressible_history_stays_dense_and_the_discarded_slot_resets() {
        use crate::grid::Grid;
        use crate::index::Line;

        let mut grid = Grid::<Cell>::new(4, 80, 1);
        grid.enable_history_compaction();
        for col in (0..80).step_by(2) {
            grid[Line(1)][Column(col)].flags.insert(Flags::BOLD);
        }
        let expected = grid[Line(1)].clone();
        grid[Line(3)][Column(0)].c = 'z';
        grid.scroll_up(&(Line(0)..Line(3)), 2);
        assert!(matches!(grid[Line(-1)].inner, Cells::Live(_)));
        assert_eq!(grid[Line(-1)], expected);
        assert_eq!(grid[Line(3)][Column(0)].c, 'z');
        for line in [1, 2] {
            assert!(grid[Line(line)][..].iter().all(|cell| *cell == Cell::default()));
        }
    }

    #[test]
    fn automatic_compaction_is_local_to_the_primary_grid_and_survives_reset() {
        use crate::event::VoidListener;
        use crate::event_loop::StreamProcessor;
        use crate::index::Line;
        use crate::term::{Term, test::TermSize};

        let size = TermSize::new(80, 2);
        let mut term = Term::new(Default::default(), &size, VoidListener);
        let mut stream = StreamProcessor::default();
        stream.feed(&mut term, &VoidListener, b"ordinary\r\noutput\r\n");
        assert!(matches!(term.grid()[Line(-1)].inner, Cells::Live(_)));

        term.swap_alt();
        term.enable_scrollback_compaction();
        term.swap_alt();
        stream.feed(&mut term, &VoidListener, b"new\r\n");
        assert!(matches!(term.grid()[Line(-2)].inner, Cells::Live(_)));
        assert!(matches!(term.grid()[Line(-1)].inner, Cells::Cold(_)));

        stream.feed(&mut term, &VoidListener, b"\x1bcfirst\r\nsecond\r\n");
        assert!(matches!(term.grid()[Line(-1)].inner, Cells::Cold(_)));
        assert_eq!(term.grid()[Line(-1)][Column(0)].c, 'f');
    }

    #[test]
    fn automatic_compaction_bounds_four_full_histories_and_only_visits_new_rows() {
        use crate::event::VoidListener;
        use crate::event_loop::StreamProcessor;
        use crate::grid::Dimensions;
        use crate::index::Line;
        use crate::term::{Config, Term, test::TermSize};

        let size = TermSize::new(80, 24);
        let mut terms = std::array::from_fn::<_, 4, _>(|_| {
            let config = Config { scrolling_history: 10_000, ..Default::default() };
            let mut term = Term::new(config, &size, VoidListener);
            term.enable_scrollback_compaction();
            term
        });
        let output = b"short output\r\n".repeat(10_000 + 23 + 100);
        let mut retained = 0;
        for term in &mut terms {
            let mut stream = StreamProcessor::default();
            stream.feed(term, &VoidListener, &output);
            assert_eq!(term.history_size(), 10_000);
            assert_eq!(term.grid().scrolled_out(), 100);
            #[cfg(feature = "serde")]
            drop(term.checkpoint());
            for line in -10_000..0 {
                let Cells::Cold(row) = &term.grid()[Line(line)].inner else {
                    panic!("dense history at {line}");
                };
                let packed = row.packed.lock();
                let packed = packed.as_ref().expect("checkpoint must leave history packed");
                assert_eq!(packed.text.len(), 12);
                retained += size_of::<Row<Cell>>() + packed.bytes();
            }
            for line in 0..24 {
                assert!(matches!(term.grid()[Line(line)].inner, Cells::Live(_)));
            }

            // Indexed reads thaw a row. Neither an echo nor a scroll should revisit it.
            assert_eq!(term.grid()[Line(-1)][Column(0)].c, 's');
            stream.feed(term, &VoidListener, b"x");
            stream.feed(term, &VoidListener, b"\r\n");
            let Cells::Cold(old) = &term.grid()[Line(-2)].inner else { panic!() };
            assert!(old.cells.get().is_some());
            let Cells::Cold(new) = &term.grid()[Line(-1)].inner else { panic!() };
            assert!(new.cells.get().is_none());
        }
        // Logical row storage including backing capacities, excluding allocator overhead.
        let dense = 4 * 10_000 * (size_of::<Row<Cell>>() + 80 * size_of::<Cell>());
        eprintln!("4 × 10,000 short history rows at 80 columns: {retained} vs {dense} dense bytes");
        assert!(retained < dense / 8);
    }

    #[test]
    fn automatic_compaction_packs_only_restored_rows_at_either_width() {
        use crate::grid::Grid;
        use crate::index::Line;

        for columns in [80, 120] {
            let mut grid = Grid::<Cell>::new(3, 80, 3);
            grid.increase_scroll_limit(1);
            grid[Line(-1)][Column(0)].c = 'x';
            grid.enable_history_compaction();
            let rows = ['a', 'b', 'c'].map(|c| vec![Cell { c, ..Cell::default() }]);
            grid.seed_scrollback(columns, rows.into());
            assert!(matches!(grid[Line(-1)].inner, Cells::Live(_)));
            for (line, expected) in [(-3, 'b'), (-2, 'c')] {
                assert!(matches!(grid[Line(line)].inner, Cells::Cold(_)));
                assert_eq!(grid[Line(line)][Column(0)].c, expected);
            }
            assert_eq!(grid[Line(-1)][Column(0)].c, 'x');
        }
    }

    #[test]
    fn recycling_packed_rows_releases_images_and_resets_background_without_decoding() {
        use std::sync::Arc;

        use crate::inline_image::{ImageCell, ImageIdentity};
        use crate::vte::ansi::Color;

        let mut row = Row::<Cell>::new(80);
        let image = ImageIdentity::new();
        let owner = Arc::downgrade(&image);
        row[Column(0)].set_image(ImageCell { image, column: 0, row: 0, placement: None });
        row[Column(5)].c = 'x';
        row.compact();
        let Cells::Cold(cold) = &mut row.inner else { panic!() };
        cold.expand = |_| panic!("discard and reset must not decode the outgoing row");
        row.discard();
        assert!(owner.upgrade().is_none());
        let template = Cell { c: 'y', bg: Color::Indexed(42), ..Cell::default() };
        row.reset(&template);
        assert_eq!(row.occ, 0);
        assert_eq!(row.len(), 80);
        assert!(row[..].iter().all(|cell| *cell == Cell::from(template.bg)));
    }

    #[test]
    fn current_viewport_stays_hot_and_reading_history_thaws_one_row() {
        use crate::grid::{Grid, Scroll};
        use crate::index::Line;

        let mut grid = Grid::<Cell>::new(4, 120, 100);
        grid.increase_scroll_limit(50);
        grid.scroll_display(Scroll::Delta(10));
        let mut next = Some(0);
        while let Some(offset) = next {
            next = grid.compact_history_batch(offset);
        }
        assert_eq!(grid.display_offset(), 10);
        let cold =
            |n| matches!(&grid[Line(n)].inner, Cells::Cold(row) if row.cells.get().is_none());
        for n in -50..4 {
            assert_eq!(cold(n), n < 0 && !(-10..-6).contains(&n), "line {n}");
        }
        assert_eq!(grid[Line(-11)][Column(0)], Cell::default());
        assert!(!cold(-11));
        assert!(cold(-12));
    }

    #[test]
    fn text_scans_preserve_compressed_rows_including_wrapped_wide_neighbors() {
        use crate::event::VoidListener;
        use crate::grid::Dimensions;
        use crate::index::{Line, Point, Side};
        use crate::selection::{Selection, SelectionType};
        use crate::term::{Term, test::TermSize};
        use crate::vte::ansi::Processor;

        let mut term = Term::new(Default::default(), &TermSize::new(120, 2), VoidListener);
        let mut parser: Processor = Processor::new();
        let prefix = "x".repeat(119);
        let input = format!("{prefix}界e\u{301}\r\n\r\na\tb\r\nlive\r\n");
        parser.advance(&mut term, input.as_bytes());
        assert_eq!(term.history_size(), 4);
        let start = Point::new(Line(-4), Column(0));
        let end = Point::new(Line(-1), Column(119));
        let mut block = Selection::new(SelectionType::Block, start, Side::Left);
        block.update(Point::new(Line(-1), Column(4)), Side::Right);
        term.selection = Some(block);
        let check = |term: &Term<VoidListener>| {
            assert_eq!(term.bounds_to_string(start, end), format!("{prefix}界e\u{301}\n\na\tb"));
            assert_eq!(term.line_to_string(Line(-4), Column(118)..Column(119), true), "x界");
            assert_eq!(term.line_to_string(Line(-4), Column(118)..Column(119), false), "x");
            assert_eq!(term.selection_to_string().as_deref(), Some("xxxxx\n界e\u{301}\n\na"));
        };
        check(&term);
        assert_eq!(term.compact_scrollback_batch(0), None);
        check(&term);
        for n in -4..0 {
            let Cells::Cold(row) = &term.grid()[Line(n)].inner else { panic!("not compact") };
            assert!(row.cells.get().is_none(), "expanded row {n}");
        }
        assert_eq!(term.grid()[Line(-3)][Column(0)].c, '界');
        check(&term);
    }

    #[test]
    fn chunked_search_does_not_cache_expanded_history() {
        use crate::event::VoidListener;
        use crate::grid::Dimensions;
        use crate::index::Line;
        use crate::term::{Term, test::TermSize};
        use crate::vte::ansi::Processor;

        let mut term = Term::new(Default::default(), &TermSize::new(120, 4), VoidListener);
        let mut parser: Processor = Processor::new();
        parser.advance(&mut term, "界e\u{301}\r\n".repeat(43).as_bytes());
        assert_eq!(term.history_size(), 40);
        let span = term.reading_span();
        let read = |term: &Term<VoidListener>, cursor| {
            term.reading_chunk(span, cursor, 4096, 32768).unwrap()
        };
        let first = read(&term, None);
        assert_ne!(first.next.unwrap().column, 0);
        let last = read(&term, first.next);
        assert!(last.next.is_none());

        let mut next = Some(0);
        while let Some(offset) = next {
            next = term.compact_scrollback_batch(offset);
        }
        assert_eq!(read(&term, None), first);
        assert_eq!(read(&term, first.next), last);
        for n in -40..0 {
            let Cells::Cold(row) = &term.grid()[Line(n)].inner else { panic!("not compact") };
            assert!(row.cells.get().is_none(), "expanded row {n}");
        }
    }

    #[test]
    fn sleep_snapshot_keeps_scanned_history_compressed() {
        use crate::event::VoidListener;
        use crate::grid::Dimensions;
        use crate::index::{Line, Point};
        use crate::term::{Term, test::TermSize};
        use crate::vte::ansi::Processor;

        let size = TermSize::new(120, 2);
        let mut term = Term::new(Default::default(), &size, VoidListener);
        let mut parser: Processor = Processor::new();
        let lines: Vec<_> = (0..129).map(|n| format!("{n}界e\u{301}")).collect();
        for line in &lines {
            parser.advance(&mut term, format!("{line}\r\n").as_bytes());
        }
        term.nebula_add_prompt_mark();
        term.nebula_mark_prompt_input();
        assert_eq!(term.history_size(), 128);
        let mut next = Some(0);
        while let Some(offset) = next {
            next = term.compact_scrollback_batch(offset);
        }

        // The newest lines contain three digits, a wide glyph and its spacer,
        // and a base character with one combining mark.
        let row_bytes = size_of::<Vec<Cell>>() + 6 * size_of::<Cell>() + size_of::<char>();
        for (budget, expected) in [(3 * row_bytes - 1, 2), (3 * row_bytes, 3), (1024 * 1024, 129)] {
            let snapshot = term.capture_scrollback(budget).unwrap();
            assert_eq!(snapshot.was_truncated(), expected < lines.len());
            for n in -128..0 {
                let Cells::Cold(row) = &term.grid()[Line(n)].inner else { panic!("not compact") };
                assert!(row.cells.get().is_none(), "expanded row {n} with budget {budget}");
            }

            let mut resumed = Term::new(Default::default(), &size, VoidListener);
            resumed.seed_scrollback(snapshot);
            resumed.nebula_add_prompt_mark();
            let saved = resumed.history_size();
            assert_eq!(saved, expected);
            let newest = &resumed.grid()[Line(-1)];
            assert!(newest[Column(3)].flags.contains(Flags::WIDE_CHAR));
            assert!(newest[Column(4)].flags.contains(Flags::WIDE_CHAR_SPACER));
            assert_eq!(newest[Column(5)].zerowidth(), Some(['\u{301}'].as_slice()));
            let start = Point::new(resumed.topmost_line(), Column(0));
            let end = Point::new(Line(-1), resumed.last_column());
            assert_eq!(
                resumed.bounds_to_string(start, end),
                lines[lines.len() - saved..].join("\n")
            );
        }
    }

    #[test]
    fn leading_marker_scan_keeps_history_cold_and_ignores_later_columns() {
        use crate::inline_content::{Marker, Packet, Registry};

        let surface = Registry::default()
            .apply(Packet::Begin {
                wire_id: 1,
                rows: 2,
                mime: "text/plain".into(),
                title: String::new(),
            })
            .unwrap();
        for (column, offset) in [(0, 0), (0, 1), (3, 0)] {
            let marker = Marker { surface: surface.clone(), row: offset };
            let mut row = Row::<Cell>::new(120);
            row[Column(column)].set_inline_marker(marker.clone());
            let expected = (column == 0).then_some(marker);
            assert_eq!(row.leading_inline_marker(), expected);
            row.compact();
            assert!(row.resize_cold_padding(100));
            assert_eq!(row.leading_inline_marker(), expected);
            let Cells::Cold(cold) = &row.inner else { panic!("expected a compact row") };
            assert!(cold.cells.get().is_none());
            assert_eq!(row[Column(0)].inline_marker(), expected.as_ref());
            assert_eq!(row.leading_inline_marker(), expected);
        }
    }

    #[test]
    fn resizing_default_padding_keeps_short_history_cold_until_read() {
        use crate::grid::Grid;
        use crate::index::Line;

        let mut grid = Grid::<Cell>::new(4, 120, 100);
        grid.increase_scroll_limit(60);
        for n in -60..0 {
            let row = &mut grid[Line(n)];
            row[Column(1)].c = 'x';
            row[Column(3)].flags.insert(Flags::BOLD);
            row[Column(119)].c = ' ';
            row.compact();
        }
        for columns in [150, 80, 92, 50] {
            grid.resize(true, 4, columns);
            let row = &grid[Line(-30)];
            assert!(row.leading_inline_marker().is_none());
            let Cells::Cold(cold) = &row.inner else { panic!("padding must stay compact") };
            assert!(cold.cells.get().is_none());
            assert!(row.occ <= columns);
        }
        let row = &grid[Line(-30)];
        assert_eq!(row.len(), 50);
        assert_eq!(row[Column(1)].c, 'x');
        assert!(row[Column(3)].flags.contains(Flags::BOLD));
        assert_eq!(row[Column(49)], Cell::default());
        grid.resize(true, 4, 82);
        assert_eq!(grid[Line(-30)].len(), 82, "an already expanded row grows normally");
        let untouched = &mut grid[Line(-31)];
        untouched[Column(81)].c = 'y';
        assert_eq!(untouched[Column(1)].c, 'x');
    }

    #[test]
    fn concurrent_reads_share_one_expansion_and_release_the_packed_buffers() {
        use std::sync::Barrier;

        let mut row = Row::<Cell>::new(120);
        row[Column(2)].c = 'x';
        row.compact();
        assert!(row.resize_cold_padding(80));
        let start = Barrier::new(3);
        std::thread::scope(|scope| {
            scope.spawn(|| {
                start.wait();
                let mut scratch = Row::default();
                assert_eq!(row.for_text(&mut scratch)[Column(2)].c, 'x');
            });
            let read = || {
                start.wait();
                assert_eq!(row.len(), 80);
                &row[Column(2)]
            };
            let other = scope.spawn(read);
            let cell = read();
            assert_eq!(cell.c, 'x');
            assert!(std::ptr::eq(cell, other.join().unwrap()));
        });
        let Cells::Cold(cold) = &mut row.inner else { panic!("expected shared expansion") };
        assert!(cold.packed.get_mut().is_none());
    }

    #[test]
    fn cold_reflow_matches_dense_rows_at_wrapped_wide_boundaries() {
        use crate::grid::{Dimensions as _, Grid};
        use crate::index::Line;

        let mut original = Grid::<Cell>::new(4, 120, 100);
        original.increase_scroll_limit(16);
        for col in 0..120 {
            original[Line(-12)][Column(col)].c = 'x';
        }
        original[Line(-12)][Column(119)].flags.insert(Flags::WRAPLINE);
        original[Line(-11)][Column(0)].c = '界';
        original[Line(-11)][Column(0)].flags.insert(Flags::WIDE_CHAR);
        original[Line(-11)][Column(1)].flags.insert(Flags::WIDE_CHAR_SPACER);
        original[Line(-11)][Column(2)].c = 'z';
        for columns in [80, 121, 122, 150] {
            let mut dense = original.clone();
            let mut cold = original.clone();
            assert_eq!(cold.compact_history_batch(0), None);
            dense.resize(true, 4, columns);
            cold.resize(true, 4, columns);
            assert_eq!(cold.history_size(), dense.history_size());
            for n in dense.topmost_line().0..4 {
                assert_eq!(cold[Line(n)], dense[Line(n)], "width {columns}, row {n}");
            }
        }
    }

    #[test]
    fn shrinking_rotated_history_discards_cached_images_but_never_thaws_dropped_rows() {
        use std::sync::Arc;

        use crate::grid::Grid;
        use crate::index::Line;
        use crate::inline_image::{ImageCell, ImageIdentity};

        let mut grid = Grid::<Cell>::new(4, 120, 64);
        grid.increase_scroll_limit(64);
        grid.raw.rotate(-2);
        grid[Line(-1)][Column(0)].c = 'a';
        grid[Line(0)][Column(0)].c = 'b';
        let image = ImageIdentity::new();
        let pixels = Arc::downgrade(&image);
        grid[Line(-64)][Column(0)].set_image(ImageCell {
            image,
            column: 0,
            row: 0,
            placement: None,
        });
        grid[Line(-64)].compact();
        grid.update_history(63);
        assert!(pixels.upgrade().is_none(), "a reusable row cannot retain the image");

        let owner = ImageIdentity::new();
        let released = Arc::downgrade(&owner);
        let row = &mut grid[Line(-63)];
        row[Column(0)].set_image(ImageCell { image: owner, column: 0, row: 0, placement: None });
        row.compact();
        let Cells::Cold(cold) = &mut row.inner else { panic!("expected a cold image row") };
        cold.expand = |_| panic!("truncation must drop the cold initializer without running it");
        grid.update_history(1);
        assert!(released.upgrade().is_none());
        assert_eq!(grid[Line(-1)][Column(0)].c, 'a');
        assert_eq!(grid[Line(0)][Column(0)].c, 'b');
    }

    #[test]
    fn cold_rows_are_lazy_and_mutable_after_reading() {
        let mut row = Row::<Cell>::new(120);
        row[Column(0)].c = 'x';
        row[Column(1)].flags.insert(Flags::BOLD);
        row[Column(119)].flags.insert(Flags::WRAPLINE);
        let before = row.clone();
        row.compact();
        row.compact();
        assert!(matches!(&row.inner, Cells::Cold(cold) if cold.cells.get().is_none()));
        assert_eq!(row, before);
        assert_eq!(row.occ, before.occ);
        row[Column(1)].c = 'z';
        assert!(matches!(&row.inner, Cells::Live(_)));
        assert_eq!(row[Column(1)].c, 'z');
        assert!(row[Column(119)].flags.contains(Flags::WRAPLINE));
    }

    #[test]
    fn style_runs_use_the_remaining_budget_without_rounding_past_it() {
        let mut cells = vec![Cell { c: 'x', ..Cell::default() }; 120];
        let limit = std::mem::size_of_val(&cells[..]) / 2;
        let plain = Packed::encode(&cells).unwrap();
        let runs = (limit - plain.bytes()) / size_of::<(usize, Cell)>();
        assert!(runs > 0 && runs < cells.len());
        for i in 0..runs {
            if i % 2 == 0 {
                cells[i].flags.insert(Flags::BOLD);
            }
        }
        // Continue the last run all the way to the end.
        let last = cells[runs - 1].flags;
        for cell in &mut cells[runs..] {
            cell.flags = last;
        }
        let packed = Packed::encode(&cells).unwrap();
        assert_eq!(packed.styles.len(), runs);
        assert!(packed.bytes() <= limit);
        assert_eq!(packed.expand(), cells);
        cells[runs].flags.toggle(Flags::BOLD);
        assert!(Packed::encode(&cells).is_none());
    }

    #[test]
    fn skip_incompressible_rows_and_bound_retained_payload_for_plain_output() {
        let mut row = Row::<Cell>::new(120);
        for i in 0..120 {
            row[Column(i)].c = 'a';
        }
        let dense = row.len() * size_of::<Cell>();
        let packed = Packed::encode(&row[..]).unwrap();
        eprintln!("120 printable columns: {dense} dense bytes, {} packed bytes", packed.bytes());
        assert!(packed.bytes() < dense / 4);
        for i in (0..120).step_by(2) {
            row[Column(i)].flags.insert(Flags::BOLD);
        }
        row.compact();
        assert!(matches!(row.inner, Cells::Live(_)));
    }

    #[cfg(feature = "serde")]
    #[test]
    fn cold_rows_keep_the_snapshot_format() {
        let mut row = Row::<Cell>::new(80);
        row[Column(1)].c = 'x';
        let json = serde_json::to_string(&row).unwrap();
        row.compact();
        assert_eq!(serde_json::to_string(&row).unwrap(), json);
        assert_eq!(serde_json::from_str::<Row<Cell>>(&json).unwrap(), row);
    }
}
