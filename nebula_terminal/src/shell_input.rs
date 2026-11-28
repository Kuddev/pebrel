//! Bounded shell-input hit testing. The editor owns text; the grid only verifies its layout.

use unicode_segmentation::UnicodeSegmentation;

use crate::Term;
use crate::grid::Dimensions;
use crate::index::{Column, Line, Point, Side};
use crate::term::cell::Flags;

pub const MAX_INPUT_BYTES: usize = 4096;
pub const EDIT_VAR: &str = "pebrel_input_edit";

/// Ctrl+Shift+F13 resets an integer, F14..F23 append digits, F24 dispatches it.
/// Only an explicitly advertised local editor may receive these keys.
pub fn command_keys(value: u32, operation: u32) -> Option<impl Iterator<Item = u8>> {
    let mut number = value.checked_mul(10)?.checked_add(operation)?;
    if number > 9_999_999 || !(1..=4).contains(&operation) {
        return None;
    }
    let mut keys = [0; 9];
    keys[8] = 24;
    let mut start = 8;
    loop {
        start -= 1;
        keys[start] = 14 + (number % 10) as u8;
        number /= 10;
        if number == 0 {
            break;
        }
    }
    start -= 1;
    keys[start] = 13;
    Some(keys.into_iter().skip(start))
}

/// Two insertion edges in UTF-16 units, matching PSReadLine's public API.
#[derive(Debug, PartialEq, Eq)]
pub struct InputRange {
    pub anchor: usize,
    pub active: usize,
}

/// Match the entire authoritative input against the current grid, without copying
/// text or building a per-cell index. A changed cursor or ambiguous layout fails closed.
pub fn hit_test<T>(
    term: &Term<T>,
    text: &str,
    cursor: usize,
    continuation: &str,
    anchor: (Point, Side),
    active: (Point, Side),
) -> Option<InputRange> {
    if text.len() > MAX_INPUT_BYTES || continuation.len() > 256 {
        return None;
    }
    let mut point = term.nebula_prompt_input_point()?;
    let mut offset = 0;
    let mut caret = None;
    let mut hits = [None, None];
    for grapheme in text.graphemes(true) {
        if grapheme != "\n" {
            normalize(term, &mut point)?;
        }
        if offset == cursor {
            caret = Some(point);
        }
        let start = point;
        if grapheme == "\n" {
            // 硬换行不能把预测/残留输出跳过去；满行时也不要求软换行标记。
            if !(point.column.0..term.columns()).all(|column| {
                let cell = &term.grid()[point.line][Column(column)];
                cell.c == ' ' && cell.zerowidth().is_none_or(<[char]>::is_empty)
            }) {
                return None;
            }
            point = Point::new(Line(point.line.0 + 1), Column(0));
            consume(term, &mut point, continuation)?;
        } else {
            consume(term, &mut point, grapheme)?;
        }
        let next = offset + grapheme.encode_utf16().count();
        for (hit, target) in hits.iter_mut().zip([anchor, active]) {
            // 换行后的续行提示符不是输入文字；它不能变成可删除的选区。
            if grapheme == "\n" {
                if target.0 == start {
                    *hit = Some(offset);
                }
            } else if target.0 >= start && target.0 < point {
                let edge = distance(term.columns(), start, target.0) * 2
                    + usize::from(target.1 == Side::Right);
                let width = distance(term.columns(), start, point) * 2;
                *hit = Some(if edge * 2 < width { offset } else { next });
            }
        }
        offset = next;
    }
    if offset == cursor {
        caret = Some(point);
    }
    let actual = term.grid().cursor.point;
    // A full row can retain the cursor in its final cell until the next print.
    let cursor_matches = caret == Some(actual)
        || caret.is_some_and(|p| {
            term.grid().cursor.input_needs_wrap
                && p.line == actual.line
                && p.column.0 == term.columns()
                && actual.column.0 + 1 == term.columns()
        });
    if !cursor_matches {
        return None;
    }
    for (hit, target) in hits.iter_mut().zip([anchor, active]) {
        if target.0.line == point.line && target.0.column >= point.column {
            // 行尾留白可以定位到末尾；预测文字、输出和下一行不能冒充输入。
            let end = target.0.column.0.min(term.columns().saturating_sub(1));
            if (point.column.0..=end).all(|column| {
                let cell = &term.grid()[point.line][Column(column)];
                cell.c == ' ' && cell.zerowidth().is_none_or(<[char]>::is_empty)
            }) {
                *hit = Some(offset);
            }
        }
    }
    Some(InputRange { anchor: hits[0]?, active: hits[1]? })
}

fn distance(columns: usize, start: Point, end: Point) -> usize {
    ((end.line.0 - start.line.0) as usize * columns + end.column.0).saturating_sub(start.column.0)
}

fn normalize<T>(term: &Term<T>, point: &mut Point) -> Option<()> {
    if point.column.0 == term.columns() {
        if !term.grid()[point.line][Column(term.columns() - 1)].flags.contains(Flags::WRAPLINE) {
            return None;
        }
        *point = Point::new(Line(point.line.0 + 1), Column(0));
    }
    if point.line < term.grid().topmost_line() || point.line > term.grid().bottommost_line() {
        return None;
    }
    if term.grid()[*point].flags.contains(Flags::LEADING_WIDE_CHAR_SPACER) {
        *point = Point::new(Line(point.line.0 + 1), Column(0));
    }
    (point.line <= term.grid().bottommost_line()).then_some(())
}

