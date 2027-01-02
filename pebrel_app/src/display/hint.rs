use std::borrow::Cow;
use std::cmp::{self, Reverse};
use std::collections::HashSet;
use std::iter;
use std::sync::Arc;

use ahash::RandomState;
use winit::keyboard::ModifiersState;

use pebrel_terminal::grid::{BidirectionalIterator, Dimensions};
use pebrel_terminal::index::{Boundary, Column, Direction, Line, Point};
use pebrel_terminal::term::cell::{Flags, Hyperlink};
use pebrel_terminal::term::search::{Match, RegexIter, RegexSearch};
use pebrel_terminal::term::{Term, TermMode};

use crate::config::UiConfig;
use crate::config::ui_config::{Hint, HintAction};

#[path = "hint/table.rs"]
mod table;

#[path = "hint/wrapped.rs"]
mod wrapped;

#[cfg(test)]
#[path = "hint/wrapped_tests.rs"]
mod wrapped_tests;

/// Maximum number of linewraps followed outside of the viewport during search highlighting.
pub const MAX_SEARCH_LINES: usize = 100;

/// Percentage of characters in the hints alphabet used for the last character.
const HINT_SPLIT_PERCENTAGE: f32 = 0.5;

/// Keyboard regex hint state.
pub struct HintState {
    /// Hint currently in use.
    hint: Option<Arc<Hint>>,

    /// Alphabet for hint labels.
    alphabet: String,

    /// Visible matches.
    matches: Vec<Match>,

    /// Key label for each visible match.
    labels: Vec<Vec<char>>,

    /// Keys pressed for hint selection.
    keys: Vec<char>,
}

impl HintState {
    /// Initialize an inactive hint state.
    pub fn new<S: Into<String>>(alphabet: S) -> Self {
        Self {
            alphabet: alphabet.into(),
            hint: Default::default(),
            matches: Default::default(),
            labels: Default::default(),
            keys: Default::default(),
        }
    }

    /// Check if a hint selection is in progress.
    pub fn active(&self) -> bool {
        self.hint.is_some()
    }

    /// Start the hint selection process.
    pub fn start(&mut self, hint: Arc<Hint>) {
        self.hint = Some(hint);
    }

    /// Cancel the hint highlighting process.
    fn stop(&mut self) {
        self.matches.clear();
        self.labels.clear();
        self.keys.clear();
        self.hint = None;
    }

    /// Update the visible hint matches and key labels.
    pub fn update_matches<T>(&mut self, term: &Term<T>) {
        let hint = match self.hint.as_mut() {
            Some(hint) => hint,
            None => return,
        };

        // Clear current matches.
        self.matches.clear();

        // Add escape sequence hyperlinks.
        if hint.content.hyperlinks {
            self.matches.extend(visible_unique_hyperlinks_iter(term));
        }

        // Add visible regex matches.
        if let Some(regex) = hint.content.regex.as_ref() {
            regex.with_compiled(|regex| {
                let matches = visible_regex_match_iter(term, regex);

                // Apply post-processing and search for sub-matches if necessary.
                if hint.post_processing {
                    let mut matches = matches.collect::<Vec<_>>();
                    self.matches.extend(matches.drain(..).flat_map(|rm| {
                        HintPostProcessor::new(term, regex, rm).collect::<Vec<_>>()
                    }));
                } else {
                    self.matches.extend(matches);
                }
            });
        }

        // Cancel highlight with no visible matches.
        if self.matches.is_empty() {
            self.stop();
            return;
        }

        // Sort and dedup ranges. Currently overlapped but not exactly same ranges are kept.
        self.matches.sort_by_key(|bounds| (*bounds.start(), Reverse(*bounds.end())));
        self.matches.dedup_by_key(|bounds| *bounds.start());

        let mut generator = HintLabels::new(&self.alphabet, HINT_SPLIT_PERCENTAGE);
        let match_count = self.matches.len();
        let keys_len = self.keys.len();

        // Get the label for each match.
        self.labels.resize(match_count, Vec::new());
        for i in (0..match_count).rev() {
            let mut label = generator.next();
            if label.len() >= keys_len && label[..keys_len] == self.keys[..] {
                self.labels[i] = label.split_off(keys_len);
            } else {
                self.labels[i] = Vec::new();
            }
        }
    }

    /// Handle keyboard input during hint selection.
    pub fn keyboard_input<T>(&mut self, term: &Term<T>, c: char) -> Option<HintMatch> {
        match c {
            // Use backspace to remove the last character pressed.
            '\x08' | '\x1f' => {
                self.keys.pop();
            },
            // Cancel hint highlighting on ESC/Ctrl+c.
            '\x1b' | '\x03' => self.stop(),
            _ => (),
        }

        // Update the visible matches.
        self.update_matches(term);

        let hint = self.hint.as_ref()?;

        // Find the last label starting with the input character.
        let mut labels = self.labels.iter().enumerate().rev();
        let (index, label) = labels.find(|(_, label)| !label.is_empty() && label[0] == c)?;

        // Check if the selected label is fully matched.
        if label.len() == 1 {
            let bounds = self.matches[index].clone();
            let hint = hint.clone();

            // Exit hint mode unless it requires explicit dismissal.
            if hint.persist {
                self.keys.clear();
            } else {
                self.stop();
            }

            // Hyperlinks take precedence over regex matches.
            let hyperlink = term.grid()[*bounds.start()].hyperlink();
            let repaired_uri = hyperlink
                .as_ref()
                .and_then(|link| repair_hyperlink_uri_in_term(term, &bounds, link))
                .map(Arc::from);
            Some(HintMatch { bounds, hyperlink, repaired_uri, fragmented: None, hint })
        } else {
            // Store character to preserve the selection.
            self.keys.push(c);

            None
        }
    }

    /// Hint key labels.
    pub fn labels(&self) -> &Vec<Vec<char>> {
        &self.labels
    }

    /// Visible hint regex matches.
    pub fn matches(&self) -> &[Match] {
        &self.matches
    }

    /// Update the alphabet used for hint labels.
    pub fn update_alphabet(&mut self, alphabet: &str) {
        if self.alphabet != alphabet {
            alphabet.clone_into(&mut self.alphabet);
            self.keys.clear();
        }
    }
}

/// Layout padding and table borders are not clickable and do not belong in the target.
#[derive(Clone, Debug, PartialEq, Eq)]
struct FragmentedLink {
    fragments: Vec<Match>,
    target: String,
    complete: bool,
}

impl FragmentedLink {
    fn contains(&self, point: Point) -> bool {
        self.fragments.iter().any(|range| range.contains(&point))
    }
}

/// Hint match which was selected by the user.
#[derive(PartialEq, Eq, Debug, Clone)]
pub struct HintMatch {
    /// Terminal range matching the hint.
    bounds: Match,

    /// OSC 8 hyperlink.
    hyperlink: Option<Hyperlink>,

    /// Repaired URI when an OSC 8 local `file:` link contains UTF-8 replacement corruption.
    repaired_uri: Option<Arc<str>>,

    fragmented: Option<FragmentedLink>,

    /// Hint which triggered this match.
    hint: Arc<Hint>,
}

