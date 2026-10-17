//! Candidate positions and proven Markdown code ranges for one captured grid.
//!
//! Indexing a logical line once avoids rescanning its suffix for every dollar.
//! Code ranges refer to immutable terminal cells; they never change selection
//! or copied text, and an unmatched inline backtick does not claim any text.

use super::scan::TextGrid;
use super::{DelimiterKind, FormulaOverlay, GridPosition};

#[derive(Clone, Debug, Default)]
pub(super) struct CodeRanges(Vec<CodeRange>);

#[derive(Clone, Debug)]
struct CodeRange {
    start: GridPosition,
    end: GridPosition,
    fenced: bool,
}

impl CodeRanges {
    pub(super) fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    pub(super) fn contains(&self, position: GridPosition) -> bool {
        self.0
            .get(self.0.partition_point(|range| range.end <= position))
            .is_some_and(|range| range.start <= position)
    }

    pub(super) fn overlaps(&self, start: GridPosition, end: GridPosition) -> bool {
        self.0
            .get(self.0.partition_point(|range| range.end <= start))
            .is_some_and(|range| range.start < end)
    }

    pub(super) fn covers_overlay(&self, overlay: &FormulaOverlay) -> bool {
        overlay.spans.iter().any(|span| {
            let Ok(row) = usize::try_from(span.row) else { return false };
            self.overlaps(
                GridPosition { row, column: span.start },
                GridPosition { row, column: span.end },
            )
        })
    }

    /// Backticks in a proven TeX text argument belong to the math parser.
    /// Drop only those internal spans, keeping persistence and scanning equal.
    pub(super) fn permits_formula(
        &mut self,
        grid: &TextGrid,
        open: GridPosition,
        after: GridPosition,
        source: &str,
    ) -> bool {
        let first = self.0.partition_point(|range| range.end <= open);
        let mut last = first;
        while last < self.0.len() && self.0[last].start < after {
            let range = &self.0[last];
            if range.fenced || range.start <= open || range.end >= after {
                return false;
            }
            let width = if grid.character(open) == Some('\\') || grid.starts_with(open, &['$', '$'])
            {
                2
            } else {
                1
            };
            let body_start = grid.after(open, width);
            let Some(start) = source_offset(grid, body_start, range.start) else { return false };
            let Some(end) = source_offset(grid, body_start, range.end) else { return false };
            if !tex_text_contains(source, start, end) {
                return false;
            }
            last += 1;
        }
        self.0.drain(first..last);
        true
    }

    fn push(&mut self, start: GridPosition, end: GridPosition, fenced: bool) {
        if let Some(last) = self.0.last_mut()
            && last.end == start
            && last.fenced == fenced
        {
            last.end = end;
        } else {
            self.0.push(CodeRange { start, end, fenced });
        }
    }
}

#[derive(Default)]
pub(super) struct ScanContext {
    pub(super) candidates: Vec<GridPosition>,
    pub(super) code: CodeRanges,
    single_dollar_closers: Vec<GridPosition>,
    display_dollar_closers: Vec<GridPosition>,
    bracket_closers: Vec<GridPosition>,
    paren_closers: Vec<GridPosition>,
    logical_ends: Vec<usize>,
}

