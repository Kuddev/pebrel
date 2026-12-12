//! Cold rows keep cell attributes as runs. Reading a row restores only that
//! row; the initializer and its compact backing buffers are then dropped.
use std::ops::{Deref, DerefMut};
use std::sync::LazyLock;

use super::Row;
use crate::term::cell::Cell;

type Thaw<T> = Box<dyn FnOnce() -> Vec<T> + Send + Sync>;
type Cold<T> = LazyLock<Vec<T>, Thaw<T>>;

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
            Self::Cold(row) => LazyLock::force(row),
        }
    }
}

impl<T> DerefMut for Cells<T> {
    #[inline]
    fn deref_mut(&mut self) -> &mut Self::Target {
        if let Self::Cold(row) = self {
            *self = Self::Live(std::mem::take(LazyLock::force_mut(row)));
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

struct Packed {
    width: usize,
    text: Vec<char>,
    styles: Vec<(usize, Cell)>,
}

impl Packed {
    fn encode(row: &[Cell]) -> Option<Self> {
        let blank = Cell::default();
        let used = row.iter().rposition(|cell| *cell != blank).map_or(0, |i| i + 1);
        let limit = std::mem::size_of_val(row) / 2;
        let mut packed = Self { width: row.len(), text: Vec::new(), styles: Vec::new() };
        let style_bytes = limit.checked_sub(packed.bytes() + used * size_of::<char>())?;
        let max_runs = style_bytes / size_of::<(usize, Cell)>();
        let mut last = &blank;
        for (i, cell) in row[..used].iter().enumerate() {
            // Extra data can carry unique hyperlinks, image tiles or inline markers.
            if cell.fg != last.fg
                || cell.bg != last.bg
                || cell.flags != last.flags
                || cell.extra.is_some()
                || last.extra.is_some()
            {
                // Cap the last growth at the remaining budget. A densely styled
                // row can stop here without copying its text or remaining cells.
                let runs = packed.styles.len();
                if runs == max_runs {
                    return None;
                }
                if runs == packed.styles.capacity() {
                    packed.styles.reserve_exact(runs.max(4).min(max_runs - runs));
                }
                packed.styles.push((i, cell.clone()));
                last = cell;
            }
        }
        packed.text = row[..used].iter().map(|cell| cell.c).collect();
        (packed.bytes() <= limit).then_some(packed)
    }

    fn bytes(&self) -> usize {
        size_of::<Cold<Cell>>()
            + size_of::<Self>()
            + self.text.capacity() * size_of::<char>()
            + self.styles.capacity() * size_of::<(usize, Cell)>()
    }

    fn expand(self) -> Vec<Cell> {
        let mut cells = Vec::with_capacity(self.width);
        let mut style = Cell::default();
        let mut styles = self.styles.into_iter().peekable();
        for (i, c) in self.text.into_iter().enumerate() {
            if let Some((_, next)) = styles.next_if(|(start, _)| *start == i) {
                style = next;
            }
            style.c = c;
            cells.push(style.clone());
        }
        cells.resize_with(self.width, Cell::default);
        cells
    }
}

impl Row<Cell> {
    pub(in crate::grid) fn compact(&mut self) {
        if let Cells::Cold(row) = &self.inner
            && LazyLock::get(row).is_none()
        {
            return;
        }
        if let Some(packed) = Packed::encode(&self.inner) {
            self.inner = Cells::Cold(Box::new(LazyLock::new(Box::new(move || packed.expand()))));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::index::Column;
    use crate::term::cell::Flags;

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
            |n| matches!(&grid[Line(n)].inner, Cells::Cold(row) if LazyLock::get(row).is_none());
        for n in -50..4 {
            assert_eq!(cold(n), n < 0 && !(-10..-6).contains(&n), "line {n}");
        }
        assert_eq!(grid[Line(-11)][Column(0)], Cell::default());
        assert!(!cold(-11));
        assert!(cold(-12));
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

        let owner = Arc::new(());
        let released = Arc::downgrade(&owner);
        grid[Line(-63)].inner = Cells::Cold(Box::new(LazyLock::new(Box::new(move || {
            drop(owner);
            panic!("truncation must drop the cold initializer without running it")
        }))));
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
        assert!(matches!(&row.inner, Cells::Cold(cold) if LazyLock::get(cold).is_none()));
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
