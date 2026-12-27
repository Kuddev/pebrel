//! Presentation only: verify plain prompt cells while the captured grid is borrowed,
//! then apply the chip to the frame after application color correction.
use pebrel_terminal::Term;
use pebrel_terminal::grid::{Dimensions as _, Row};
use pebrel_terminal::index::Line;
use pebrel_terminal::render::{RenderSnapshot, TextSegment};
use pebrel_terminal::term::TermMode;
use pebrel_terminal::term::cell::{Cell, Flags};
use pebrel_terminal::vte::ansi::{Color, CursorShape, NamedColor, Rgb};

#[cfg(test)]
mod tests;

const CONTEXT_ROWS: i32 = 64;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Shell {
    Hive,
    HBase,
}

pub(super) struct Chip {
    pub row: usize,
    pub end: usize,
    first_segment: usize,
}

impl Chip {
    pub(super) fn tint(&self, segments: &mut [TextSegment]) {
        // The space in `hive (default)>` separates two text segments. The background
        // spans both, but neither a decorated trailing space nor SQL belongs to it.
        for segment in &mut segments[self.first_segment..] {
            if usize::from(segment.row) != self.row || usize::from(segment.start_col) >= self.end {
                break;
            }
            for cell in segment.cells.iter_mut().take_while(|c| usize::from(c.col) < self.end) {
                cell.fg = Color::Spec(Rgb { r: 0xa6, g: 0xdc, b: 0xff });
            }
        }
    }
}

fn starts_with(row: &[Cell], ascii: &str) -> bool {
    row.iter().take(ascii.len()).map(|cell| cell.c).eq(ascii.chars())
}

fn prompt(row: &[Cell]) -> Option<(Shell, usize)> {
    const HBASE: &str = "hbase(main):";
    let (shell, end) = if starts_with(row, "hive>") {
        (Shell::Hive, "hive>".len())
    } else if starts_with(row, "hive (") {
        let name = &row[6..];
        let len =
            name.iter().take(65).take_while(|c| c.c.is_ascii_alphanumeric() || c.c == '_').count();
        if !(1..=64).contains(&len) || !starts_with(&name[len..], ")>") {
            return None;
        }
        (Shell::Hive, 6 + len + 2)
    } else if starts_with(row, HBASE) {
        let digits =
            row[HBASE.len()..].iter().take(10).take_while(|cell| cell.c.is_ascii_digit()).count();
        let counter_end = HBASE.len() + digits;
        if !(3..=9).contains(&digits) || !starts_with(&row[counter_end..], ":0>") {
            return None;
        }
        (Shell::HBase, counter_end + ":0>".len())
    } else {
        return None;
    };
    if row.get(end).is_some_and(|cell| cell.c != ' ')
        || row[..end].iter().any(|cell| {
            cell.fg != Color::Named(NamedColor::Foreground)
                || cell.bg != Color::Named(NamedColor::Background)
                || !cell.flags.is_empty()
                || cell.extra.is_some()
        })
    {
        return None;
    }
    Some((shell, end))
}

fn banner(row: &[Cell]) -> Option<Shell> {
    const HIVE_ID: &str = "Hive Session ID = ";
    const HBASE: &str = "HBase Shell";
    const HBASE_LEGACY: &str = "HBase Shell; enter 'help<RETURN>' for list of supported commands.";
    if row.first()?.c != 'H' {
        return None;
    }
    let end = row.iter().rposition(|cell| cell.c != ' ')? + 1;
    let text = &row[..end];
    if text.iter().any(|cell| {
        cell.flags.intersects(Flags::HIDDEN | Flags::WRAPLINE)
            || cell.zerowidth().is_some_and(|chars| !chars.is_empty())
    }) {
        return None;
    }
    if [HBASE, HBASE_LEGACY].iter().any(|line| end == line.len() && starts_with(text, line)) {
        return Some(Shell::HBase);
    }
    if end == HIVE_ID.len() + 36
        && starts_with(text, HIVE_ID)
        && text[HIVE_ID.len()..].iter().enumerate().all(|(index, cell)| match index {
            8 | 13 | 18 | 23 => cell.c == '-',
            _ => cell.c.is_ascii_hexdigit(),
        })
    {
        return Some(Shell::Hive);
    }
    None
}

pub(super) fn capture<T>(
    term: &Term<T>,
    snap: &RenderSnapshot,
    automatic_command_views: bool,
) -> Vec<Chip> {
    let mut chips = Vec::new();
    if !automatic_command_views
        || term.mode().intersects(TermMode::ALT_SCREEN | TermMode::MOUSE_MODE | TermMode::VI)
    {
        return chips;
    }

    let grid = term.grid();
    let top = term.viewport_origin_for(usize::from(snap.rows));
    let mut scratch = Row::default();
    let mut next = grid.topmost_line();
    let mut context = None;
    // Only visible, uncovered segments can start a chip. Ordinary rows never build
    // a string, allocate a span, or cause a history lookup.
    for (first_segment, segment) in snap.segments.iter().enumerate() {
        if segment.start_col != 0 || segment.cells[0].text != "h" {
            continue;
        }
        let row = usize::from(segment.row);
        let line = top + row;
        let Some((shell, end)) = prompt(&grid[line][..]) else { continue };
        let cursor = snap.cursor.as_ref().filter(|cursor| cursor.row == segment.row);
        if end > usize::from(snap.cols)
            || cursor.is_some_and(|cursor| usize::from(cursor.col) < end)
            || snap
                .selection_runs
                .iter()
                .any(|run| run.row == segment.row && usize::from(run.start) < end)
        {
            continue;
        }

        // Scan only the bounded gap not already checked for a previous candidate.
        // `for_text` keeps off-screen compressed rows out of the live grid cache.
        let oldest = (line - CONTEXT_ROWS).max(grid.topmost_line());
        let from = next.max(oldest);
        let mut wrapped = from > grid.topmost_line()
            && grid[from - 1_i32]
                .for_text(&mut scratch)
                .last()
                .is_some_and(|cell| cell.flags.contains(Flags::WRAPLINE));
        for index in from.0..line.0 {
            let previous = grid[Line(index)].for_text(&mut scratch);
            if !wrapped && let Some(kind) = banner(&previous[..]) {
                context = Some((kind, Line(index)));
            }
            wrapped = previous.last().is_some_and(|cell| cell.flags.contains(Flags::WRAPLINE));
        }
        next = line;
        let live = snap.cursor.as_ref().is_some_and(|cursor| {
            cursor.shape != CursorShape::Hidden
                && cursor.row >= segment.row
                && (segment.row..cursor.row).all(|row| {
                    grid[top + usize::from(row)]
                        .for_text(&mut scratch)
                        .last()
                        .is_some_and(|c| c.flags.contains(Flags::WRAPLINE))
                })
        });
        if !wrapped && (live || context.is_some_and(|(kind, at)| kind == shell && at >= oldest)) {
            chips.push(Chip { row, end, first_segment });
        }
    }
    chips
}
