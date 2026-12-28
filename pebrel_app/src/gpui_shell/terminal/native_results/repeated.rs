//! Recognize completed, contiguous *logical* log records, without retaining any text.
//! Stable history is scanned once. Re-read the live screen (including a split record
//! at its top): an application can overwrite it without moving the cursor.
use pebrel_terminal::Term;
use pebrel_terminal::grid::{Dimensions as _, GridCell as _, Row};
use pebrel_terminal::index::Line;
use pebrel_terminal::term::cell::{Cell, Flags};

#[cfg(test)]
mod tests;

const MAX_RECORD_ROWS: i64 = 8;
const MAX_GROUPS: usize = 32;
const MIN_COUNT: i64 = 4;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Run {
    pub start: i64,
    pub stride: i64,
    pub count: i64,
    prefix: usize,
    width: usize,
}

impl Run {
    pub fn end(self) -> i64 {
        self.start + self.count * self.stride
    }
}

#[derive(Default)]
pub(super) struct Repeats {
    history: Vec<Run>,
    next: i64,
    continuation: bool,
    // If a burst exceeded our scan budget, its leading record may already
    // be in progress. Never label a suffix as the complete total.
    uncertain_start: Option<i64>,
    pub groups: Vec<Run>,
    expanded: std::collections::HashSet<i64>,
}

impl Repeats {
    pub fn expanded(&self, start: i64) -> bool {
        self.expanded.contains(&start)
    }

    pub fn toggle(&mut self, start: i64) {
        if !self.expanded.remove(&start) {
            self.expanded.insert(start);
        }
    }

    pub fn update<T>(&mut self, term: &Term<T>, floor: i64, available_cols: usize) {
        let first = term.grid().scrolled_out() as i64;
        let cursor = floor + i64::from(term.grid().cursor.point.line.0);
        // Bound both catch-up work after a background burst and the physical
        // snapshot span (also used by links, math and image overlays).
        let budget = (32_768 / term.columns()).min(256) as i64;
        let from = (cursor - budget).max(first);
        let mut scratch = Row::default();
        let mut previous = Row::default();
        let row = |abs: i64| Line((abs - floor) as i32);
        if self.next < from || self.next > floor {
            self.history.clear();
            self.next = from;
            self.continuation =
                from > first && wraps(&term.grid()[row(from - 1)].for_text(&mut scratch)[..]);
            while self.continuation && self.next < cursor {
                self.continuation = wraps(&term.grid()[row(self.next)].for_text(&mut scratch)[..]);
                self.next += 1;
            }
            self.uncertain_start = (from > first).then_some(self.next);
        }
        self.history.retain_mut(|run| {
            if run.start < first {
                // Eviction may cut through a soft wrap. Keep only complete
                // retained records; the rest can still join the live suffix.
                let lost = (first - run.start + run.stride - 1) / run.stride;
                let was_expanded = self.expanded.remove(&run.start);
                run.start += lost * run.stride;
                run.count -= lost;
                if was_expanded && run.count > 0 {
                    self.expanded.insert(run.start);
                }
            }
            run.count > 0
        });
        let mut scan = |runs: &mut Vec<Run>, start: i64, end: i64, mut continuation: bool| {
            let mut at = start;
            while at < end {
                let cells = &term.grid()[row(at)].for_text(&mut scratch)[..];
                let wrapped = wraps(cells);
                let Some(prefix) = (!continuation).then(|| log_prefix(cells)).flatten() else {
                    at += 1;
                    continuation = wrapped;
                    continue;
                };
                let mut equal =
                    runs.last().is_some_and(|last| last.end() == at && last.prefix == prefix);
                let mut valid = true;
                let mut stride = 0;
                let width = loop {
                    if at + stride == end {
                        // This record straddles the history/live boundary, or
                        // the writer hasn't finished its final row yet.
                        return (at, false);
                    }
                    let abs = at + stride;
                    let cells = &term.grid()[row(abs)].for_text(&mut scratch)[..];
                    valid &= !cells
                        .iter()
                        .any(|c| c.extra.is_some() || c.flags.intersects(Flags::HIDDEN));
                    if equal && valid {
                        let last = runs.last().unwrap();
                        let old = &term.grid()[row(abs - last.stride)].for_text(&mut previous)[..];
                        let skip = if stride == 0 { prefix } else { 0 };
                        equal = stride < last.stride
                            && cells[skip..] == old[skip..]
                            && cells[..skip].iter().zip(old).all(|(a, b)| {
                                a.flags == b.flags
                                    && a.fg == b.fg
                                    && a.bg == b.bg
                                    && (a.c == b.c
                                        || (a.c.is_ascii_digit() && b.c.is_ascii_digit()))
                            });
                    }
                    stride += 1;
                    continuation = wraps(cells);
                    if !continuation {
                        break cells.iter().rposition(|c| !c.is_empty()).map_or(0, |i| i + 1);
                    }
                    if stride == MAX_RECORD_ROWS || !valid {
                        valid = false;
                        break 0;
                    }
                };
                if valid && (stride > 1 || width > prefix) {
                    if equal && runs.last().unwrap().stride == stride {
                        runs.last_mut().unwrap().count += 1;
                    } else {
                        if runs.last().is_some_and(|r| r.count < MIN_COUNT) {
                            runs.pop();
                        }
                        if runs.len() == MAX_GROUPS {
                            runs.remove(0);
                        }
                        runs.push(Run { start: at, stride, count: 1, prefix, width });
                    }
                }
                at += stride;
            }
            (at, continuation)
        };
        (self.next, self.continuation) =
            scan(&mut self.history, self.next, floor, self.continuation);
        self.groups.clone_from(&self.history);
        scan(&mut self.groups, self.next, cursor, self.continuation);
        let mut remaining = budget;
        self.groups.retain(|run| {
            let hidden = (run.count - 1) * run.stride;
            if Some(run.start) == self.uncertain_start
                || run.count < MIN_COUNT
                || hidden > remaining
                || run.width > available_cols
            {
                return false;
            }
            remaining -= hidden;
            true
        });
        self.expanded.retain(|start| self.groups.iter().any(|run| run.start == *start));
    }
}

