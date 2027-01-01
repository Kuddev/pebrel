//! Owned VT state for attaching a mirror at a stream boundary. The transport owns
//! framing, parser state and ordering. No PTY bytes are replayed on restore.

use std::collections::HashMap;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::io::{self, ErrorKind};
use std::ops::Range;

use serde::{Deserialize, Serialize};
use unicode_properties::UnicodeEmoji as _;
use unicode_width::UnicodeWidthChar as _;

use super::cell::{Cell, Flags, Hyperlink};
use super::color::{self, Colors};
use super::{
    EventListener, KEYBOARD_MODE_STACK_MAX_DEPTH, MIN_COLUMNS, MIN_SCREEN_LINES,
    TITLE_STACK_MAX_DEPTH, Term, TermMode,
};
use crate::grid::{Cursor, Dimensions, Grid, GridCell as _, Row};
use crate::index::{Column, Line, Point};
use crate::vte::ansi::{
    CharsetIndex, Color, CursorShape, CursorStyle, KeyboardModes, Rgb, StandardCharset,
};

// Bound expansion of blank padding independently of the transport's JSON byte limit.
pub(super) const MAX_CELLS: usize = 16 * 1024 * 1024;
pub(super) const MAX_HISTORY: usize = 100_000;
const CHARSETS: [CharsetIndex; 4] =
    [CharsetIndex::G0, CharsetIndex::G1, CharsetIndex::G2, CharsetIndex::G3];
const SHAPES: [CursorShape; 5] = [
    CursorShape::Block,
    CursorShape::Underline,
    CursorShape::Beam,
    CursorShape::HollowBlock,
    CursorShape::Hidden,
];
const WIDE_PAIR: Flags = Flags::WIDE_CHAR.union(Flags::WIDE_CHAR_SPACER);

fn invalid() -> io::Error {
    io::Error::new(ErrorKind::InvalidData, "invalid terminal checkpoint")
}

/// Grid serde deliberately skips cursors, including the pending wrap and G0–G3 designations.
#[derive(Clone, Serialize, Deserialize)]
struct Caret {
    point: Point,
    template: Cell,
    wrap: bool,
    active: usize,
    drawing: [bool; 4],
}

impl Caret {
    fn capture(cursor: &Cursor<Cell>) -> Self {
        let mut template = cursor.template.clone();
        template.discard();
        Self {
            point: cursor.point,
            template,
            wrap: cursor.input_needs_wrap,
            active: cursor.active_charset as usize,
            drawing: CHARSETS
                .map(|i| cursor.charsets[i] == StandardCharset::SpecialCharacterAndLineDrawing),
        }
    }

    fn decode(self, lines: usize, columns: usize) -> io::Result<Cursor<Cell>> {
        if self.point.line.0 as usize >= lines
            || self.point.column.0 >= columns
            || self
                .template
                .flags
                .intersects(WIDE_PAIR | Flags::LEADING_WIDE_CHAR_SPACER | Flags::WRAPLINE)
            || self.template.zerowidth().is_some_and(|tail| !tail.is_empty())
        {
            return Err(invalid());
        }
        let mut cursor = Cursor {
            point: self.point,
            template: self.template,
            input_needs_wrap: self.wrap,
            active_charset: *CHARSETS.get(self.active).ok_or_else(invalid)?,
            ..Default::default()
        };
        for (index, drawing) in CHARSETS.into_iter().zip(self.drawing) {
            if drawing {
                cursor.charsets[index] = StandardCharset::SpecialCharacterAndLineDrawing;
            }
        }
        Ok(cursor)
    }
}

#[derive(Clone, Serialize, Deserialize)]
struct Screen {
    cursor: Caret,
    saved: Caret,
    saved_origin: bool,
    offset: usize,
    scrolled_out: usize,
    keyboard: Vec<u8>,
    rows: Vec<String>,
    // (explicit cells, style index) spans rows and skips omitted default padding.
    runs: Vec<(u32, u32)>,
    styles: Vec<Cell>,
    // Row-major cell offsets for halves separated by VT edits. A blank is a spacer.
    #[serde(default, skip_serializing_if = "Vec::is_empty", deserialize_with = "decode_unpaired")]
    unpaired: Vec<u32>,
}