fn consume<T>(term: &Term<T>, point: &mut Point, text: &str) -> Option<()> {
    let mut expected = text.chars();
    while let Some(character) = expected.next() {
        if character.is_control() {
            return None;
        }
        normalize(term, point)?;
        let cell = &term.grid()[*point];
        if cell.c != character || cell.flags.intersects(Flags::WIDE_CHAR_SPACER | Flags::HIDDEN) {
            return None;
        }
        for &extra in cell.zerowidth().unwrap_or_default() {
            if expected.next() != Some(extra) {
                return None;
            }
        }
        point.column.0 += if cell.flags.contains(Flags::WIDE_CHAR) { 2 } else { 1 };
    }
    Some(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::event::VoidListener;
    use crate::event_loop::StreamProcessor;
    use crate::term::{Config, test::TermSize};

    fn terminal(columns: usize, input: &str) -> Term<VoidListener> {
        let mut term = Term::new(Config::default(), &TermSize::new(columns, 8), VoidListener);
        StreamProcessor::default().feed(
            &mut term,
            &VoidListener,
            format!("\x1b]133;A\x07> \x1b]133;B\x07{input}").as_bytes(),
        );
        term
    }

    fn at(line: i32, column: usize, side: Side) -> (Point, Side) {
        (Point::new(Line(line), Column(column)), side)
    }

    #[test]
    fn verified_input_click_and_reverse_selection_use_editor_offsets() {
        let term = terminal(40, "abc中e\u{301}😀z");
        let text = "abc中e\u{301}😀z";
        assert_eq!(
            hit_test(&term, text, 9, "", at(0, 5, Side::Left), at(0, 3, Side::Left)),
            Some(InputRange { anchor: 3, active: 1 })
        );
        assert_eq!(
            hit_test(&term, text, 9, "", at(0, 7, Side::Right), at(0, 9, Side::Left)),
            Some(InputRange { anchor: 6, active: 8 })
        );
        assert!(
            hit_test(&term, "different", 9, "", at(0, 2, Side::Left), at(0, 3, Side::Left))
                .is_none()
        );
        assert!(hit_test(&term, text, 1, "", at(0, 2, Side::Left), at(0, 3, Side::Left)).is_none());
    }

    #[test]
    fn verified_input_wraps_and_continuation_prompts_are_not_editable() {
        let term = terminal(8, "abcdefghijk");
        assert_eq!(
            hit_test(&term, "abcdefghijk", 11, "", at(0, 4, Side::Left), at(1, 2, Side::Left)),
            Some(InputRange { anchor: 2, active: 8 })
        );
        let term = terminal(40, "abc\r\n>> xyz");
        assert_eq!(
            hit_test(&term, "abc\nxyz", 7, ">> ", at(0, 3, Side::Left), at(1, 5, Side::Right)),
            Some(InputRange { anchor: 1, active: 7 })
        );
        assert!(
            hit_test(&term, "abc\nxyz", 7, ">> ", at(1, 1, Side::Left), at(1, 5, Side::Right))
                .is_none()
        );
        let term = terminal(8, "abcdef\r\n>> x");
        assert_eq!(
            hit_test(&term, "abcdef\nx", 8, ">> ", at(0, 2, Side::Left), at(1, 3, Side::Right)),
            Some(InputRange { anchor: 0, active: 8 })
        );
        let term = terminal(8, "aPRED\r\nb");
        assert!(
            hit_test(&term, "a\nb", 3, "", at(0, 2, Side::Left), at(1, 0, Side::Right)).is_none()
        );
    }

    #[test]
    fn verified_input_rejects_predictions_stale_prompts_and_excessive_input() {
        let mut term = terminal(40, "abcPREDICTION\x1b[3G");
        let point = at(0, 6, Side::Left);
        assert!(hit_test(&term, "abc", 0, "", point, point).is_none());
        term.nebula_end_prompt();
        assert!(hit_test(&term, "abc", 0, "", point, point).is_none());
        let term = terminal(40, "abc");
        assert!(hit_test(&term, &"x".repeat(MAX_INPUT_BYTES + 1), 0, "", point, point).is_none());
        assert_eq!(
            command_keys(4096, 3).unwrap().collect::<Vec<_>>(),
            [13, 18, 14, 23, 20, 17, 24]
        );
        assert!(command_keys(u32::MAX, 1).is_none());
    }

    #[test]
    fn input_hit_test_cost_is_limited_to_the_current_buffer() {
        for length in [32, 1024, MAX_INPUT_BYTES] {
            let text = "x".repeat(length);
            let term = terminal(80, &text);
            let start = term.nebula_prompt_input_point().unwrap();
            let target = (start, Side::Left);
            let began = std::time::Instant::now();
            for _ in 0..2000 {
                assert_eq!(
                    std::hint::black_box(hit_test(&term, &text, length, "", target, target)),
                    Some(InputRange { anchor: 0, active: 0 })
                );
            }
            eprintln!(
                "input hit test {length} bytes: {}ns/op (2000 iterations)",
                began.elapsed().as_nanos() / 2000
            );
        }
    }
}
