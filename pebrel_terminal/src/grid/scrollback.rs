use std::mem;

use super::{Dimensions as _, Grid};
use crate::index::{Column, Line};
use crate::term::cell::Cell;

impl Grid<Cell> {
    pub(super) fn visible_history(&self) -> std::ops::Range<usize> {
        self.display_offset().saturating_sub(self.screen_lines())..self.display_offset()
    }

    pub(crate) fn compact_history_batch(&mut self, offset: usize) -> Option<usize> {
        let rows = (4096 / self.columns().max(1)).clamp(1, 128);
        let end = self.history_size().min(offset.saturating_add(rows));
        let visible = self.visible_history();
        for i in offset..end {
            if !visible.contains(&i) {
                self.raw[Line(-1 - i as i32)].compact();
            }
        }
        (end < self.history_size()).then_some(end)
    }

    /// Seed only history; the fresh PTY owns all live-screen coordinates and modes.
    pub(crate) fn seed_scrollback(&mut self, columns: usize, rows: Vec<Vec<Cell>>) {
        let existing = self.history_size();
        let available = self.max_scroll_limit - existing;
        if rows.is_empty() || available == 0 {
            return;
        }
        if columns == self.columns() {
            self.prepend_saved_rows(rows);
            return;
        }
        // Only a width change needs a separate grid for reflow.
        let lines = self.screen_lines();
        let visible_columns = self.columns();
        let mut history = Grid::new(lines, columns, self.max_scroll_limit);
        history.prepend_saved_rows(rows);
        history.resize(true, lines, visible_columns);
        let insert = history.history_size().min(available);
        self.increase_scroll_limit(insert);
        for line in -(insert as i32)..0 {
            mem::swap(&mut self.raw[Line(line - existing as i32)], &mut history.raw[Line(line)]);
        }
    }

    fn prepend_saved_rows(&mut self, rows: Vec<Vec<Cell>>) {
        let existing = self.history_size();
        let insert = rows.len().min(self.max_scroll_limit - existing);
        self.increase_scroll_limit(insert);
        for (i, cells) in rows.into_iter().rev().take(insert).enumerate() {
            let row = &mut self.raw[Line(-1 - (existing + i) as i32)];
            // A recycled slot can still contain the suffix of a longer old line.
            row.reset(&Cell::default());
            for (column, cell) in cells.into_iter().enumerate() {
                row[Column(column)] = cell;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::grid::Scroll;

    #[test]
    fn same_width_restore_reuses_clean_slots_before_existing_output() {
        let mut grid = Grid::<Cell>::new(3, 8, 3);
        grid.increase_scroll_limit(3);
        grid[Line(-3)][Column(7)].c = 'x';
        grid[Line(-2)][Column(6)].c = 'y';
        grid[Line(-1)][Column(0)].c = 'z';
        grid[Line(0)][Column(0)].c = '>';
        let cached = grid[Line(-3)][..].as_ptr();
        grid.decrease_scroll_limit(2);
        grid.scroll_display(Scroll::Top);

        let rows = ['a', 'b', 'c'].map(|c| vec![Cell { c, ..Cell::default() }]);
        grid.seed_scrollback(8, rows.into());

        assert_eq!(grid[Line(-3)][..].as_ptr(), cached);
        assert_eq!(grid.display_offset(), 1);
        for (line, expected) in [(-3, 'b'), (-2, 'c'), (-1, 'z'), (0, '>')] {
            assert_eq!(grid[Line(line)][Column(0)].c, expected);
            assert!(grid[Line(line)][Column(1)..].iter().all(|cell| *cell == Cell::default()));
        }
    }
}