fn decode_unpaired<'de, D: serde::Deserializer<'de>>(d: D) -> Result<Vec<u32>, D::Error> {
    struct Offsets;
    impl<'de> serde::de::Visitor<'de> for Offsets {
        type Value = Vec<u32>;

        fn expecting(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
            f.write_str("increasing terminal cell offsets")
        }

        fn visit_seq<A: serde::de::SeqAccess<'de>>(self, mut seq: A) -> Result<Vec<u32>, A::Error> {
            let mut offsets = Vec::new();
            while let Some(offset) = seq.next_element::<u32>()? {
                if offset as usize >= MAX_CELLS
                    || offsets.last().is_some_and(|&last| last >= offset)
                {
                    return Err(serde::de::Error::custom(invalid()));
                }
                offsets.push(offset);
            }
            Ok(offsets)
        }
    }
    d.deserialize_seq(Offsets)
}

fn can_be_wide(cell: &Cell) -> bool {
    // An emoji selector or a joined sequence can promote a narrow base.
    matches!(cell.c.width(), Some(2..))
        || cell.c.is_emoji_char() && cell.zerowidth().is_some_and(|tail| !tail.is_empty())
}

// VTE colors do not implement Hash. Keep named, indexed and RGB keys distinct.
fn color_key(color: Color) -> u32 {
    match color {
        Color::Named(name) => name as u32,
        Color::Indexed(index) => u32::from_be_bytes([1, 0, 0, index]),
        Color::Spec(Rgb { r, g, b }) => u32::from_be_bytes([2, r, g, b]),
    }
}

#[derive(Default)]
struct Palette {
    styles: Vec<Cell>,
    cache: HashMap<(u32, u32, Flags, u64), u32>,
    last_link: Option<(Hyperlink, u64)>,
}

impl Palette {
    fn extras(&mut self, style: &Cell) -> u64 {
        if style.extra.is_none() {
            return 0;
        }
        // An OSC 8 URI can span thousands of differently accented cells. Hash
        // its shared payload only once per contiguous link, not once per glyph.
        let mut key = DefaultHasher::new();
        if let Some(link) = style.hyperlink() {
            let digest = match &self.last_link {
                Some((previous, digest)) if previous == &link => *digest,
                _ => {
                    let mut hasher = DefaultHasher::new();
                    link.hash(&mut hasher);
                    let digest = hasher.finish();
                    self.last_link = Some((link, digest));
                    digest
                },
            };
            digest.hash(&mut key);
        }
        style.zerowidth().hash(&mut key);
        style.underline_color().map(color_key).hash(&mut key);
        key.finish()
    }

    fn index(&mut self, style: &Cell) -> u32 {
        // Always compare the full cell: a cache collision must not change content.
        let key = (color_key(style.fg), color_key(style.bg), style.flags, self.extras(style));
        if let Some(&index) = self.cache.get(&key)
            && self.styles[index as usize] == *style
        {
            return index;
        }
        // Bound scratch space even when every cell has a different RGB color.
        if self.cache.len() == 4096 {
            self.cache.clear();
        }
        let index = self.styles.len() as u32;
        self.styles.push(style.clone());
        self.cache.insert(key, index);
        index
    }
}

impl Screen {
    fn capture(grid: &Grid<Cell>, keyboard: &[KeyboardModes], history: usize) -> Self {
        let history = history.min(grid.history_size());
        let mut rows = Vec::with_capacity(history + grid.screen_lines());
        let mut runs = Vec::<(u32, u32)>::new();
        let mut unpaired = Vec::new();
        let mut palette = Palette::default();
        let mut scratch = Row::default();
        let blank = Cell::default();
        let mut style = Cell::default();
        for line in -(history as i32)..grid.screen_lines() as i32 {
            let row = &grid[Line(line)].for_text(&mut scratch)[..];
            let used = row.iter().rposition(|c| c != &blank).map_or(0, |i| i + 1);
            let mut text = String::with_capacity(used);
            let mut next_is_spacer = false;
            for (i, cell) in row[..used].iter().enumerate() {
                // NUL cannot be printed by VT. It denotes the second half of a wide pair,
                // so runs of CJK text do not need two style records per glyph.
                let spacer = next_is_spacer;
                let wide = cell.flags & WIDE_PAIR;
                next_is_spacer = wide == Flags::WIDE_CHAR
                    && row.get(i + 1).is_some_and(|next| {
                        next.flags & WIDE_PAIR == Flags::WIDE_CHAR_SPACER && next.c == ' '
                    });
                if !wide.is_empty() && !spacer && !next_is_spacer {
                    unpaired.push((rows.len() * grid.columns() + i) as u32);
                }
                text.push(if spacer { '\0' } else { cell.c });
                let mut flags = cell.flags - WIDE_PAIR;
                if i + 1 != grid.columns() || !flags.contains(Flags::WRAPLINE) || spacer {
                    flags.remove(Flags::LEADING_WIDE_CHAR_SPACER);
                }
                if runs.is_empty()
                    || (cell.fg, cell.bg, flags, &cell.extra)
                        != (style.fg, style.bg, style.flags, &style.extra)
                {
                    let mut next = Cell { c: ' ', flags, ..cell.clone() };
                    next.discard();
                    if runs.is_empty() || next != style {
                        runs.push((0, palette.index(&next)));
                        style = next;
                    }
                }
                runs.last_mut().unwrap().0 += 1;
            }
            rows.push(text);
        }
        Self {
            cursor: Caret::capture(&grid.cursor),
            saved: Caret::capture(&grid.saved_cursor),
            saved_origin: grid.saved_origin,
            offset: grid.display_offset().min(history),
            scrolled_out: grid.scrolled_out() + (grid.history_size() - history),
            keyboard: keyboard.iter().map(KeyboardModes::bits).collect(),
            rows,
            runs,
            styles: palette.styles,
            unpaired,
        }
    }

