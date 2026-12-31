//! Some TUIs paint each row separately, so the terminal has no WRAPLINE flag.
//! Require an edge plus a closing delimiter or a path-shaped continuation. Never
//! add a guessed separator, or include either margin in the clickable ranges.
use super::*;

pub(super) const MAX_ROWS: usize = 32;
const MAX_BYTES: usize = 64 * 1024;
const MAX_INDENT: usize = 8;
const RIGHT_MARGIN: usize = 2;

fn supported(s: &str) -> bool {
    ["https://", "http://", "file:"]
        .iter()
        .any(|prefix| s.get(..prefix.len()).is_some_and(|head| head.eq_ignore_ascii_case(prefix)))
        || s.starts_with("~/")
        || s.starts_with("~\\")
        || s.starts_with("\\\\")
        || matches!(s.as_bytes(), [drive, b':', b'/' | b'\\', ..] if drive.is_ascii_alphabetic())
}

fn at_edge<T>(term: &Term<T>, point: Point) -> bool {
    point.column.0 + RIGHT_MARGIN >= term.last_column().0
}

fn edge<T>(term: &Term<T>, line: Line) -> Option<Point> {
    let last = term.last_column().0;
    (last.saturating_sub(RIGHT_MARGIN)..=last).rev().find_map(|col| {
        let point = Point::new(line, Column(col));
        let cell = &term.grid()[point];
        (cell.c != ' ' || cell.flags.contains(Flags::WIDE_CHAR_SPACER)).then_some(point)
    })
}

/// A visible suffix may have its scheme just above the viewport. Do not scan
/// unrelated history when the preceding row has an ordinary short ending.
pub(super) fn context_start<T>(term: &Term<T>, mut line: Line) -> Line {
    for _ in 1..MAX_ROWS {
        if line <= term.topmost_line() || edge(term, line - 1).is_none() {
            break;
        }
        line -= 1i32;
    }
    line
}

fn plain_text<T>(term: &Term<T>, range: &Match) -> Option<String> {
    let mut iter = term.grid().iter_from(*range.start());
    loop {
        let cell = iter.cell();
        if cell.flags.contains(Flags::HIDDEN)
            || cell.hyperlink().is_some()
            || cell.c.is_control()
            || matches!(cell.c, '│' | '┃' | '║' | '─' | '┼' | '┬' | '┴')
        {
            return None;
        }
        if iter.point() >= *range.end() {
            break;
        }
        iter.next()?;
    }
    let text = term.bounds_to_string(*range.start(), *range.end());
    (!text.is_empty() && !text.contains('\n')).then_some(text)
}