fn wraps(cells: &[Cell]) -> bool {
    cells.last().is_some_and(|c| c.flags.intersects(Flags::WRAPLINE))
}

// Only ignore the clock in the known log4j timestamp. Never strip arbitrary
// numbers, severities, IDs, paths or whitespace from the message itself.
fn log_prefix(cells: &[Cell]) -> Option<usize> {
    let prefix = match cells.first()?.c {
        'W' | 'I' | '[' => 0,
        '0'..='9' => {
            let time = cells.get(..24)?;
            for (i, c) in time.iter().enumerate() {
                if !match i {
                    4 | 7 => c.c == '-',
                    10 | 23 => c.c == ' ',
                    13 | 16 => c.c == ':',
                    19 => c.c == ',' || c.c == '.',
                    _ => c.c.is_ascii_digit(),
                } {
                    return None;
                }
            }
            let pair = |i: usize| (time[i].c as u8 - b'0') * 10 + time[i + 1].c as u8 - b'0';
            if !(1..=12).contains(&pair(5))
                || !(1..=31).contains(&pair(8))
                || pair(11) >= 24
                || pair(14) >= 60
                || pair(17) >= 60
            {
                return None;
            }
            24
        },
        _ => return None,
    };
    let rest = &cells[prefix..];
    for level in ["WARN ", "INFO ", "[WARN] ", "[INFO] "] {
        if rest.len() > level.len()
            && rest.iter().take(level.len()).map(|c| c.c).eq(level.chars())
            && rest[level.len()..].iter().any(|c| !c.c.is_whitespace())
        {
            return Some(prefix);
        }
    }
    None
}
