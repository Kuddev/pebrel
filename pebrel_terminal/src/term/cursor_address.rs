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
        self.reset_input_cluster();
        self.damage_cursor();
        self.grid.cursor.point.line = (line + origin).clamp(origin, bottom);
        self.grid.cursor.point.column = column.min(self.last_column());
        self.damage_cursor();
        self.grid.cursor.input_needs_wrap = false;
    }
}
