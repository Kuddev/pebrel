//! Defines the Row type which makes up lines in the grid.

use std::cmp::{max, min};
use std::ops::{Index, IndexMut, Range, RangeFrom, RangeFull, RangeTo, RangeToInclusive};
use std::{ptr, slice};

#[cfg(feature = "serde")]
use serde::{Deserialize, Serialize};

use crate::grid::GridCell;
use crate::index::Column;
use crate::term::cell::ResetDiscriminant;

mod cold;
use cold::Cells;

/// Avoid reallocating on every column while still releasing materially oversized rows.
const MIN_RECLAIMABLE_CELLS: usize = 32;

/// A row in the grid.
#[derive(Default, Clone, Debug)]
#[cfg_attr(feature = "serde", derive(Serialize, Deserialize))]
pub struct Row<T> {
    inner: Cells<T>,

    /// Maximum number of occupied entries.
    ///
    /// This is the upper bound on the number of elements in the row, which have been modified
    /// since the last reset. All cells after this point are guaranteed to be equal.
    pub(crate) occ: usize,
}

impl<T: PartialEq> PartialEq for Row<T> {
    fn eq(&self, other: &Self) -> bool {
        self.inner == other.inner
    }
}

impl<T: Default> Row<T> {
    /// Create a new terminal row.
    ///
    /// Ideally the `template` should be `Copy` in all performance sensitive scenarios.
    pub fn new(columns: usize) -> Row<T> {
        debug_assert!(columns >= 1);

        let mut inner: Vec<T> = Vec::with_capacity(columns);

        // This is a slightly optimized version of `std::vec::Vec::resize`.
        unsafe {
            let mut ptr = inner.as_mut_ptr();

            for _ in 1..columns {
                ptr::write(ptr, T::default());
                ptr = ptr.offset(1);
            }
            ptr::write(ptr, T::default());

            inner.set_len(columns);
        }

        Row { inner: Cells::Live(inner), occ: 0 }
    }

    /// Increase the number of columns in the row.
    #[inline]
    pub fn grow(&mut self, columns: usize) {
        if self.inner.len() >= columns {
            return;
        }

        // The old padding may have a different background from the new
        // default suffix. Keep it in the range copied and reset on scroll.
        self.occ = self.inner.len();
        self.inner.resize_with(columns, T::default);
    }

    /// Reduce the number of columns in the row.
    ///
    /// This will return all non-empty cells that were removed.
    pub fn shrink(&mut self, columns: usize) -> Option<Vec<T>>
    where
        T: GridCell,
    {
        self.shrink_with_minimum(columns, 0)
    }

    /// Split cells past `columns`, retaining default cells through `minimum`.
    ///
    /// A cursor can be positioned after default-attribute whitespace which is
    /// intentionally absent from the row's visible content. Reflow still has
    /// to move those cells: ConPTY measures the cursor's column as content for
    /// this purpose, otherwise its following absolute cursor movement lands on
    /// a different row from the renderer.
    pub fn shrink_with_minimum(&mut self, columns: usize, minimum: usize) -> Option<Vec<T>>
    where
        T: GridCell,
    {
        if self.inner.len() <= columns {
            Self::reclaim_excess_capacity(&mut self.inner, columns);
            return None;
        }

        // Split off cells for a new row.
        let mut new_row = self.inner.split_off(columns);
        let content = new_row.iter().rposition(|c| !c.is_empty()).map_or(0, |i| i + 1);
        let cursor = minimum.saturating_sub(columns).min(new_row.len());
        let index = max(content, cursor);
        new_row.truncate(index);

        Self::reclaim_excess_capacity(&mut self.inner, columns);

        self.occ = min(self.occ, columns);

        if new_row.is_empty() {
            None
        } else {
            // Reflow may grow a short tail back to the new width. Keep that
            // much capacity so reclaiming it does not force an immediate grow.
            Self::reclaim_excess_capacity(&mut new_row, columns);
            Some(new_row)
        }
    }

    #[inline]
    fn reclaim_excess_capacity(cells: &mut Vec<T>, columns: usize) {
        let retained = max(cells.len(), columns);
        let capacity = cells.capacity();
        if capacity.saturating_sub(retained) >= MIN_RECLAIMABLE_CELLS
            && capacity >= retained.saturating_mul(2)
        {
            cells.shrink_to(retained);
        }
    }