impl HintMatch {
    #[inline]
    pub fn should_highlight(&self, point: Point, pointed_hyperlink: Option<&Hyperlink>) -> bool {
        self.hyperlink.as_ref() == pointed_hyperlink
            && (self.hyperlink.is_some() || self.contains(point))
    }

    pub fn contains(&self, point: Point) -> bool {
        self.fragmented
            .as_ref()
            .map_or_else(|| self.bounds.contains(&point), |link| link.contains(point))
    }

    #[inline]
    pub fn action(&self) -> &HintAction {
        &self.hint.action
    }

    #[inline]
    pub fn bounds(&self) -> &Match {
        &self.bounds
    }

    pub fn hyperlink(&self) -> Option<&Hyperlink> {
        self.hyperlink.as_ref()
    }

    /// Effective OSC 8 URI for hover previews, preferring an in-memory repaired URI when the
    /// raw hyperlink suffered UTF-8 / C1 truncation or replacement corruption.
    pub fn effective_hyperlink_uri(&self) -> Option<&str> {
        self.repaired_uri.as_deref().or_else(|| self.hyperlink.as_ref().map(Hyperlink::uri))
    }

    /// Revalidated in-memory repair candidate for an OSC 8 local `file:` URI containing `U+FFFD`.
    ///
    /// Callers must check the raw [`Self::text`] target first so existing literal filenames take
    /// precedence, and so copy/custom hint actions continue to operate on the original match.
    pub fn repaired_hyperlink_uri<T>(&self, term: &Term<T>) -> Option<String> {
        let hyperlink = self.hyperlink.as_ref()?;
        let (validated, bounds) = hyperlink_at(term, *self.bounds.start())?;
        (&validated == hyperlink && bounds == self.bounds)
            .then(|| repair_hyperlink_uri_in_term(term, &bounds, &validated))
            .flatten()
    }

    /// Get the text content of the hint match.
    ///
    /// This will always revalidate the hint text, to account for terminal content
    /// changes since the [`HintMatch`] was constructed. The text of the hint might
    /// be different from its original value, but it will **always** be a valid
    /// match for this hint.
    pub fn text<T>(&self, term: &Term<T>) -> Option<Cow<'_, str>> {
        // Revalidate hyperlink match.
        if let Some(hyperlink) = &self.hyperlink {
            let (validated, bounds) = hyperlink_at(term, *self.bounds.start())?;
            return (&validated == hyperlink && bounds == self.bounds)
                .then(|| hyperlink.uri().into());
        }

        // Revalidate regex match.
        if let Some(link) = &self.fragmented {
            let (_, current) = mouse_regex_at(term, &self.hint, *self.bounds.start())?;
            let current = current?;
            return (current.complete && &current == link).then(|| current.target.into());
        }
        let regex = self.hint.content.regex.as_ref()?;
        let bounds = regex.with_compiled(|regex| {
            regex_match_at(term, *self.bounds.start(), regex, self.hint.post_processing)
        })??;
        (bounds == self.bounds)
            .then(|| term.bounds_to_string(*bounds.start(), *bounds.end()).into())
    }
}

/// Generator for creating new hint labels.
struct HintLabels {
    /// Full character set available.
    alphabet: Vec<char>,

    /// Alphabet indices for the next label.
    indices: Vec<usize>,

    /// Point separating the alphabet's head and tail characters.
    ///
    /// To make identification of the tail character easy, part of the alphabet cannot be used for
    /// any other position.
    ///
    /// All characters in the alphabet before this index will be used for the last character, while
    /// the rest will be used for everything else.
    split_point: usize,
}

impl HintLabels {
    /// Create a new label generator.
    ///
    /// The `split_ratio` should be a number between 0.0 and 1.0 representing the percentage of
    /// elements in the alphabet which are reserved for the tail of the hint label.
    fn new(alphabet: impl Into<String>, split_ratio: f32) -> Self {
        let alphabet: Vec<char> = alphabet.into().chars().collect();
        let split_point = ((alphabet.len() - 1) as f32 * split_ratio.min(1.)) as usize;

        Self { indices: vec![0], split_point, alphabet }
    }

    /// Get the characters for the next label.
    fn next(&mut self) -> Vec<char> {
        let characters = self.indices.iter().rev().map(|index| self.alphabet[*index]).collect();
        self.increment();
        characters
    }

    /// Increment the character sequence.
    fn increment(&mut self) {
        // Increment the last character; if it's not at the split point we're done.
        let tail = &mut self.indices[0];
        if *tail < self.split_point {
            *tail += 1;
            return;
        }
        *tail = 0;

        // Increment all other characters in reverse order.
        let alphabet_len = self.alphabet.len();
        for index in self.indices.iter_mut().skip(1) {
            if *index + 1 == alphabet_len {
                // Reset character and move to the next if it's already at the limit.
                *index = self.split_point + 1;
            } else {
                // If the character can be incremented, we're done.
                *index += 1;
                return;
            }
        }

        // Extend the sequence with another character when nothing could be incremented.
        self.indices.push(self.split_point + 1);
    }
}

/// Iterate over all visible regex matches.
pub fn visible_regex_match_iter<'a, T>(
    term: &'a Term<T>,
    regex: &'a mut RegexSearch,
) -> impl Iterator<Item = Match> + 'a {
    regex_match_iter(term, regex, false)
}

fn regex_match_iter<'a, T>(
    term: &'a Term<T>,
    regex: &'a mut RegexSearch,
    with_margins: bool,
) -> impl Iterator<Item = Match> + 'a {
    let viewport_start = Line(-(term.grid().display_offset() as i32));
    let viewport_end = viewport_start + term.bottommost_line();
    let first =
        if with_margins { wrapped::context_start(term, viewport_start) } else { viewport_start };
    let mut start = term.line_search_left(Point::new(first, Column(0)));
    let mut end = term.line_search_right(Point::new(viewport_end, Column(0)));
    let logical_start = start;
    let logical_end = end;
    start.line = start.line.max(viewport_start - MAX_SEARCH_LINES);
    end.line = end.line.min(viewport_end + MAX_SEARCH_LINES);

    RegexIter::new(start, end, Direction::Right, term, regex)
        .skip_while(move |rm| rm.end().line < first)
        .take_while(move |rm| rm.start().line <= viewport_end)
        // 人工搜索限额不是 URL 的真实终点，不接受碰到限额的残缺匹配。
        .filter(move |rm| !(start > logical_start && *rm.start() == start
            || end < logical_end && *rm.end() == end))
}

/// Iterate over all visible hyperlinks, yanking only unique ones.
pub fn visible_unique_hyperlinks_iter<T>(term: &Term<T>) -> impl Iterator<Item = Match> + '_ {
    let mut display_iter = term.grid().display_iter().peekable();

    // Avoid creating hints for the same hyperlinks, but from a different places.
    let mut unique_hyperlinks = HashSet::<Hyperlink, RandomState>::default();

    iter::from_fn(move || {
        // Find the start of the next unique hyperlink.
        let (cell, hyperlink) = display_iter.find_map(|cell| {
            let hyperlink = cell.hyperlink()?;
            (!unique_hyperlinks.contains(&hyperlink)).then(|| {
                unique_hyperlinks.insert(hyperlink.clone());
                (cell, hyperlink)
            })
        })?;

        let start = cell.point;
        let mut end = start;

        // Find the end bound of just found unique hyperlink.
        while let Some(next_cell) = display_iter.peek() {
            // Cell at display iter doesn't match, yield the hyperlink and start over with
            // `find_map`.
            if next_cell.hyperlink().as_ref() != Some(&hyperlink) {
                break;
            }

            // Advance to the next cell.
            end = next_cell.point;
            let _ = display_iter.next();
        }

        Some(start..=end)
    })
}