    fn decode(
        self,
        lines: usize,
        columns: usize,
        limit: usize,
    ) -> io::Result<(Grid<Cell>, Vec<KeyboardModes>)> {
        let history = self.rows.len().checked_sub(lines).ok_or_else(invalid)?;
        if history > limit
            || self.offset > history
            || self.scrolled_out > usize::MAX / 2
            || self.keyboard.len() > KEYBOARD_MODE_STACK_MAX_DEPTH
            || self.runs.len() > self.rows.len() * columns
            || self.unpaired.len() > self.rows.len() * columns
            || self.styles.len() > self.runs.len()
            || self.styles.iter().any(|s| {
                s.c != ' '
                    || s.flags.intersects(WIDE_PAIR)
                    || !Flags::all().contains(s.flags)
                    || s.zerowidth().is_some_and(|tail| tail.iter().any(|c| c.is_control()))
            })
        {
            return Err(invalid());
        }
        let keyboard = self
            .keyboard
            .into_iter()
            .map(KeyboardModes::from_bits)
            .collect::<Option<Vec<_>>>()
            .ok_or_else(invalid)?;
        let cursor = self.cursor.decode(lines, columns)?;
        let saved = self.saved.decode(lines, columns)?;
        let mut grid = Grid::new_for_terminal(lines, columns, limit);
        grid.cursor = cursor;
        grid.saved_cursor = saved;
        grid.saved_origin = self.saved_origin;
        let mut runs = self.runs.into_iter();
        let mut unpaired = self.unpaired.into_iter().peekable();
        let mut remaining = 0;
        let mut remaining_marks = MAX_CELLS;
        let mut style = &Cell::default();
        let mut rows = self.rows.into_iter().enumerate();
        let grid = grid.with_checkpoint_rows(history, self.scrolled_out, self.offset, |row| {
            let (n, text) = rows.next().ok_or_else(invalid)?;
            for (i, c) in text.chars().enumerate() {
                if i >= columns {
                    return Err(invalid());
                }
                if remaining == 0 {
                    let (len, index) = runs.next().ok_or_else(invalid)?;
                    if len == 0 || len as usize > MAX_CELLS {
                        return Err(invalid());
                    }
                    style = self.styles.get(index as usize).ok_or_else(invalid)?;
                    if let Some(tail) = style.zerowidth() {
                        let marks = tail.len().checked_mul(len as usize).ok_or_else(invalid)?;
                        remaining_marks = remaining_marks.checked_sub(marks).ok_or_else(invalid)?;
                    }
                    remaining = len;
                }
                remaining -= 1;
                let orphan = unpaired.next_if_eq(&((n * columns + i) as u32)).is_some();
                if style.flags.contains(Flags::LEADING_WIDE_CHAR_SPACER)
                    && (i + 1 != columns
                        || !style.flags.contains(Flags::WRAPLINE)
                        || c == '\0'
                        || orphan)
                {
                    return Err(invalid());
                }
                let mut cell = Cell { c, ..style.clone() };
                if c == '\0' {
                    if orphan || i == 0 {
                        return Err(invalid());
                    }
                    let head = &mut row[Column(i - 1)];
                    if head.flags.intersects(WIDE_PAIR) || !can_be_wide(head) {
                        return Err(invalid());
                    }
                    head.flags.insert(Flags::WIDE_CHAR);
                    cell.flags.insert(Flags::WIDE_CHAR_SPACER);
                    cell.c = ' ';
                } else if c.is_control() && c != '\t' {
                    return Err(invalid());
                } else if orphan {
                    match c {
                        ' ' if i > 0 && row[Column(i - 1)].flags.contains(Flags::WIDE_CHAR) => {
                            return Err(invalid());
                        },
                        ' ' | '\t' => cell.flags.insert(Flags::WIDE_CHAR_SPACER),
                        _ if can_be_wide(&cell) => cell.flags.insert(Flags::WIDE_CHAR),
                        _ => return Err(invalid()),
                    }
                }
                row[Column(i)] = cell;
            }
            Ok(())
        })?;
        if remaining != 0 || runs.next().is_some() || unpaired.next().is_some() {
            return Err(invalid());
        }
        Ok((grid, keyboard))
    }
}