    /// Reset all cells in the row to the `template` cell.
    #[inline]
    pub fn reset<D>(&mut self, template: &T)
    where
        T: ResetDiscriminant<D> + GridCell,
        D: PartialEq,
    {
        // A full scrollback ring recycles old history as blank screen rows.
        // Initialize the new cells directly without decoding the outgoing text.
        if let Some(packed) = self.packed_mut() {
            *self = Self::new(packed.width);
        }
        debug_assert!(!self.inner.is_empty());

        // Mark all cells as dirty if template cell changed.
        let len = self.inner.len();
        if self.inner[len - 1].discriminant() != template.discriminant() {
            self.occ = len;
        }

        // Reset every dirty cell in the row.
        for item in &mut self.inner[0..self.occ] {
            item.reset(template);
        }

        self.occ = 0;
    }
}

#[allow(clippy::len_without_is_empty)]
impl<T> Row<T> {
    pub(super) fn discard(&mut self)
    where
        T: GridCell,
    {
        if let Some(packed) = self.packed_mut() {
            // Each transient owner has its own style run, even in a cached row.
            for (_, cell) in &mut packed.styles {
                cell.discard();
            }
            return;
        }
        for cell in &mut self.inner[..self.occ] {
            cell.discard();
        }
    }

    #[inline]
    pub fn from_vec(vec: Vec<T>, occ: usize) -> Row<T> {
        Row { inner: Cells::Live(vec), occ }
    }

    #[inline]
    pub fn len(&self) -> usize {
        self.inner.len()
    }

    #[inline]
    pub fn last(&self) -> Option<&T> {
        self.inner.last()
    }

    #[inline]
    pub fn last_mut(&mut self) -> Option<&mut T> {
        self.occ = self.inner.len();
        self.inner.last_mut()
    }

    #[inline]
    pub fn append(&mut self, vec: &mut Vec<T>)
    where
        T: GridCell,
    {
        self.inner.append(vec);
        self.occ = self.inner.len();
    }

    #[inline]
    pub fn append_front(&mut self, mut vec: Vec<T>) {
        self.occ += vec.len();

        vec.append(&mut self.inner);
        self.inner = Cells::Live(vec);
    }

    /// Check if all cells in the row are empty.
    ///
    /// Must scan the full width, not just `..occ`: `reset` leaves the cells past
    /// `occ` holding the *template*, which is not necessarily empty (a template
    /// carrying a background color makes the row non-clear even with `occ == 0`).
    /// `occ` bounds what was written, not what is blank.
    #[inline]
    pub fn is_clear(&self) -> bool
    where
        T: GridCell,
    {
        self.inner.iter().all(GridCell::is_empty)
    }

    #[inline]
    pub fn front_split_off(&mut self, at: usize) -> Vec<T> {
        self.occ = self.occ.saturating_sub(at);

        let mut split = self.inner.split_off(at);
        std::mem::swap(&mut split, &mut self.inner);
        split
    }
}

impl<'a, T> IntoIterator for &'a Row<T> {
    type IntoIter = slice::Iter<'a, T>;
    type Item = &'a T;

    #[inline]
    fn into_iter(self) -> slice::Iter<'a, T> {
        self.inner.iter()
    }
}

impl<'a, T> IntoIterator for &'a mut Row<T> {
    type IntoIter = slice::IterMut<'a, T>;
    type Item = &'a mut T;

    #[inline]
    fn into_iter(self) -> slice::IterMut<'a, T> {
        self.occ = self.len();
        self.inner.iter_mut()
    }
}

impl<T> Index<Column> for Row<T> {
    type Output = T;

    #[inline]
    fn index(&self, index: Column) -> &T {
        &self.inner[index.0]
    }
}

impl<T> IndexMut<Column> for Row<T> {
    #[inline]
    fn index_mut(&mut self, index: Column) -> &mut T {
        self.occ = max(self.occ, *index + 1);
        &mut self.inner[index.0]
    }
}

impl<T> Index<Range<Column>> for Row<T> {
    type Output = [T];

    #[inline]
    fn index(&self, index: Range<Column>) -> &[T] {
        &self.inner[(index.start.0)..(index.end.0)]
    }
}

impl<T> IndexMut<Range<Column>> for Row<T> {
    #[inline]
    fn index_mut(&mut self, index: Range<Column>) -> &mut [T] {
        self.occ = max(self.occ, *index.end);
        &mut self.inner[(index.start.0)..(index.end.0)]
    }
}

impl<T> Index<RangeTo<Column>> for Row<T> {
    type Output = [T];

    #[inline]
    fn index(&self, index: RangeTo<Column>) -> &[T] {
        &self.inner[..(index.end.0)]
    }
}