/// Collect every visible range which supports the same mouse interaction as a hint.
///
/// Unlike keyboard hint labels, persistent link decoration must retain repeated
/// OSC 8 targets: two files resolving to the same URI are still two affordances.
pub fn visible_clickable_matches<T>(term: &Term<T>, config: &UiConfig) -> Vec<Match> {
    let mut matches = Vec::new();

    for hint in config
        .hints
        .enabled
        .iter()
        .filter(|hint| hint.mouse.as_ref().is_some_and(|mouse| mouse.enabled))
    {
        if hint.content.hyperlinks {
            matches.extend(visible_hyperlinks_iter(term));
        }

        let first_visible = Line(-(term.grid().display_offset() as i32));
        visit_mouse_matches(term, hint, None, |bounds, link| {
            if let Some(link) = link {
                if link.complete {
                    matches.extend(
                        link.fragments.into_iter().filter(|r| r.end().line >= first_visible),
                    );
                }
            } else if bounds.end().line >= first_visible {
                matches.push(bounds);
            }
            false
        });
    }

    merge_overlapping_matches(matches)
}

/// Underlines and mouse hit testing must interpret the same physical fragments.
/// Limit pointer lookups to candidates that can reach the requested cell.
fn visit_mouse_matches<T>(
    term: &Term<T>,
    hint: &Hint,
    point: Option<Point>,
    mut visit: impl FnMut(Match, Option<FragmentedLink>) -> bool,
) {
    let Some(pattern) = &hint.content.regex else { return };
    pattern.with_hint_pattern(|regex, builtin| {
        let wrap = hint.post_processing && builtin;
        let raw = regex_match_iter(term, regex, wrap)
            .take_while(|m| point.is_none_or(|p| *m.start() <= p))
            .filter(|m| point.is_none_or(|p| m.end().line >= p.line - wrapped::MAX_ROWS))
            .collect::<Vec<_>>();
        for bounds in raw {
            let mut emit = |range: Match| {
                let link = table::at(term, *range.start())
                    .filter(|link| link.fragments.first() == Some(&range))
                    .or_else(|| wrap.then(|| wrapped::extend(term, &range)).flatten());
                visit(range, link)
            };
            if hint.post_processing {
                if HintPostProcessor::new(term, regex, bounds).any(emit) {
                    break;
                }
            } else if emit(bounds) {
                break;
            }
        }
    });
}

fn mouse_regex_at<T>(
    term: &Term<T>,
    hint: &Hint,
    point: Point,
) -> Option<(Match, Option<FragmentedLink>)> {
    let mut result = None;
    visit_mouse_matches(term, hint, Some(point), |bounds, link| {
        if let Some(link) = link {
            if !link.contains(point) {
                return false;
            }
            if link.complete {
                let start = *link.fragments[0].start();
                let end = *link.fragments.last().unwrap().end();
                result = Some((start..=end, Some(link)));
            }
        } else if bounds.contains(&point) {
            result = Some((bounds, None));
        }
        result.is_some()
    });
    result
}

/// Iterate over every contiguous visible OSC 8 range, including duplicate URIs.
fn visible_hyperlinks_iter<T>(term: &Term<T>) -> impl Iterator<Item = Match> + '_ {
    let mut display_iter = term.grid().display_iter().peekable();

    iter::from_fn(move || {
        let (cell, hyperlink) = display_iter.find_map(|cell| {
            let hyperlink = cell.hyperlink()?;
            Some((cell, hyperlink))
        })?;
        let start = cell.point;
        let mut end = start;

        while let Some(next_cell) = display_iter.peek() {
            if next_cell.hyperlink().as_ref() != Some(&hyperlink) {
                break;
            }
            end = next_cell.point;
            let _ = display_iter.next();
        }

        Some(start..=end)
    })
}

/// Sort and merge overlaps so render-time membership checks stay linear in cells + links.
fn merge_overlapping_matches(mut matches: Vec<Match>) -> Vec<Match> {
    matches.sort_by_key(|bounds| (*bounds.start(), Reverse(*bounds.end())));
    let mut merged: Vec<Match> = Vec::with_capacity(matches.len());

    for bounds in matches {
        if let Some(last) = merged.last_mut() {
            if bounds.start() <= last.end() {
                let start = *last.start();
                let end = cmp::max(*last.end(), *bounds.end());
                *last = start..=end;
                continue;
            }
        }
        merged.push(bounds);
    }

    merged
}

/// Retrieve the match, if the specified point is inside the content matching the regex.
fn regex_match_at<T>(
    term: &Term<T>,
    point: Point,
    regex: &mut RegexSearch,
    post_processing: bool,
) -> Option<Match> {
    let regex_match = visible_regex_match_iter(term, regex).find(|rm| rm.contains(&point))?;

    // Apply post-processing and search for sub-matches if necessary.
    if post_processing {
        HintPostProcessor::new(term, regex, regex_match).find(|rm| rm.contains(&point))
    } else {
        Some(regex_match)
    }
}

/// Check if there is a hint highlighted at the specified point.
pub fn highlighted_at<T>(
    term: &Term<T>,
    config: &UiConfig,
    point: Point,
    mouse_mods: ModifiersState,
) -> Option<HintMatch> {
    highlighted_at_with_mouse_override(term, config, point, mouse_mods, false)
}

/// Allow a shell's explicit link gesture to override application mouse reporting.
/// Configured hint modifiers and the mouse-enabled flag are still respected.
pub fn highlighted_at_with_mouse_override<T>(
    term: &Term<T>,
    config: &UiConfig,
    point: Point,
    mouse_mods: ModifiersState,
    override_mouse_mode: bool,
) -> Option<HintMatch> {
    let mouse_mode = term.mode().intersects(TermMode::MOUSE_MODE);

    config.hints.enabled.iter().find_map(|hint| {
        // Check if all required modifiers are pressed.
        let highlight = hint.mouse.is_some_and(|mouse| {
            mouse.enabled
                && mouse_mods.contains(mouse.mods.0)
                && (!mouse_mode
                    || override_mouse_mode
                    || mouse_mods.contains(ModifiersState::SHIFT))
        });
        if !highlight {
            return None;
        }

        if let Some((hyperlink, bounds)) =
            hint.content.hyperlinks.then(|| hyperlink_at(term, point)).flatten()
        {
            let repaired_uri =
                repair_hyperlink_uri_in_term(term, &bounds, &hyperlink).map(Arc::from);
            return Some(HintMatch {
                bounds,
                hyperlink: Some(hyperlink),
                repaired_uri,
                fragmented: None,
                hint: hint.clone(),
            });
        }

        if let Some((bounds, fragmented)) = mouse_regex_at(term, hint, point) {
            return Some(HintMatch {
                bounds,
                fragmented,
                hint: hint.clone(),
                hyperlink: None,
                repaired_uri: None,
            });
        }

        None
    })
}