/// Logical screens and VT state. The transport must cap the JSON frame before deserialization.
#[derive(Clone, Serialize, Deserialize)]
pub struct Checkpoint {
    columns: usize,
    lines: usize,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    preview_pty_size: Option<crate::event::WindowSize>,
    history: usize,
    active: Screen,
    inactive: Screen,
    #[serde(with = "bitflags::serde")]
    mode: TermMode,
    mouse_input_generation: u64,
    tabs: Vec<bool>,
    region: Range<Line>,
    colors: Vec<(usize, Rgb)>,
    style: Option<(usize, bool)>,
    blinking: Option<bool>,
    title: Option<String>,
    titles: Vec<Option<String>>,
    kitty_keyboard: bool,
    conpty_resize: bool,
    consecutive: bool,
}

impl<T: EventListener> Term<T> {
    /// Copy logical rows under the terminal lock. Serialize the owned result after unlocking.
    /// Keep the newest history when both screens together exceed the decoded cell budget.
    pub fn checkpoint(&self) -> Checkpoint {
        let columns = self.columns();
        let lines = self.screen_lines();
        let history = self.config.scrolling_history.min(MAX_HISTORY);
        let retained = history.min((MAX_CELLS / columns.max(1)).saturating_sub(2 * lines));
        let cursor = &self.grid.cursor;
        Checkpoint {
            columns,
            lines,
            preview_pty_size: self.preview_pty_size,
            history,
            active: Screen::capture(&self.grid, &self.keyboard_mode_stack, retained),
            inactive: Screen::capture(
                &self.inactive_grid,
                &self.inactive_keyboard_mode_stack,
                retained,
            ),
            mode: self.mode - TermMode::VI,
            mouse_input_generation: self.mouse_input_generation,
            tabs: self.tabs.tabs.clone(),
            region: self.scroll_region.clone(),
            colors: (0..color::COUNT).filter_map(|i| self.colors[i].map(|rgb| (i, rgb))).collect(),
            style: self.cursor_style.map(|s| (s.shape as usize, s.blinking)),
            blinking: self.cursor_blinking_override,
            title: self.title.clone(),
            titles: self.title_stack.clone(),
            kitty_keyboard: self.config.kitty_keyboard,
            conpty_resize: self.config.conpty_resize,
            consecutive: self.input_end == Some((cursor.point, cursor.input_needs_wrap)),
        }
    }

    /// Replace a mirror's state atomically without sending events.
    /// The next stream byte must follow the checkpoint at a parser boundary.
    pub fn restore_checkpoint(&mut self, checkpoint: Checkpoint) -> io::Result<()> {
        Self::prepare_checkpoint(checkpoint)?(self);
        Ok(())
    }

    /// Reconstruct both grids before taking the rendering lock. Old scrollback
    /// can contain millions of cells; release it only after unlocking as well.
    pub fn restore_shared_checkpoint(
        target: &crate::sync::FairMutex<Self>,
        checkpoint: Checkpoint,
    ) -> io::Result<()> {
        let install = Self::prepare_checkpoint(checkpoint)?;
        let retired = install(&mut target.lock());
        drop(retired);
        Ok(())
    }

