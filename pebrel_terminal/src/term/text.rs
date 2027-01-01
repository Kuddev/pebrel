//! Text extraction from terminal selections and buffer ranges.
use std::cmp;
use std::ops::Range;

use super::{Cell, Column, Dimensions, Flags, Line, Point, Term};
use crate::grid::Row;
use crate::selection::{SelectionRange, SelectionType};
use crate::term::cell::LineLength;

impl Row<Cell> {
    /// VT insertion or deletion can leave a spacer at column zero or
    /// separate it from its head. Do not borrow an unrelated neighbour.
    pub(super) fn wide_start(&self, at: Column) -> Column {
        if at > 0
            && self[at].flags.contains(Flags::WIDE_CHAR_SPACER)
            && self[at - 1].flags.contains(Flags::WIDE_CHAR)
        {
            at - 1
        } else {
            at
        }
    }
}

impl<T> Term<T> {
    /// Convert the active selection to a String.
    pub fn selection_to_string(&self) -> Option<String> {
        let selection = self.selection.as_ref()?;
        let SelectionRange { start, end, .. } = selection.to_range(self)?;
        if selection.ty != SelectionType::Block {
            let mut text = self.bounds_to_string(start, end);
            if selection.ty == SelectionType::Lines {
                text.push('\n');
            }
            return Some(text);
        }

        let mut text = String::new();
        let mut scratch = Row::default();
        for line in (start.line.0..=end.line.0).map(Line::from) {
            let base = text.len();
            self.append_line(
                line,
                start.column..end.column,
                line == end.line || start.column.0 != 0,
                &mut scratch,
                &mut text,
            );
            text.truncate(base + text[base..].trim_end().len());
            if line != end.line {
                text.push('\n');
            }
        }
        Some(text)
    }

    /// Convert range between two points to a String.
    pub fn bounds_to_string(&self, start: Point, end: Point) -> String {
        let mut text = String::new();
        let mut scratch = Row::default();
        for line in (start.line.0..=end.line.0).map(Line::from) {
            let start_col = if line == start.line { start.column } else { Column(0) };
            let end_col = if line == end.line { end.column } else { self.last_column() };
            self.append_line(line, start_col..end_col, line == end.line, &mut scratch, &mut text);
        }
        if text.ends_with('\n') {
            text.pop();
        }
        text
    }

    /// 逐行捕获关闭选区末尾补字；普通选区仍可包含下一行的跨行宽字。
    pub(crate) fn line_to_string(
        &self,
        line: Line,
        cols: Range<Column>,
        include_wrapped_wide: bool,
    ) -> String {
        let mut text = String::new();
        self.append_line(line, cols, include_wrapped_wide, &mut Row::default(), &mut text);
        text
    }

    fn append_line(
        &self,
        line: Line,
        mut cols: Range<Column>,
        include_wrapped_wide: bool,
        scratch: &mut Row<Cell>,
        text: &mut String,
    ) {
        let grid_line = self.grid[line].for_text(scratch);
        let line_length = cmp::min(grid_line.line_length(), cols.end + 1);

        cols.start = grid_line.wide_start(cols.start);

        let mut tab_mode = false;
        for column in (cols.start.0..line_length.0).map(Column::from) {
            let cell = &grid_line[column];

            // Skip over cells until next tab-stop once a tab was found.
            if tab_mode {
                if self.tabs[column] || cell.c != ' ' {
                    tab_mode = false;
                } else {
                    continue;
                }
            }

            if cell.c == '\t' {
                tab_mode = true;
            }

            if !cell.flags.intersects(Flags::WIDE_CHAR_SPACER | Flags::LEADING_WIDE_CHAR_SPACER) {
                // Push cells primary character.
                text.push(cell.c);

                // Push zero-width characters.
                for c in cell.zerowidth().into_iter().flatten() {
                    text.push(*c);
                }
            }
        }

        if cols.end >= self.columns() - 1
            && (line_length.0 == 0 || !grid_line[line_length - 1].flags.contains(Flags::WRAPLINE))
        {
            text.push('\n');
        }

        // If wide char is not part of the selection, but leading spacer is, include it.
        if line_length == self.columns()
            && line_length.0 >= 2
            && grid_line[line_length - 1].flags.contains(Flags::LEADING_WIDE_CHAR_SPACER)
            && include_wrapped_wide
            && line < self.bottommost_line()
        {
            let cell = &self.grid[line + 1i32].for_text(scratch)[Column(0)];
            if cell.flags.contains(Flags::WIDE_CHAR) {
                text.push(cell.c);
                text.extend(cell.zerowidth().into_iter().flatten());
            }
        }
    }
}
