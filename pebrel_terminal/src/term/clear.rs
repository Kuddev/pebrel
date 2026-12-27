//! 清屏与滚动历史清除的网格、选区及阅读位置合同。
use super::{Boundary, Column, Dimensions, EventListener, Flags, Line, Term, TermMode, ansi, cmp};
use crate::selection::SelectionType;

impl<T: EventListener> Term<T> {
    /// EL, ECH and the partial row of ED erase a half-open column range.
    /// A TUI can refresh a status suffix while a user is dragging a fixed ID
    /// on the same row. Do not discard that selection until its cells change.
    pub(super) fn invalidate_erased_cells(&mut self, line: Line, left: Column, right: Column) {
        let Some(selection) = &self.selection else { return };
        if left >= right || !selection.intersects_range(line..=line) {
            return;
        }
        // Semantic and logical-line extents depend on surrounding text. Keep
        // the existing conservative invalidation for these dynamic selections.
        if matches!(selection.ty, SelectionType::Simple | SelectionType::Block) {
            // A zero-width mouse press has no range yet and still owns the drag.
            let Some(range) = selection.to_range(self) else { return };
            if line < range.start.line || line > range.end.line {
                return;
            }
            let mut first = if range.is_block || line == range.start.line {
                range.start.column
            } else {
                Column(0)
            };
            let mut last = if range.is_block || line == range.end.line {
                range.end.column
            } else {
                self.last_column()
            };
            // Either half of a wide glyph can supply selected text. Check the
            // flags before clearing the row and never expand across a row edge.
            if first > 0
                && first < self.columns()
                && self.grid[line][first].flags.contains(Flags::WIDE_CHAR_SPACER)
            {
                first -= 1;
            }
            if last < self.last_column() && self.grid[line][last].flags.contains(Flags::WIDE_CHAR) {
                last += 1;
            }
            if right <= first || left > last {
                return;
            }
        }
        self.selection = None;
    }

    fn invalidate_erased_rows(&mut self, rows: std::ops::Range<Line>) {
        let Some(selection) = &self.selection else { return };
        if rows.is_empty() || !selection.intersects_range(rows.clone()) {
            return;
        }
        // A drag can end just to the left of column zero. Its last selected
        // cell then belongs to the preceding row, not the raw mouse anchor.
        if matches!(selection.ty, SelectionType::Simple | SelectionType::Block)
            && let Some(range) = selection.to_range(self)
            && (range.end.line < rows.start || range.start.line >= rows.end)
        {
            return;
        }
        self.selection = None;
    }

    pub(super) fn clear_screen_contents(&mut self, mode: ansi::ClearMode) {
        if matches!(mode, ansi::ClearMode::Saved) {
            self.reading.invalidate();
        }
        self.observe_redraw_clear(&mode);
        log::trace!("Clearing screen: {mode:?}");
        let bg = self.grid.cursor.template.bg;
        let screen_lines = self.screen_lines();

        match mode {
            ansi::ClearMode::Above => {
                let cursor = self.grid.cursor.point;
                let end = cmp::min(cursor.column + 1, Column(self.columns()));
                self.invalidate_erased_cells(cursor.line, Column(0), end);
                self.grid.reset_region(..cursor.line);
                for cell in &mut self.grid[cursor.line][..end] {
                    *cell = bg.into();
                }
                self.invalidate_erased_rows(Line(0)..cursor.line);
            },
            ansi::ClearMode::Below => {
                let cursor = self.grid.cursor.point;
                self.invalidate_erased_cells(cursor.line, cursor.column, Column(self.columns()));
                for cell in &mut self.grid[cursor.line][cursor.column..] {
                    *cell = bg.into();
                }
                if (cursor.line.0 as usize) < screen_lines - 1 {
                    self.grid.reset_region((cursor.line + 1)..);
                }
                self.invalidate_erased_rows((cursor.line + 1)..Line(screen_lines as i32));
            },
            ansi::ClearMode::All => {
                if self.mode.contains(TermMode::ALT_SCREEN) {
                    self.grid.reset_region(..);
                } else {
                    let old_offset = self.grid.display_offset();
                    self.grid.clear_viewport();
                    let lines = self.grid.display_offset().saturating_sub(old_offset);
                    self.vi_mode_cursor.point.line =
                        (self.vi_mode_cursor.point.line - lines).grid_clamp(self, Boundary::Grid);
                }
                self.selection = None;
            },
            ansi::ClearMode::Saved if self.history_size() > 0 => {
                self.grid.clear_history();
                self.vi_mode_cursor.point.line =
                    self.vi_mode_cursor.point.line.grid_clamp(self, Boundary::Cursor);
                self.selection = self.selection.take().filter(|s| !s.intersects_range(..Line(0)));
            },
            ansi::ClearMode::Saved => (),
        }
        if matches!(mode, ansi::ClearMode::Saved) && !self.mode.contains(TermMode::ALT_SCREEN) {
            self.finish_scrollback_startup();
        }
        self.mark_fully_damaged();
    }
}

#[cfg(test)]
mod tests;
