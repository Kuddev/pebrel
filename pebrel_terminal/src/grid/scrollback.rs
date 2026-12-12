use std::mem;

use super::{Dimensions as _, Grid, Row};
use crate::index::{Column, Line};
use crate::term::cell::Cell;

impl Grid<Cell> {
    pub(crate) fn compact_history_batch(&mut self, offset: usize) -> Option<usize> {
        let rows = (4096 / self.columns().max(1)).clamp(1, 128);
        let end = self.history_size().min(offset.saturating_add(rows));
        let visible =
            self.display_offset().saturating_sub(self.screen_lines())..self.display_offset();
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
        let keep = rows.len().min(self.max_scroll_limit);
        if keep == 0 || available == 0 {
            return;
        }
        let lines = self.screen_lines();
        let visible_columns = self.columns();
        let mut history = Grid::new(lines, columns, self.max_scroll_limit);
        history.increase_scroll_limit(keep);
        let skip = rows.len() - keep;
        for (index, cells) in rows.into_iter().skip(skip).enumerate() {
            let mut row = Row::new(columns);
            for (column, cell) in cells.into_iter().enumerate() {
                row[Column(column)] = cell;
            }
            history.raw[Line(index as i32 - keep as i32)] = row;
        }
        history.resize(true, lines, visible_columns);
        let insert = history.history_size().min(available);
        self.increase_scroll_limit(insert);
        for line in -(insert as i32)..0 {
            mem::swap(&mut self.raw[Line(line - existing as i32)], &mut history.raw[Line(line)]);
        }
    }
}
