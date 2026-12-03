//! Selectable source rows share the terminal viewport and the original output bytes.
use super::*;
use std::collections::BTreeMap;

#[derive(Default)]
pub(super) struct RawRows {
    stderr: bool,
    // Surface chunks only append. A changed end offset invalidates the growing last row.
    rows: BTreeMap<usize, (usize, Entity<TextViewState>)>,
}

impl NativeResult {
    pub(super) fn raw_element(&mut self, cx: &mut Context<'_, Self>) -> AnyElement {
        let raw = if self.raw_stderr { &self.stderr } else { &self.raw };
        let body = div().debug_selector(|| "native-result-raw-content".into()).relative().w_full();
        if self.raw_rows.stderr != self.raw_stderr {
            self.raw_rows.rows.clear();
            self.raw_rows.stderr = self.raw_stderr;
        }
        if raw.text.is_empty() && self.status != Status::Evicted {
            let language = crate::gpui_shell::config::ui_language(cx);
            let message = if self.status == Status::Receiving {
                Message::NativeResultReceiving
            } else {
                Message::NativeResultNoOutput
            };
            return body
                .min_h(self.row_height.max(px(tools::TOOLBAR_HEIGHT)))
                .px_2()
                .flex()
                .items_center()
                .text_color(cx.theme().muted_foreground)
                .child(language.text(message))
                .into_any_element();
        }

        let first = (self.visible_top / self.row_height.as_f32()).floor() as usize;
        let last = ((self.visible_top + self.visible_height) / self.row_height.as_f32()).ceil()
            as usize
            + 2;
        let visible = first.saturating_sub(2)..last.min(raw.lines.len());
        self.raw_rows
            .rows
            .retain(|index, (end, _)| visible.contains(index) && raw.lines[*index].end == *end);
        let mut body = body.h(self.row_height * raw.lines.len() as f32);
        for index in visible {
            let range = raw.lines[index].clone();
            let (_, text) = self.raw_rows.rows.entry(index).or_insert_with(|| {
                let escaped = html_escape::encode_text(&raw.text[range.clone()]);
                let html = format!("<pre>{escaped}</pre>");
                (range.end, cx.new(|cx| TextViewState::html(&html, cx)))
            });
            body =
                body.child(
                    div()
                        .absolute()
                        .top(self.row_height * index as f32)
                        .left_0()
                        .right_0()
                        .h(self.row_height)
                        .px_2()
                        .font_family(self.font_family.clone())
                        .whitespace_nowrap()
                        .child(TextView::new(text).selectable(true).scrollable(false).style(
                            TextViewStyle { paragraph_gap: rems(0.0), ..Default::default() },
                        )),
                );
        }
        body.into_any_element()
    }

    pub(super) fn selected_raw_fragment(
        &self,
        window: &mut Window,
        cx: &mut gpui::App,
    ) -> Option<String> {
        if !self.raw_mode || self.raw_rows.stderr != self.raw_stderr {
            return None;
        }
        let fragments = self.raw_rows.rows.iter().filter_map(|(&index, (_, view))| {
            let text = view.read(cx).selected_text();
            let text = text.trim_end_matches('\n');
            (!text.is_empty()).then(|| (index, text.to_owned()))
        });
        let selected = selected_source(self.selected_raw(), fragments)?;
        // A drag may also cover another selectable component in the window.
        selected
            .split_whitespace()
            .eq(window.selected_text(cx).split_whitespace())
            .then_some(selected)
    }
}

fn selected_source(
    raw: &model::RawText,
    mut fragments: impl Iterator<Item = (usize, String)>,
) -> Option<String> {
    let (first, start) = fragments.next()?;
    let last = fragments.last();
    if let Some((last, end)) = last {
        let head = &raw.lines[first];
        let tail = &raw.lines[last];
        // Keep the actual separators, blank rows and indentation between the endpoints.
        if !raw.text[head.clone()].ends_with(&start) || !raw.text[tail.clone()].starts_with(&end) {
            return None;
        }
        Some(raw.text[head.end - start.len()..tail.start + end.len()].to_owned())
    } else {
        Some(start)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn source_copy_preserves_streamed_crlf_and_blank_rows() {
        let mut raw = model::RawText::default();
        raw.append("first  value \r");
        raw.append("\n\r\n  <广东>\tend");
        assert_eq!(
            selected_source(&raw, [(0, "value ".into()), (2, "  <广东>".into())].into_iter()),
            Some("value \r\n\r\n  <广东>".into())
        );
        assert_eq!(selected_source(&raw, [(0, "  ".into())].into_iter()), Some("  ".into()));
    }
}