    fn prepare_checkpoint(
        cp: Checkpoint,
    ) -> io::Result<impl FnOnce(&mut Self) -> (Grid<Cell>, Grid<Cell>)> {
        let (lines, columns) = (cp.lines, cp.columns);
        let rows = cp.active.rows.len() + cp.inactive.rows.len();
        if !(MIN_COLUMNS..=u16::MAX as usize).contains(&columns)
            || !(MIN_SCREEN_LINES..=u16::MAX as usize).contains(&lines)
            || cp.history > MAX_HISTORY
            || rows > MAX_CELLS / columns
            || cp.tabs.len() != columns
            || cp.region.start.0 < 0
            || cp.region.is_empty()
            || cp.region.end.0 as usize > lines
            || cp.titles.len() > TITLE_STACK_MAX_DEPTH
            || cp.mode.contains(TermMode::VI)
        {
            return Err(invalid());
        }
        if let Some(pty) = cp.preview_pty_size {
            // Entering the alternate screen resizes both grids, height before width.
            let (width, height) = (pty.columns(), pty.screen_lines());
            if cp.mode.contains(TermMode::ALT_SCREEN)
                || (width, height) == (columns, lines)
                || width < MIN_COLUMNS
                || height < MIN_SCREEN_LINES
                || rows + 2 * height.saturating_sub(lines) > MAX_CELLS / columns.max(width)
            {
                return Err(invalid());
            }
        }
        let mut colors = Colors::default();
        for (index, rgb) in cp.colors {
            if index >= color::COUNT || colors[index].replace(rgb).is_some() {
                return Err(invalid());
            }
        }
        let cursor_style = match cp.style {
            Some((index, blinking)) => {
                Some(CursorStyle { shape: *SHAPES.get(index).ok_or_else(invalid)?, blinking })
            },
            None => None,
        };
        let (active, inactive) =
            if cp.mode.contains(TermMode::ALT_SCREEN) { (0, cp.history) } else { (cp.history, 0) };
        let (grid, keyboard) = cp.active.decode(lines, columns, active)?;
        let (inactive_grid, inactive_keyboard) = cp.inactive.decode(lines, columns, inactive)?;
        let input = resume_input(&grid, cp.consecutive);
        Ok(move |term: &mut Self| {
            (term.input_end, term.input_cluster) = input;
            let old = std::mem::replace(&mut term.grid, grid);
            let inactive = std::mem::replace(&mut term.inactive_grid, inactive_grid);
            term.keyboard_mode_stack = keyboard;
            term.inactive_keyboard_mode_stack = inactive_keyboard;
            term.config.scrolling_history = cp.history;
            term.config.kitty_keyboard = cp.kitty_keyboard;
            term.config.conpty_resize = cp.conpty_resize;
            term.mode = cp.mode;
            term.mouse_input_generation = cp.mouse_input_generation;
            term.tabs.tabs = cp.tabs;
            term.scroll_region = cp.region;
            term.colors = colors;
            term.cursor_style = cursor_style;
            term.cursor_blinking_override = cp.blinking;
            term.title = cp.title;
            term.title_stack = cp.titles;
            term.preview_pty_size = cp.preview_pty_size;
            term.presentation_origin = None;
            term.selection = None;
            term.vi_mode_cursor = Default::default();
            term.pending_images = Default::default();
            term.pty_startup = Default::default();
            term.program_statuses = Default::default();
            term.reading.invalidate();
            term.reading.prompt_marks.clear();
            term.reading.prompt_active = false;
            term.reading.prompt_input = None;
            term.reading.prompt_edited = false;
            term.cancel_redraw_anchor();
            term.damage.resize(columns, lines);
            (old, inactive)
        })
    }
}

fn resume_input(
    grid: &Grid<Cell>,
    consecutive: bool,
) -> (Option<(Point, bool)>, Option<super::input::EmojiInput>) {
    if !consecutive {
        return (None, None);
    }
    let cursor = &grid.cursor;
    let end = Some((cursor.point, cursor.input_needs_wrap));
    let mut point = cursor.point;
    if !cursor.input_needs_wrap {
        point.column.0 = point.column.saturating_sub(1);
    }
    let spacer = grid[point].flags.contains(Flags::WIDE_CHAR_SPACER);
    if spacer {
        point.column.0 = point.column.saturating_sub(1);
    }
    let cell = &grid[point];
    // A separated half cannot resume a glyph whose width may change on the next byte.
    if spacer != cell.flags.contains(Flags::WIDE_CHAR) {
        return (None, None);
    }
    let Some(tail) = cell.zerowidth().filter(|tail| !tail.is_empty()) else { return (end, None) };
    // Rebuild the incremental grapheme cursor from just the open glyph, in isolation.
    let size =
        crate::event::WindowSize { num_lines: 1, num_cols: 4, cell_width: 1, cell_height: 1 };
    let mut scratch = Term::new(Default::default(), &size, crate::event::VoidListener);
    scratch.input_character(cell.c);
    for &c in tail {
        scratch.input_character(c);
        // Ordinary combining marks and interrupted clusters remain valid cell text.
        // A stale continuation must not join the next character to that text.
        if scratch.input_cluster.is_none() {
            return (None, None);
        }
    }
    let head = &scratch.grid[Line(0)][Column(0)];
    if head.c != cell.c || head.zerowidth() != Some(tail) {
        return (None, None);
    }
    (end, scratch.input_cluster)
}

#[cfg(test)]
mod tests;