/// Repair an OSC 8 local `file:` URI purely in memory from the terminal cells covered by `bounds`
/// (and across TUI hard-wrap margin spaces when a single hyperlink wraps across adjacent rows).
fn repair_hyperlink_uri_in_term<T>(
    term: &Term<T>,
    bounds: &Match,
    hyperlink: &Hyperlink,
) -> Option<String> {
    let uri = hyperlink.uri();
    if !crate::file_uri::has_utf8_replacement_corruption(uri) {
        return None;
    }
    let contiguous = term.bounds_to_string(*bounds.start(), *bounds.end());
    if let Some(repaired) = crate::file_uri::repair_corrupted_file_uri_with_text(uri, &contiguous) {
        return Some(repaired);
    }
    let wrapped = wrapped_hyperlink_span_text(term, bounds, hyperlink)?;
    crate::file_uri::repair_corrupted_file_uri_with_text(uri, &wrapped)
}

/// Join adjacent hard-wrapped segments of the same `hyperlink` separated only by unlinked `' '`
/// padding across a single row break (e.g. TUI left/right margin spaces).
///
/// Segments must share both URI and explicit OSC 8 `id=` identity (`None` matches `None`, and
/// `Some(a)` matches only `Some(a)`), preserving boundaries between distinct explicit IDs.
fn wrapped_hyperlink_span_text<T>(
    term: &Term<T>,
    bounds: &Match,
    hyperlink: &Hyperlink,
) -> Option<String> {
    const MAX_WRAPPED_NEIGHBOR_LINES: usize = 3;

    let mut prefixes = Vec::new();
    let mut start = *bounds.start();
    while prefixes.len() < MAX_WRAPPED_NEIGHBOR_LINES
        && let Some(seg) = adjacent_wrapped_segment(term, start, hyperlink, false)
    {
        start = *seg.start();
        prefixes.push(seg);
    }

    let mut suffixes = Vec::new();
    let mut end = *bounds.end();
    while suffixes.len() < MAX_WRAPPED_NEIGHBOR_LINES
        && let Some(seg) = adjacent_wrapped_segment(term, end, hyperlink, true)
    {
        end = *seg.end();
        suffixes.push(seg);
    }

    if prefixes.is_empty() && suffixes.is_empty() {
        return None;
    }

    let mut out = String::new();
    for range in prefixes.iter().rev() {
        out.push_str(&term.bounds_to_string(*range.start(), *range.end()));
    }
    out.push_str(&term.bounds_to_string(*bounds.start(), *bounds.end()));
    for range in &suffixes {
        out.push_str(&term.bounds_to_string(*range.start(), *range.end()));
    }
    Some(out)
}

fn adjacent_wrapped_segment<T>(
    term: &Term<T>,
    edge: Point,
    target: &Hyperlink,
    forward: bool,
) -> Option<Match> {
    let grid = term.grid();
    let max_gap_cells = term.columns().saturating_add(16);
    let expected_line = if forward { edge.line + 1 } else { edge.line - 1 };
    let mut iter = grid.iter_from(edge);
    let mut gap_steps = 0;
    let mut hit = None;

    while let Some(cell) = if forward { iter.next() } else { iter.prev() } {
        if cell.flags.intersects(Flags::WIDE_CHAR_SPACER | Flags::LEADING_WIDE_CHAR_SPACER) {
            continue;
        }
        if cell.hyperlink().is_none() && cell.c == ' ' {
            gap_steps += 1;
            if gap_steps > max_gap_cells {
                return None;
            }
            continue;
        }
        if let Some(link) = cell.hyperlink()
            && link.uri() == target.uri()
            && link.explicit_id() == target.explicit_id()
            && cell.point.line == expected_line
        {
            hit = Some((cell.point, link));
        }
        break;
    }

    let (anchor, seg_link) = hit?;
    let mut bound = anchor;
    while let Some(cell) = if forward { iter.next() } else { iter.prev() } {
        if cell.hyperlink().as_ref() == Some(&seg_link) {
            bound = cell.point;
        } else {
            break;
        }
    }
    Some(if forward { anchor..=bound } else { bound..=anchor })
}

/// Retrieve the hyperlink with its range, if there is one at the specified point.
///
/// This will only return contiguous cells, even if another hyperlink with the same ID exists.
fn hyperlink_at<T>(term: &Term<T>, point: Point) -> Option<(Hyperlink, Match)> {
    // The caller derives `point` from a `SizeInfo` that can momentarily lead
    // the grid by a column/row during a resize or sidebar toggle (the
    // asymmetric-padding reflow lands a frame later). Indexing the grid with a
    // stale over-max point would panic, so bail if it's out of the grid's real
    // bounds — an out-of-grid pixel is never on a hyperlink anyway.
    let grid = term.grid();
    if point.column.0 >= grid.columns() || point.line.0 >= grid.screen_lines() as i32 {
        return None;
    }

    let hyperlink = term.grid()[point].hyperlink()?;

    let grid = term.grid();

    let mut match_end = point;
    for cell in grid.iter_from(point) {
        if cell.hyperlink().is_some_and(|link| link == hyperlink) {
            match_end = cell.point;
        } else {
            break;
        }
    }

    let mut match_start = point;
    let mut iter = grid.iter_from(point);
    while let Some(cell) = iter.prev() {
        if cell.hyperlink().is_some_and(|link| link == hyperlink) {
            match_start = cell.point;
        } else {
            break;
        }
    }

    Some((hyperlink, match_start..=match_end))
}

/// Iterator over all post-processed matches inside an existing hint match.
struct HintPostProcessor<'a, T> {
    /// Regex search DFAs.
    regex: &'a mut RegexSearch,

    /// Terminal reference.
    term: &'a Term<T>,

    /// Next hint match in the iterator.
    next_match: Option<Match>,

    /// Start point for the next search.
    start: Point,

    /// End point for the hint match iterator.
    end: Point,
}

impl<'a, T> HintPostProcessor<'a, T> {
    /// Create a new iterator for an unprocessed match.
    fn new(term: &'a Term<T>, regex: &'a mut RegexSearch, regex_match: Match) -> Self {
        let mut post_processor = Self {
            next_match: None,
            start: *regex_match.start(),
            end: *regex_match.end(),
            term,
            regex,
        };

        // Post-process the first hint match.
        post_processor.next_processed_match(regex_match);

        post_processor
    }