impl ScanContext {
    pub(super) fn new(grid: &TextGrid) -> Self {
        let mut context = Self {
            code: code_ranges(grid),
            logical_ends: vec![0; grid.rows.len()],
            ..Self::default()
        };
        let mut end = grid.rows.len();
        for row in (0..grid.rows.len()).rev() {
            if !grid.wrapped.get(row).copied().unwrap_or(false) {
                end = row + 1;
            }
            context.logical_ends[row] = end;
            // Candidate order must remain top-to-bottom despite the reverse
            // logical-line pass, so collection itself is a separate forward pass.
        }
        let mut slashes = 0usize;
        for (row, cells) in grid.rows.iter().enumerate() {
            if row == 0 || !grid.wrapped[row - 1] {
                slashes = 0;
            }
            for (column, character) in cells.iter().copied().enumerate() {
                let position = GridPosition { row, column };
                let escaped = slashes % 2 != 0;
                if !escaped && matches!(character, Some('$' | '\\' | '[' | '(')) {
                    let next = cells.get(column + 1).copied().flatten();
                    if (character != Some('\\') || matches!(next, Some('[' | '(' | ']')))
                        && !context.code.contains(position)
                    {
                        context.candidates.push(position);
                    }
                    match character {
                        Some('$') => {
                            if next == Some('$') {
                                context.display_dollar_closers.push(position);
                            }
                            let previous = grid
                                .previous(position)
                                .filter(|p| p.row == row || grid.wrapped[p.row])
                                .and_then(|p| grid.character(p));
                            let following = grid
                                .next(position)
                                .filter(|p| p.row == row || grid.wrapped[row])
                                .and_then(|p| grid.character(p));
                            if previous != Some('$')
                                && following != Some('$')
                                && !previous.is_some_and(char::is_whitespace)
                                && !following.is_some_and(|c| c.is_ascii_alphanumeric() || c == '_')
                            {
                                context.single_dollar_closers.push(position);
                            }
                        },
                        _ => {},
                    }
                }
                if !escaped && character == Some('\\') {
                    match cells.get(column + 1).copied().flatten() {
                        Some(']') => context.bracket_closers.push(position),
                        Some(')') => context.paren_closers.push(position),
                        _ => {},
                    }
                }
                slashes = if character == Some('\\') { slashes + 1 } else { 0 };
            }
        }
        context
    }

    pub(super) fn dollar_closer(&self, position: GridPosition) -> Option<GridPosition> {
        self.next_in_logical_line(&self.single_dollar_closers, position)
    }

    pub(super) fn inline_closer(
        &self,
        position: GridPosition,
        kind: DelimiterKind,
    ) -> Option<GridPosition> {
        let positions = match kind {
            DelimiterKind::DollarDisplay => &self.display_dollar_closers,
            DelimiterKind::BracketDisplay => &self.bracket_closers,
            DelimiterKind::Parenthesized => &self.paren_closers,
            _ => return None,
        };
        self.next_in_logical_line(positions, position)
    }

    fn next_in_logical_line(
        &self,
        positions: &[GridPosition],
        start: GridPosition,
    ) -> Option<GridPosition> {
        let end = *self.logical_ends.get(start.row)?;
        positions
            .get(positions.partition_point(|position| *position < start))
            .copied()
            .filter(|position| position.row < end)
    }
}

/// An explicit fence owns whole physical rows until its compatible closer.
/// Four-column indentation alone is not code proof in a terminal: AI CLIs
/// indent genuine formulas, and that existing recovery stays available.
fn fence_marker(grid: &TextGrid, row: usize) -> Option<(char, usize, usize)> {
    let cells = grid.rows.get(row)?;
    let start = cells.iter().take_while(|cell| **cell == Some(' ')).count();
    if start > 3 {
        return None;
    }
    let character = cells.get(start).copied().flatten()?;
    if !matches!(character, '`' | '~') {
        return None;
    }
    let length = cells[start..].iter().take_while(|cell| **cell == Some(character)).count();
    (length >= 3).then_some((character, length, start + length))
}

fn code_ranges(grid: &TextGrid) -> CodeRanges {
    let mut ranges = CodeRanges::default();
    let mut fence: Option<(char, usize)> = None;
    let mut row = 0usize;
    while row < grid.rows.len() {
        let marker = fence_marker(grid, row);
        if let Some((character, length)) = fence {
            ranges.push(
                GridPosition { row, column: 0 },
                GridPosition { row: row + 1, column: 0 },
                true,
            );
            if let Some((close, count, end)) = marker
                && close == character
                && count >= length
                && grid.rows[row][end..].iter().all(|cell| cell.is_none_or(char::is_whitespace))
            {
                fence = None;
            }
            row += 1;
            continue;
        }
        if let Some((character, length, end)) = marker
            && (character != '`' || !grid.rows[row][end..].contains(&Some('`')))
        {
            fence = Some((character, length));
            ranges.push(
                GridPosition { row, column: 0 },
                GridPosition { row: row + 1, column: 0 },
                true,
            );
            row += 1;
            continue;
        }
        let first_row = row;
        while row + 1 < grid.rows.len() && grid.wrapped.get(row).copied().unwrap_or(false) {
            row += 1;
        }
        if grid.rows[first_row..=row].iter().any(|cells| cells.contains(&Some('`'))) {
            inline_code_ranges(grid, first_row, row, &mut ranges);
        }
        row += 1;
    }
    ranges
}

