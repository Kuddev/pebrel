//! Convert between VT cursor addresses and physical grid rows at the current origin.

use log::trace;

use super::{Column, Dimensions, Line, Term, TermMode};

impl<T> Term<T> {
    pub(super) fn save_cursor_state(&mut self) {
        trace!("Saving cursor position");
        self.grid.saved_cursor = self.grid.cursor.clone();
        self.grid.saved_origin = self.mode.contains(TermMode::ORIGIN);
    }

    pub(super) fn restore_cursor_state(&mut self) {
        self.reset_input_cluster();
        trace!("Restoring cursor position");
        self.damage_cursor();
        self.grid.cursor = self.grid.saved_cursor.clone();
        self.restore_cursor_origin();
        self.damage_cursor();
    }

    pub(super) fn restore_cursor_origin(&mut self) {
        self.mode.set(TermMode::ORIGIN, self.grid.saved_origin);
        if self.grid.saved_origin {
            // Saved rows are physical. Margins may have changed since DECSC, so
            // constrain the row without adding the origin or clearing pending wrap.
            let line = &mut self.grid.cursor.point.line;
            *line = (*line).clamp(self.scroll_region.start, self.scroll_region.end - 1);
        }
    }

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