    /// Apply some hint post processing heuristics.
    ///
    /// This will check the end of the hint and make it shorter if certain characters are determined
    /// to be unlikely to be intentionally part of the hint.
    ///
    /// This is most useful for identifying URLs appropriately.
    fn process(term: &Term<T>, regex_match: &Match) -> Option<Match> {
        let mut iter = term.grid().iter_from(*regex_match.start());

        let mut c = iter.cell().c;
        let mut start = *regex_match.start();
        let end = *regex_match.end();
        if start == term.line_search_left(start) && c.is_ascii_alphanumeric() {
            let mut prefix = term.grid().iter_from(start);
            let mut at = false;
            loop {
                let ch = prefix.cell().c;
                if ch == ':' && at {
                    if let Some(next) = prefix.next()
                        && next.c == '/'
                    {
                        start = next.point;
                        iter = term.grid().iter_from(start);
                        c = iter.cell().c;
                    }
                    break;
                }
                if !(ch.is_ascii_alphanumeric() || matches!(ch, '_' | '-' | '.' | '@'))
                    || prefix.point() >= end
                {
                    break;
                }
                at |= ch == '@';
                if prefix.next().is_none() {
                    break;
                }
            }
        }
        // Quoted local paths have an explicit boundary and may contain spaces,
        // punctuation and parentheses. Keep the target, not its shell quotes.
        if matches!(c, '\'' | '"') && start < end && term.grid()[end].c == c {
            let inner_start = start.add(term, Boundary::Grid, 1);
            let inner_end = end.sub(term, Boundary::Grid, 1);
            if inner_start <= inner_end {
                return Some(inner_start..=inner_end);
            }
        }

        // Truncate uneven number of brackets.
        let mut open_parents = 0;
        let mut open_brackets = 0;
        let mut note = None;
        loop {
            match c {
                '（' | '【' | '《' | '“' | '‘' => note = Some(iter.point()),
                '）' | '】' | '》' | '”' | '’' => note = None,
                '(' => {
                    open_parents += 1;
                    note = Some(iter.point());
                },
                '[' => open_brackets += 1,
                ')' => {
                    if open_parents == 0 {
                        iter.prev();
                        break;
                    } else {
                        open_parents -= 1;
                        note = None;
                    }
                },
                ']' => {
                    if open_brackets == 0 {
                        iter.prev();
                        break;
                    } else {
                        open_brackets -= 1;
                    }
                },
                _ => (),
            }

            if iter.point() == end {
                break;
            }

            match iter.next() {
                Some(indexed) => c = indexed.cell.c,
                None => break,
            }
        }

        // A space or CJK separator can stop the regex inside a note. Only
        // shorten the match if the same logical line confirms the closing pair.
        if let Some(open) = note.filter(|_| iter.point() == end) {
            let mut look = term.grid().iter_from(end);
            for _ in 0..term.columns() {
                if look.point().column.0 + 1 == term.columns()
                    && !look.cell().flags.contains(Flags::WRAPLINE)
                {
                    break;
                }
                let Some(next) = look.next() else { break };
                if matches!(next.c, ')' | '）' | '】' | '》' | '”' | '’') {
                    if let Some(before) = Self::before_web_note(term, start, next.point)
                        && before < open
                        && before.add(term, Boundary::Grid, 1) == open
                    {
                        iter = term.grid().iter_from(before);
                    }
                    break;
                }
            }
        }

        // The unmatched-bracket path stepped back one cell. Inspect that cell,
        // not the discarded bracket, when trimming a preceding quote or comma.
        c = iter.cell().c;

        // Truncate trailing characters which are likely to be delimiters.
        // A default Bash/WSL prompt has no space between its cwd and $/#.
        // Only trim that suffix in a user@host:~/... prompt; '$' is otherwise
        // legal in paths and URLs, and OSC 8 targets bypass these heuristics.
        if matches!(c, '$' | '#') && Self::is_shell_prompt_path(term, start, iter.point()) {
            if let Some(indexed) = iter.prev() {
                c = indexed.cell.c;
            }
        }
        while iter.point() != start {
            // A double-width opener wrapping at the final column leaves a
            // placeholder there. Selecting it also copies the wrapped opener.
            if iter.cell().flags.contains(Flags::LEADING_WIDE_CHAR_SPACER) {
                iter.prev();
                c = iter.cell().c;
                continue;
            }
            // A wide closing mark can end the match on its spacer. Move the grid
            // boundary, not just the string used to open the link.
            let last = if iter.cell().flags.contains(Flags::WIDE_CHAR_SPACER) {
                iter.point().sub(term, Boundary::Grid, 1)
            } else {
                iter.point()
            };
            if matches!(term.grid()[last].c, '）' | '】' | '》' | '”' | '’')
                && crate::file_uri::is_bracketed_web_value(&term.bounds_to_string(start, last))
            {
                break;
            }
            if let Some(before) = Self::before_web_note(term, start, last) {
                iter = term.grid().iter_from(before);
                c = iter.cell().c;
                continue;
            }
            if !matches!(
                c,
                '.' | ','
                    | ':'
                    | ';'
                    | '?'
                    | '!'
                    | '('
                    | '['
                    | '\''
                    | '。'
                    | '，'
                    | '、'
                    | '；'
                    | '！'
                    | '？'
                    | '）'
                    | '】'
                    | '》'
                    | '”'
                    | '’'
            ) {
                break;
            }

            match iter.prev() {
                Some(indexed) => c = indexed.cell.c,
                None => break,
            }
        }

        if start > iter.point() { None } else { Some(start..=iter.point()) }
    }

    fn before_web_note(term: &Term<T>, start: Point, end: Point) -> Option<Point> {
        let close = term.grid()[end].c;
        let open = match close {
            ')' => '(',
            '）' => '（',
            '】' => '【',
            '》' => '《',
            '”' => '“',
            '’' => '‘',
            _ => return None,
        };
        let prefix = term.bounds_to_string(start, start.add(term, Boundary::Grid, 7).min(end));
        let http_prefix = prefix.get(..7).is_some_and(|s| s.eq_ignore_ascii_case("http://"));
        let https_prefix = prefix.eq_ignore_ascii_case("https://");
        if !http_prefix && !https_prefix {
            return None;
        }
        let mut scan = term.grid().iter_from(end);
        let mut content = false;
        while scan.point() > start {
            let cell = scan.prev()?;
            if cell.c == open {
                if !content || cell.point <= start {
                    return None;
                }
                let before = cell.point.sub(term, Boundary::Grid, 1);
                if close == ')' {
                    let inside = term.bounds_to_string(
                        cell.point.add(term, Boundary::Grid, 1),
                        end.sub(term, Boundary::Grid, 1),
                    );
                    if matches!(term.grid()[before].c, '=' | '?' | '#')
                        || !crate::file_uri::is_line_count_note(&inside)
                    {
                        return None;
                    }
                }
                return Some(before);
            }
            if cell.c == close {
                break;
            }
            content |= !cell.c.is_whitespace();
        }
        None
    }

    fn is_shell_prompt_path(term: &Term<T>, start: Point, end: Point) -> bool {
        if !matches!(term.grid()[start].c, '~' | '/') {
            return false;
        }
        let line_start = term.line_search_left(start);
        if start == line_start {
            return false;
        }
        let mut after = term.grid().iter_from(end);
        if after.next().is_some_and(|cell| !cell.c.is_whitespace()) {
            return false;
        }
        let before = start.sub(term, Boundary::Grid, 1);
        let prefix = term.bounds_to_string(line_start, before);
        let Some(prefix) = prefix.split_whitespace().next_back() else { return false };
        let Some((user, host)) = prefix.strip_suffix(':').and_then(|s| s.rsplit_once('@')) else {
            return false;
        };
        !user.is_empty()
            && !host.is_empty()
            && user
                .chars()
                .chain(host.chars())
                .all(|c| c.is_alphanumeric() || matches!(c, '_' | '-' | '.'))
    }

    /// Loop over submatches until a non-empty post-processed match is found.
    fn next_processed_match(&mut self, mut regex_match: Match) {
        self.next_match = loop {
            if let Some(next_match) = Self::process(self.term, &regex_match) {
                self.start = next_match.end().add(self.term, Boundary::Grid, 1);
                break Some(next_match);
            }

            self.start = regex_match.start().add(self.term, Boundary::Grid, 1);
            if self.start > self.end {
                return;
            }

            match self.term.regex_search_right(self.regex, self.start, self.end) {
                Some(rm) => regex_match = rm,
                None => return,
            }
        };
    }
}

