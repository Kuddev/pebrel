//! Convert between VT cursor addresses and physical grid rows at the current origin.

use super::{Column, Dimensions, Line, Term, TermMode};

impl<T> Term<T> {
    fn cursor_address_origin(&self) -> Line {
        if self.mode.contains(TermMode::ORIGIN) { self.scroll_region.start } else { Line(0) }
    }

    pub(super) fn cursor_address_line(&self) -> Line {
        self.grid.cursor.point.line - self.cursor_address_origin()
    }

    pub(super) fn set_cursor_address(&mut self, line: Line, column: Column) {
        let origin = self.cursor_address_origin();
        let bottom = if self.mode.contains(TermMode::ORIGIN) {
            self.scroll_region.end - 1
        } else {
            self.bottommost_line()
        };
        self.set_cursor_position((line + origin).clamp(origin, bottom), column);
    }

    pub(super) fn set_relative_cursor_position(&mut self, line: Line, column: Column) {
        // Relative motion stops at each margin unless the cursor is already beyond it.
        // Both the current and target rows are physical, even in origin mode.
        let current = self.grid.cursor.point.line;
        let origin_mode = self.mode.contains(TermMode::ORIGIN);
        let top = if origin_mode || current >= self.scroll_region.start {
            self.scroll_region.start
        } else {
            Line(0)
        };
        let bottom = if origin_mode || current < self.scroll_region.end {
            self.scroll_region.end - 1
        } else {
            self.bottommost_line()
        };
        self.set_cursor_position(line.clamp(top, bottom), column);
    }

    fn set_cursor_position(&mut self, line: Line, column: Column) {
        self.reset_input_cluster();
        self.damage_cursor();
        self.grid.cursor.point.line = line;
        self.grid.cursor.point.column = column.min(self.last_column());
        self.damage_cursor();
        self.grid.cursor.input_needs_wrap = false;
    }
}