fn continues(prefix: &str, part: &str, standalone: bool, indented: bool) -> bool {
    // A hard break after a host name is ambiguous. Never change the origin
    // just because the next row begins with something like a file name.
    if let Some((_, rest)) = prefix.split_once("://")
        && !rest.contains(['/', '?', '#'])
        && !part.starts_with(['/', '?', '#'])
    {
        return false;
    }
    if part.starts_with('%')
        && !part.as_bytes().get(1..3).is_some_and(|s| s.iter().all(u8::is_ascii_hexdigit))
    {
        return false;
    }
    if part.starts_with(['/', '\\']) && prefix.ends_with(['/', '\\']) {
        return false;
    }
    if part.contains('=') && !prefix.contains('?') && !part.contains('?') {
        return false;
    }
    part.contains(['/', '\\', '?', '&', '#', '%'])
        || part.rsplit_once('.').is_some_and(|(_, ext)| ext.starts_with(char::is_alphanumeric))
        || (part.contains('=') && prefix.contains('?'))
        || (standalone
            && indented
            && (prefix.ends_with(['/', '\\', '=', '&', '?', '-', '_', '.'])
                || (part.bytes().any(|b| b.is_ascii_digit())
                    && part.bytes().any(|b| b.is_ascii_alphabetic())))
            && part.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_')))
}

fn next_fragment<T>(term: &Term<T>, line: Line, quote: Option<char>) -> Option<(Match, bool)> {
    let left =
        (0..term.columns().min(MAX_INDENT + 1)).find(|&i| term.grid()[line][Column(i)].c != ' ')?;
    let mut right = None;
    let mut closed = false;
    for i in left..term.columns() {
        let cell = &term.grid()[line][Column(i)];
        if Some(cell.c) == quote {
            closed = true;
            break;
        }
        if quote.is_none()
            && !cell.flags.contains(Flags::WIDE_CHAR_SPACER)
            && (cell.c.is_whitespace()
                || matches!(
                    cell.c,
                    '"' | '`' | '<' | '>' | '，' | '。' | '；' | '：' | '！' | '？' | '、'
                ))
        {
            break;
        }
        if cell.c != ' ' || cell.flags.contains(Flags::WIDE_CHAR_SPACER) {
            right = Some(i);
        }
    }
    Some((Point::new(line, Column(left))..=Point::new(line, Column(right?)), closed))
}

pub(super) fn extend<T>(term: &Term<T>, matched: &Match) -> Option<FragmentedLink> {
    let start = *matched.start();
    let end = *matched.end();
    if end.line >= term.bottommost_line() {
        return None;
    }
    let before = start.sub(term, Boundary::Grid, 1);
    let cell = &term.grid()[before];
    let quote = (matches!(cell.c, '\'' | '"' | '`')
        && (before.line == start.line || cell.flags.contains(Flags::WRAPLINE)))
    .then_some(cell.c);
    if quote.is_none() && !at_edge(term, end) {
        return None;
    }
    let mut last = edge(term, end.line)?;
    if last < end {
        return None;
    }
    let first = start..=last;
    let prefix = plain_text(term, &first)?;
    if !supported(&prefix) {
        return None;
    }
    if let Some(quote) = quote {
        if prefix.contains(quote) {
            return None;
        }
    } else if last != end {
        // A query separator or extension dot can be trimmed by first-row postprocessing.
        let extra = term.bounds_to_string(end.add(term, Boundary::Grid, 1), last);
        if !extra.chars().all(|c| matches!(c, '.' | '?')) {
            return None;
        }
    }
    let mut link = FragmentedLink { fragments: vec![first], target: prefix, complete: true };
    let mut indent = None;
    while at_edge(term, last) && last.line < term.bottommost_line() {
        let Some((span, closed)) = next_fragment(term, last.line + 1, quote) else { break };
        let left = span.start().column;
        if *indent.get_or_insert(left) != left {
            break;
        }
        let Some(part) = plain_text(term, &span) else { break };
        if supported(&part)
            || part.starts_with(['\'', '"', '`', '>', '$', '|'])
            || part.starts_with("../")
            || part.starts_with("./")
            || part.contains(':')
        {
            break;
        }
        let standalone = span.end().column == term.last_column()
            || (span.end().column.0 + 1..term.columns())
                .all(|col| term.grid()[span.end().line][Column(col)].c == ' ');
        if quote.is_none() && !continues(&link.target, &part, standalone, left.0 > 0) {
            break;
        }
        if link.fragments.len() == MAX_ROWS || link.target.len() + part.len() > MAX_BYTES {
            link.complete = false;
            return Some(link);
        }
        last = *span.end();
        link.target.push_str(&part);
        link.fragments.push(span);
        if closed {
            return Some(link);
        }
    }
    if quote.is_some() || link.fragments.len() < 2 {
        return None;
    }
    // Reuse bracket balancing across the full range, including a pair split
    // across two rows. The target itself contains no physical newlines.
    let span = link.fragments.last_mut()?;
    let clean = HintPostProcessor::process(term, &(start..=last))?;
    if clean.end() < span.start() {
        return None;
    }
    if *clean.end() != last {
        *span = *span.start()..=*clean.end();
        link.target =
            link.fragments.iter().map(|r| term.bounds_to_string(*r.start(), *r.end())).collect();
    }
    Some(link)
}