impl<T> Iterator for HintPostProcessor<'_, T> {
    type Item = Match;

    fn next(&mut self) -> Option<Self::Item> {
        let next_match = self.next_match.take()?;

        if self.start <= self.end {
            if let Some(rm) = self.term.regex_search_right(self.regex, self.start, self.end) {
                self.next_processed_match(rm);
            }
        }

        Some(next_match)
    }
}

#[cfg(test)]
mod tests {
    use pebrel_terminal::index::{Column, Line};
    use pebrel_terminal::term::test::mock_term;
    use pebrel_terminal::vte::ansi::Handler;

    use super::*;

    #[test]
    fn complete_link_targets_survive_softwrap_and_explicit_osc8_labels() {
        let config = UiConfig::default();
        let term = mock_term("https://example.com/123456\n7");
        for point in [Point::new(Line(0), Column(5)), Point::new(Line(1), Column(0))] {
            let hit = highlighted_at(&term, &config, point, ModifiersState::CONTROL).unwrap();
            assert_eq!(hit.text(&term).unwrap(), "https://example.com/1234567");
        }
        let term = mock_term("https://example.com/123456\r\n7");
        let hit =
            highlighted_at(&term, &config, Point::new(Line(0), Column(5)), ModifiersState::CONTROL)
                .unwrap();
        assert_eq!(
            hit.text(&term).unwrap(),
            "https://example.com/123456",
            "ordinary hard newlines are separate text"
        );
        let mut term = mock_term("https://example.com/123456");
        term.goto(0, 0);
        term.set_hyperlink(Some(
            Hyperlink::new(None::<&str>, "https://example.com/1234567".into()).into(),
        ));
        for c in "https://example.com/123456".chars() {
            term.input(c);
        }
        let hit =
            highlighted_at(&term, &config, Point::new(Line(0), Column(5)), ModifiersState::CONTROL)
                .unwrap();
        assert_eq!(hit.text(&term).unwrap(), "https://example.com/1234567");
    }

    #[test]
    fn bordered_table_links_resolve_the_same_full_target_from_either_fragment() {
        let first = "https://github.com/Kuddev/pebrel/blob/main/nebula_ap";
        let suffix = "p/src/config/ui_config.rs";
        let source = format!(
            "│ {:10} │ {first} │ {:20} │\r\n│ {:10} │ {suffix:width$} │ {:20} │\r\n├{}┼{}┼{}┤",
            "long URL",
            "source page",
            "",
            "",
            "─".repeat(12),
            "─".repeat(first.len() + 2),
            "─".repeat(22),
            width = first.len()
        );
        let mut term = mock_term(&source);
        let config = UiConfig::default();
        for line in [0, 1] {
            let hit = highlighted_at(
                &term,
                &config,
                Point::new(Line(line), Column(16)),
                ModifiersState::CONTROL,
            )
            .unwrap();
            assert_eq!(hit.text(&term).unwrap(), format!("{first}{suffix}"));
            assert!(
                !hit.should_highlight(Point::new(Line(1), Column(3)), None),
                "table shell is not part of the link"
            );
        }
        let ranges = visible_clickable_matches(&term, &config);
        assert!(ranges.iter().any(|range| range.contains(&Point::new(Line(1), Column(16)))));
        let hit = highlighted_at(
            &term,
            &config,
            Point::new(Line(0), Column(16)),
            ModifiersState::CONTROL,
        )
        .unwrap();
        term.grid_mut()[Point::new(Line(1), Column(13))].c = '┼';
        assert!(hit.text(&term).is_none(), "click must revalidate the table after redraw");
    }

    #[test]
    fn table_record_boundaries_and_new_urls_are_not_joined() {
        let first = "https://example.com/123456";
        for (label, suffix) in [("next", "7"), ("", "https://example.org/67890")] {
            let source = format!(
                "│ {:6} │ {first} │\r\n│ {label:6} │ {suffix:width$} │",
                "entry",
                width = first.len()
            );
            let term = mock_term(&source);
            let hit = highlighted_at(
                &term,
                &UiConfig::default(),
                Point::new(Line(0), Column(11)),
                ModifiersState::CONTROL,
            )
            .unwrap();
            assert_eq!(hit.text(&term).unwrap(), first);
        }
    }

    #[test]
    fn table_lookup_past_the_grid_edge_is_not_a_hit() {
        let term = mock_term("│ entry │ https://example.com/123456 │");
        let past_edge = Point::new(Line(0), Column(term.columns() + 2));
        assert!(
            highlighted_at(&term, &UiConfig::default(), past_edge, ModifiersState::CONTROL)
                .is_none()
        );
    }

    #[test]
    fn search_limit_never_opens_a_truncated_softwrapped_url_prefix() {
        use pebrel_terminal::event::VoidListener;
        use pebrel_terminal::grid::Scroll;
        use pebrel_terminal::term::{Config, test::TermSize};
        use pebrel_terminal::vte::ansi::{Processor, StdSyncHandler};
        let mut term = Term::new(Config::default(), &TermSize::new(20, 4), VoidListener);
        let target = format!("https://example.com/{}7 ", "a".repeat(20 * 140));
        Processor::<StdSyncHandler>::default().advance(&mut term, target.as_bytes());
        term.scroll_display(Scroll::Delta(i32::MAX));
        let start = Point::new(Line(-(term.grid().display_offset() as i32)), Column(0));
        let end = term.line_search_right(start);
        assert!(end.line > start.line + MAX_SEARCH_LINES);
        assert!(term.bounds_to_string(start, end).contains("7"), "full target is still retained");
        let mut regex = RegexSearch::new("https://[^ ]+").unwrap();
        assert_eq!(visible_regex_match_iter(&term, &mut regex).count(), 0);
    }

    #[test]
    fn shell_prompt_symbols_are_not_part_of_clickable_home_paths() {
        for (text, expected) in [
            ("alice@workstation:/mnt/d/project$ ", "/mnt/d/project"),
            ("root@host:/root# ", "/root"),
            ("user@host:/# ", "/"),
            ("alice@workstation:~/.codex$ ", "~/.codex"),
            ("root@host:~/work# ", "~/work"),
            ("alice@workstation:~/工作文档$ echo test", "~/工作文档"),
            ("~/cost$ ", "~/cost$"),
            ("~/repo# ", "~/repo#"),
            ("https://example.com/cost$ ", "https://example.com/cost$"),
            ("user@host:~/price$usd ", "~/price$usd"),
        ] {
            let term = mock_term(text);
            let config = UiConfig::default();
            let matches = visible_clickable_matches(&term, &config);
            assert_eq!(matches.len(), 1, "{text}: {matches:?}");
            assert_eq!(term.bounds_to_string(*matches[0].start(), *matches[0].end()), expected);
            let end = *matches[0].end();
            let hit = highlighted_at(&term, &config, end, ModifiersState::CONTROL).unwrap();
            assert_eq!(hit.text(&term).unwrap().as_ref(), expected);
            assert!(
                highlighted_at(
                    &term,
                    &config,
                    end.add(&term, Boundary::Grid, 1),
                    ModifiersState::CONTROL
                )
                .is_none()
            );
        }
    }