fn inline_code_ranges(grid: &TextGrid, first: usize, last: usize, ranges: &mut CodeRanges) {
    let mut runs = Vec::new();
    let mut position = GridPosition { row: first, column: 0 };
    while position.row <= last {
        if grid.character(position) == Some('`') {
            let start = position;
            let escaped = grid.is_escaped(start);
            let mut length = 0usize;
            while position.row <= last && grid.character(position) == Some('`') {
                length += 1;
                position = grid.next(position).unwrap_or(GridPosition { row: last + 1, column: 0 });
            }
            runs.push((start, position, length, escaped));
        } else {
            let Some(next) = grid.next(position) else { break };
            position = next;
        }
    }
    let mut index = 0usize;
    // A line may contain many different backtick lengths. Index each run's
    // next equal-length partner once instead of searching every suffix.
    let mut next_by_length = std::collections::HashMap::new();
    let mut closers = vec![None; runs.len()];
    for next in (0..runs.len()).rev() {
        closers[next] = next_by_length.insert(runs[next].2, next);
    }
    while index < runs.len() {
        let (start, _, _, escaped) = runs[index];
        if !escaped && let Some(close) = closers[index] {
            ranges.push(start, runs[close].1, false);
            index = close + 1;
        } else {
            index += 1;
        }
    }
}

/// Byte offsets in the trimmed formula source, without allocating a prefix.
fn source_offset(grid: &TextGrid, mut position: GridPosition, end: GridPosition) -> Option<usize> {
    let mut bytes = 0usize;
    let mut started = false;
    while position < end {
        if let Some(character) = grid.character(position) {
            started |= !character.is_whitespace();
            if started {
                bytes += character.len_utf8();
            }
        }
        let row = position.row;
        position = grid.next(position)?;
        if position.row != row && !grid.wrapped[row] && started {
            bytes += 1;
        }
    }
    Some(bytes)
}

/// Literal-text groups only; the existing TeX parser still owns validity.
fn tex_text_contains(source: &str, code_start: usize, code_end: usize) -> bool {
    let bytes = source.as_bytes();
    let mut at = 0usize;
    while at < bytes.len() {
        if bytes[at] != b'\\' {
            at += 1;
            continue;
        }
        at += 1;
        let name_start = at;
        while bytes.get(at).is_some_and(u8::is_ascii_alphabetic) {
            at += 1;
        }
        if at == name_start {
            at += usize::from(at < bytes.len());
            continue;
        }
        if !matches!(
            &source[name_start..at],
            "text" | "textrm" | "textsf" | "texttt" | "textnormal" | "mbox" | "operatorname"
        ) {
            continue;
        }
        while bytes.get(at).is_some_and(u8::is_ascii_whitespace) {
            at += 1;
        }
        if bytes.get(at) != Some(&b'{') {
            continue;
        }
        let body = at + 1;
        let mut depth = 1usize;
        let mut end = body;
        while end < bytes.len() {
            match bytes[end] {
                b'\\' => {
                    end += 2;
                    continue;
                },
                b'{' => depth += 1,
                b'}' => {
                    depth -= 1;
                    if depth == 0 {
                        break;
                    }
                },
                _ => {},
            }
            end += 1;
        }
        if depth == 0 && body <= code_start && code_end <= end {
            return true;
        }
    }
    false
}