impl<T> IndexMut<RangeTo<Column>> for Row<T> {
    #[inline]
    fn index_mut(&mut self, index: RangeTo<Column>) -> &mut [T] {
        self.occ = max(self.occ, *index.end);
        &mut self.inner[..(index.end.0)]
    }
}

impl<T> Index<RangeFrom<Column>> for Row<T> {
    type Output = [T];

    #[inline]
    fn index(&self, index: RangeFrom<Column>) -> &[T] {
        &self.inner[(index.start.0)..]
    }
}

impl<T> IndexMut<RangeFrom<Column>> for Row<T> {
    #[inline]
    fn index_mut(&mut self, index: RangeFrom<Column>) -> &mut [T] {
        self.occ = self.len();
        &mut self.inner[(index.start.0)..]
    }
}

impl<T> Index<RangeFull> for Row<T> {
    type Output = [T];

    #[inline]
    fn index(&self, _: RangeFull) -> &[T] {
        &self.inner[..]
    }
}

impl<T> IndexMut<RangeFull> for Row<T> {
    #[inline]
    fn index_mut(&mut self, _: RangeFull) -> &mut [T] {
        self.occ = self.len();
        &mut self.inner[..]
    }
}

impl<T> Index<RangeToInclusive<Column>> for Row<T> {
    type Output = [T];

    #[inline]
    fn index(&self, index: RangeToInclusive<Column>) -> &[T] {
        &self.inner[..=(index.end.0)]
    }
}

impl<T> IndexMut<RangeToInclusive<Column>> for Row<T> {
    #[inline]
    fn index_mut(&mut self, index: RangeToInclusive<Column>) -> &mut [T] {
        self.occ = max(self.occ, *index.end + 1);
        &mut self.inner[..=(index.end.0)]
    }
}

#[cfg(test)]
mod tests {
    use super::Row;
    use crate::index::Column;
    use crate::term::cell::Cell;

    #[test]
    fn small_width_changes_keep_row_capacity() {
        let mut row = Row::<Cell>::new(100);
        let original_capacity = row.inner.capacity();

        let _ = row.shrink(70);

        assert_eq!(row.len(), 70);
        assert_eq!(row.inner.capacity(), original_capacity);
    }

    #[test]
    fn large_width_changes_reclaim_row_capacity() {
        let mut row = Row::<Cell>::new(100);
        let original_capacity = row.inner.capacity();

        let _ = row.shrink(40);

        assert_eq!(row.len(), 40);
        assert!(row.inner.capacity() < original_capacity);
    }

    #[test]
    fn capacity_reclamation_requires_both_thresholds() {
        for (old, new, reclaim) in [(60, 30, false), (100, 60, false), (64, 32, true)] {
            let mut row = Row::<Cell>::new(old);
            let original_capacity = row.inner.capacity();

            let _ = row.shrink(new);

            assert_eq!(row.inner.capacity() < original_capacity, reclaim, "{old} -> {new}");
        }
    }

    #[test]
    fn short_rows_reclaim_without_losing_occupied_cells() {
        let mut cells = Vec::with_capacity(200);
        cells.resize(20, Cell::default());
        cells[10].c = 'x';
        let mut row = Row::from_vec(cells, 11);

        assert!(row.shrink(40).is_none());

        assert_eq!(row.len(), 20);
        assert_eq!(row.occ, 11);
        assert_eq!(row[Column(10)].c, 'x');
        assert!(row.inner.capacity() < 200);
        let capacity = row.inner.capacity();
        row.grow(40);
        assert_eq!(row.inner.capacity(), capacity);
    }

    #[test]
    fn reclaimed_tail_preserves_content_and_cursor_space_without_regrowing_capacity() {
        let mut row = Row::<Cell>::new(200);
        row[Column(39)].c = 'a';
        row[Column(45)].c = '界';

        let tail = row.shrink_with_minimum(40, 60).unwrap();

        assert_eq!(row.len(), 40);
        assert_eq!(row.occ, 40);
        assert_eq!(row[Column(39)].c, 'a');
        assert_eq!(tail.len(), 20);
        assert_eq!(tail[5].c, '界');
        assert!(tail[6..].iter().all(|cell| *cell == Cell::default()));
        assert!(tail.capacity() < 160);
        let capacity = tail.capacity();
        let mut tail = Row::from_vec(tail, 20);
        tail.grow(40);
        assert_eq!(tail.inner.capacity(), capacity);
    }
}