    #[test]
    fn quoted_paths_keep_spaces_and_literal_punctuation_in_hover_and_click_targets() {
        for (text, expected) in [
            (
                r#"& "C:\Program Files\Example Tools\probe.exe" pr view"#,
                r"C:\Program Files\Example Tools\probe.exe",
            ),
            ("open 'D:/My Documents/开始 菜单 (1).md' now", "D:/My Documents/开始 菜单 (1).md"),
            ("cat '~/cost$'", "~/cost$"),
            (r#"open "\\server\my share\report.txt" now"#, r"\\server\my share\report.txt"),
        ] {
            let term = mock_term(text);
            let config = UiConfig::default();
            let matches = visible_clickable_matches(&term, &config);
            assert_eq!(matches.len(), 1, "{text}: {matches:?}");
            let start = *matches[0].start();
            let end = *matches[0].end();
            assert_eq!(term.bounds_to_string(start, end), expected);
            for point in [start, end] {
                let hit = highlighted_at(&term, &config, point, ModifiersState::CONTROL).unwrap();
                assert_eq!(hit.text(&term).unwrap().as_ref(), expected);
            }
        }
    }

    #[test]
    fn hint_label_generation() {
        let mut generator = HintLabels::new("0123", 0.5);

        assert_eq!(generator.next(), vec!['0']);
        assert_eq!(generator.next(), vec!['1']);

        assert_eq!(generator.next(), vec!['2', '0']);
        assert_eq!(generator.next(), vec!['2', '1']);
        assert_eq!(generator.next(), vec!['3', '0']);
        assert_eq!(generator.next(), vec!['3', '1']);

        assert_eq!(generator.next(), vec!['2', '2', '0']);
        assert_eq!(generator.next(), vec!['2', '2', '1']);
        assert_eq!(generator.next(), vec!['2', '3', '0']);
        assert_eq!(generator.next(), vec!['2', '3', '1']);
        assert_eq!(generator.next(), vec!['3', '2', '0']);
        assert_eq!(generator.next(), vec!['3', '2', '1']);
        assert_eq!(generator.next(), vec!['3', '3', '0']);
        assert_eq!(generator.next(), vec!['3', '3', '1']);

        assert_eq!(generator.next(), vec!['2', '2', '2', '0']);
        assert_eq!(generator.next(), vec!['2', '2', '2', '1']);
        assert_eq!(generator.next(), vec!['2', '2', '3', '0']);
        assert_eq!(generator.next(), vec!['2', '2', '3', '1']);
        assert_eq!(generator.next(), vec!['2', '3', '2', '0']);
        assert_eq!(generator.next(), vec!['2', '3', '2', '1']);
        assert_eq!(generator.next(), vec!['2', '3', '3', '0']);
        assert_eq!(generator.next(), vec!['2', '3', '3', '1']);
        assert_eq!(generator.next(), vec!['3', '2', '2', '0']);
        assert_eq!(generator.next(), vec!['3', '2', '2', '1']);
        assert_eq!(generator.next(), vec!['3', '2', '3', '0']);
        assert_eq!(generator.next(), vec!['3', '2', '3', '1']);
        assert_eq!(generator.next(), vec!['3', '3', '2', '0']);
        assert_eq!(generator.next(), vec!['3', '3', '2', '1']);
        assert_eq!(generator.next(), vec!['3', '3', '3', '0']);
        assert_eq!(generator.next(), vec!['3', '3', '3', '1']);
    }

    #[test]
    fn closed_bracket_does_not_result_in_infinite_iterator() {
        let term = mock_term(" ) ");

        let mut search = RegexSearch::new("[^/ ]").unwrap();

        let count = HintPostProcessor::new(
            &term,
            &mut search,
            Point::new(Line(0), Column(1))..=Point::new(Line(0), Column(1)),
        )
        .take(1)
        .count();

        assert_eq!(count, 0);
    }

    #[test]
    fn collect_unique_hyperlinks() {
        let mut term = mock_term("000\r\n111");
        term.goto(0, 0);

        let hyperlink_foo = Hyperlink::new(Some("1"), String::from("foo"));
        let hyperlink_bar = Hyperlink::new(Some("2"), String::from("bar"));

        // Create 2 hyperlinks on the first line.
        term.set_hyperlink(Some(hyperlink_foo.clone().into()));
        term.input('b');
        term.input('a');
        term.set_hyperlink(Some(hyperlink_bar.clone().into()));
        term.input('r');
        term.set_hyperlink(Some(hyperlink_foo.clone().into()));
        term.goto(1, 0);

        // Ditto for the second line.
        term.set_hyperlink(Some(hyperlink_foo.into()));
        term.input('b');
        term.input('a');
        term.set_hyperlink(Some(hyperlink_bar.into()));
        term.input('r');
        term.set_hyperlink(None);

        let mut unique_hyperlinks = visible_unique_hyperlinks_iter(&term);
        assert_eq!(
            Some(Match::new(Point::new(Line(0), Column(0)), Point::new(Line(0), Column(1)))),
            unique_hyperlinks.next()
        );
        assert_eq!(
            Some(Match::new(Point::new(Line(0), Column(2)), Point::new(Line(0), Column(2)))),
            unique_hyperlinks.next()
        );
        assert_eq!(None, unique_hyperlinks.next());
    }

    #[test]
    fn visible_hyperlinks_keep_repeated_targets() {
        let mut term = mock_term("000\r\n111");
        let hyperlink = Hyperlink::new(Some("same"), String::from("file:///same"));

        term.goto(0, 0);
        term.set_hyperlink(Some(hyperlink.clone().into()));
        term.input('a');
        term.input('b');
        term.set_hyperlink(None);
        term.goto(1, 0);
        term.set_hyperlink(Some(hyperlink.into()));
        term.input('c');
        term.input('d');
        term.set_hyperlink(None);

        let matches = visible_hyperlinks_iter(&term).collect::<Vec<_>>();
        assert_eq!(
            matches,
            vec![
                Point::new(Line(0), Column(0))..=Point::new(Line(0), Column(1)),
                Point::new(Line(1), Column(0))..=Point::new(Line(1), Column(1)),
            ]
        );
    }

    #[test]
    fn overlapping_clickable_ranges_are_merged() {
        let matches = vec![
            Point::new(Line(0), Column(2))..=Point::new(Line(0), Column(6)),
            Point::new(Line(0), Column(0))..=Point::new(Line(0), Column(3)),
            Point::new(Line(1), Column(0))..=Point::new(Line(1), Column(2)),
        ];

        assert_eq!(
            merge_overlapping_matches(matches),
            vec![
                Point::new(Line(0), Column(0))..=Point::new(Line(0), Column(6)),
                Point::new(Line(1), Column(0))..=Point::new(Line(1), Column(2)),
            ]
        );
    }

    #[test]
    fn visible_regex_match_covers_entire_viewport() {
        let content = "I'm a match!\r\n".repeat(4096);
        // The Term returned from this call will have a viewport starting at 0 and ending at 4096.
        // That's good enough for this test, since it only cares about visible content.
        let term = mock_term(&content);
        let mut regex = RegexSearch::new("match!").unwrap();

        // The iterator should match everything in the viewport.
        assert_eq!(visible_regex_match_iter(&term, &mut regex).count(), 4096);
    }

    #[test]
    fn osc8_c1_corrupted_and_hardwrapped_local_links_recover_distinct_targets() {
        use pebrel_terminal::event::VoidListener;
        use pebrel_terminal::term::{Config, test::TermSize};
        use pebrel_terminal::vte::ansi::{Processor, StdSyncHandler};

        let mut term = Term::new(Config::default(), &TermSize::new(120, 6), VoidListener);
        let stream = concat!(
            "• \x1b]8;;file:///D:/workspace/demo/output/03_示例清单现\u{FFFD}\x1b\\",
            "条目_42行_测试样本_v2.xlsx.cache/output/03_示例清单现有条目_42行_测试样本_v2.xlsx",
            "\x1b]8;;\x1b\\ (及 \r\n",
            "  \x1b]8;;file:///D:/workspace/demo/output/03_示例清单现\u{FFFD}\x1b\\",
            "条目_42行_测试样本.xlsx.cache/output/03_示例清单现有条目_42行_测试样本.xlsx",
            "\x1b]8;;\x1b\\，已核验\r\n",
            "  \x1b]8;;file:///D:/workspace/demo/output/示例报表_\u{FFFD}\u{FFFD}终汇总结果_2026.xlsx\x1b\\",
            "示例报表_最\x1b]8;;\x1b\\   \r\n",
            "  \x1b]8;;file:///D:/workspace/demo/output/示例报表_\u{FFFD}\u{FFFD}终汇总结果_2026.xlsx\x1b\\",
            "终汇总结果_2026.xlsx\x1b]8;;\x1b\\"
        );
        Processor::<StdSyncHandler>::default().advance(&mut term, stream.as_bytes());
        let config = UiConfig::default();

        let raw_trunc = "file:///D:/workspace/demo/output/03_示例清单现\u{FFFD}";
        let raw_pkg =
            "file:///D:/workspace/demo/output/示例报表_\u{FFFD}\u{FFFD}终汇总结果_2026.xlsx";
        let v2 = "file:///D:/workspace/demo/output/03_示例清单现有条目_42行_测试样本_v2.xlsx";
        let v1 = "file:///D:/workspace/demo/output/03_示例清单现有条目_42行_测试样本.xlsx";
        let pkg = "file:///D:/workspace/demo/output/示例报表_最终汇总结果_2026.xlsx";
        for (line, col, raw_expected, repaired_expected) in [
            (0, 4, raw_trunc, v2),
            (1, 4, raw_trunc, v1),
            (2, 3, raw_pkg, pkg),
            (3, 3, raw_pkg, pkg),
        ] {
            let hit = highlighted_at(
                &term,
                &config,
                Point::new(Line(line), Column(col)),
                ModifiersState::CONTROL,
            )
            .unwrap();
            assert_eq!(hit.text(&term).as_deref(), Some(raw_expected));
            assert_eq!(hit.effective_hyperlink_uri(), Some(repaired_expected));
            assert_eq!(hit.repaired_hyperlink_uri(&term).as_deref(), Some(repaired_expected));
        }
    }

    #[test]
    fn osc8_explicit_ids_preserve_boundaries_while_matching_id_hardwrap_recovers() {
        use crate::file_uri::{LinkTargetKind, classify_osc8_link_target_with_cwd};
        use pebrel_terminal::event::VoidListener;
        use pebrel_terminal::term::{Config, test::TermSize};
        use pebrel_terminal::vte::ansi::{Processor, StdSyncHandler};

        let dir = tempfile::tempdir().unwrap();
        let target_you = dir.path().join("report有.txt");
        let target_zui = dir.path().join("report最.txt");
        std::fs::write(&target_you, b"you").unwrap();
        std::fs::write(&target_zui, b"zui").unwrap();
        let missing = dir.path().join("report\u{FFFD}.txt");
        let base =
            dir.path().to_string_lossy().replace('\\', "/").trim_start_matches('/').to_owned();
        let raw_uri = format!("file:/{base}/report\u{FFFD}.txt");
        let repaired_you = format!("file:/{base}/report有.txt");
        let config = UiConfig::default();

        // 1. Distinct explicit OSC 8 IDs (`first` vs `second`, or explicit vs omitted) must
        //    keep their boundary and stay `LocalMissing(report\u{FFFD}.txt)`.
        for (first_params, second_params) in [
            ("id=first", "id=second"),
            ("id=first", ""),
            ("", "id=second"),
            ("id=0_nebula", "id=1_nebula"),
        ] {
            let mut term = Term::new(Config::default(), &TermSize::new(80, 4), VoidListener);
            let stream = format!(
                "\x1b]8;{first_params};{raw_uri}\x1b\\report\x1b]8;;\x1b\\\r\n  \
                 \x1b]8;{second_params};{raw_uri}\x1b\\有.txt\x1b]8;;\x1b\\"
            );
            Processor::<StdSyncHandler>::default().advance(&mut term, stream.as_bytes());

            for (line, col) in [(0, 1), (1, 2)] {
                let hit = highlighted_at(
                    &term,
                    &config,
                    Point::new(Line(line), Column(col)),
                    ModifiersState::CONTROL,
                )
                .unwrap();
                let raw = hit.text(&term).unwrap();
                let repaired = hit.repaired_hyperlink_uri(&term);
                assert_eq!(raw.as_ref(), raw_uri);
                assert_eq!(hit.effective_hyperlink_uri(), Some(raw_uri.as_str()));
                assert!(
                    repaired.is_none(),
                    "unexpected merge for ({first_params}, {second_params})"
                );
                assert_eq!(
                    classify_osc8_link_target_with_cwd(&raw, repaired.as_deref(), Some(dir.path())),
                    LinkTargetKind::LocalMissing(missing.clone())
                );
            }
        }

        // 2. Same explicit OSC 8 ID (`id=same`) hard-wrapped across lines still recovers
        //    `LocalExisting(report有.txt)` even when sibling `report最.txt` exists.
        let mut same_term = Term::new(Config::default(), &TermSize::new(80, 4), VoidListener);
        let same_stream = format!(
            "\x1b]8;id=same;{raw_uri}\x1b\\report\x1b]8;;\x1b\\\r\n  \
             \x1b]8;id=same;{raw_uri}\x1b\\有.txt\x1b]8;;\x1b\\"
        );
        Processor::<StdSyncHandler>::default().advance(&mut same_term, same_stream.as_bytes());
        for (line, col) in [(0, 1), (1, 2)] {
            let hit = highlighted_at(
                &same_term,
                &config,
                Point::new(Line(line), Column(col)),
                ModifiersState::CONTROL,
            )
            .unwrap();
            let raw = hit.text(&same_term).unwrap();
            let repaired = hit.repaired_hyperlink_uri(&same_term);
            assert_eq!(raw.as_ref(), raw_uri);
            assert_eq!(hit.effective_hyperlink_uri(), Some(repaired_you.as_str()));
            assert_eq!(repaired.as_deref(), Some(repaired_you.as_str()));
            assert_eq!(
                classify_osc8_link_target_with_cwd(&raw, repaired.as_deref(), Some(dir.path())),
                LinkTargetKind::LocalExisting(target_you.clone())
            );
        }
    }
}
