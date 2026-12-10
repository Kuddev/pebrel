//! Git Diff detail state and presentation for the workspace VCS drawer.

use super::*;
use crate::display::side_panel::{GitDiffError, GitDiffSelection, GitDiffSource};
use crate::native_result_model::diff::Patch;
use gpui_component::text::{TextView, TextViewState, TextViewStyle};
use std::sync::Arc;

struct DiffDocument {
    raw: Arc<str>,
    patch: Option<Arc<Patch>>,
    text: Entity<TextViewState>,
}

enum DiffStatus {
    Hidden,
    Loading,
    Ready(Arc<DiffDocument>),
    Empty,
    Error(GitDiffError),
}

pub(in crate::gpui_shell::workspace) struct DiffState {
    selection: Option<GitDiffSelection>,
    status: DiffStatus,
    generation: u64,
    task: Option<gpui::Task<()>>,
    scroll: gpui::ScrollHandle,
}

impl Default for DiffState {
    fn default() -> Self {
        Self {
            selection: None,
            status: DiffStatus::Hidden,
            generation: 0,
            task: None,
            scroll: gpui::ScrollHandle::new(),
        }
    }
}

impl DiffState {
    pub(super) fn is_open(&self) -> bool {
        self.selection.is_some()
    }

    pub(super) fn location_matches(
        &self,
        location: Option<&crate::display::side_panel::GitLocation>,
    ) -> bool {
        self.selection
            .as_ref()
            .map(|selection| Some(&selection.location) == location)
            .unwrap_or(true)
    }

    pub(super) fn close(&mut self) {
        self.generation = self.generation.wrapping_add(1);
        self.selection = None;
        self.status = DiffStatus::Hidden;
        self.task = None;
    }

    pub(super) fn open(
        &mut self,
        selection: GitDiffSelection,
        window: &mut Window,
        cx: &mut Context<NebulaWorkspace>,
    ) {
        self.generation = self.generation.wrapping_add(1);
        let generation = self.generation;
        let request = selection.clone();
        self.selection = Some(selection);
        self.status = DiffStatus::Loading;
        self.task = None;
        self.scroll = gpui::ScrollHandle::new();
        let query_request = request.clone();
        let task = cx.spawn(async move |this, cx| {
            let result = cx
                .background_spawn(async move {
                    let raw = crate::display::side_panel::query(&query_request)?;
                    let patch = if raw.trim().is_empty() {
                        None
                    } else {
                        Patch::parse(&raw, false).ok().map(Arc::new)
                    };
                    Ok::<_, GitDiffError>((raw, patch))
                })
                .await;
            let _ = this.update(cx, |workspace, cx| {
                let current = workspace.vcs_list.diff.selection.as_ref();
                if workspace.vcs_list.diff.generation != generation || current != Some(&request) {
                    return;
                }
                workspace.vcs_list.diff.task = None;
                match result {
                    Ok((raw, _)) if raw.trim().is_empty() => {
                        workspace.vcs_list.diff.status = DiffStatus::Empty;
                    },
                    Ok((raw, patch)) => {
                        let text = fenced_diff(&raw);
                        let text = cx.new(|cx| TextViewState::markdown(&text, cx));
                        workspace.vcs_list.diff.status =
                            DiffStatus::Ready(Arc::new(DiffDocument {
                                raw: raw.into(),
                                patch,
                                text,
                            }));
                    },
                    Err(error) => workspace.vcs_list.diff.status = DiffStatus::Error(error),
                }
                cx.notify();
            });
        });
        self.task = Some(task);
        window.defer(cx, |window, cx| {
            window.focus(&cx.focus_handle(), cx);
        });
    }

    pub(super) fn selection(&self) -> Option<&GitDiffSelection> {
        self.selection.as_ref()
    }

    pub(super) fn refresh(&mut self, window: &mut Window, cx: &mut Context<NebulaWorkspace>) {
        let Some(selection) = self.selection.clone() else { return };
        self.open(selection, window, cx);
    }

    pub(super) fn render(
        &mut self,
        window: &mut Window,
        cx: &mut Context<NebulaWorkspace>,
    ) -> gpui::AnyElement {
        let language = crate::gpui_shell::config::ui_language(cx);
        let theme = cx.theme();
        let Some(selection) = self.selection.clone() else {
            return div().into_any_element();
        };
        let source_label = match selection.source {
            GitDiffSource::Staged => language.text(Message::VcsDiffStaged),
            GitDiffSource::Unstaged => language.text(Message::VcsDiffUnstaged),
            GitDiffSource::Untracked => language.text(Message::VcsDiffUntracked),
        };
        let path = selection.path.clone();
        let refresh_enabled = !matches!(self.status, DiffStatus::Loading);
        let mut root = v_flex().h_full().w_full().min_w_0().min_h_0().gap_2();
        root = root.child(
            h_flex()
                .h(px(34.0))
                .flex_shrink_0()
                .gap_1()
                .items_center()
                .child(
                    Button::new("vcs-diff-back")
                        .icon(IconName::ArrowLeft)
                        .ghost()
                        .small()
                        .tooltip(language.text(Message::VcsDiffBack))
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.vcs_list.diff.close();
                            cx.notify();
                        })),
                )
                .child(
                    v_flex()
                        .flex_1()
                        .min_w_0()
                        .gap_1()
                        .child(div().truncate().text_sm().child(path))
                        .child(
                            div()
                                .truncate()
                                .text_xs()
                                .text_color(theme.muted_foreground)
                                .child(source_label),
                        ),
                )
                .child(
                    Button::new("vcs-diff-refresh")
                        .icon(IconName::Redo2)
                        .ghost()
                        .small()
                        .disabled(!refresh_enabled)
                        .tooltip(language.text(Message::VcsDiffRefresh))
                        .on_click(cx.listener(|this, _, window, cx| {
                            this.vcs_list.diff.refresh(window, cx);
                        })),
                ),
        );
        let body = match &self.status {
            DiffStatus::Hidden => div().into_any_element(),
            DiffStatus::Loading => v_flex()
                .flex_1()
                .items_center()
                .justify_center()
                .gap_2()
                .child(Spinner::new().small())
                .child(
                    div()
                        .text_sm()
                        .text_color(theme.muted_foreground)
                        .child(language.text(Message::VcsDiffLoading)),
                )
                .into_any_element(),
            DiffStatus::Empty => v_flex()
                .flex_1()
                .items_center()
                .justify_center()
                .child(
                    div()
                        .text_sm()
                        .text_color(theme.muted_foreground)
                        .child(language.text(Message::VcsDiffEmpty)),
                )
                .into_any_element(),
            DiffStatus::Error(error) => {
                let detail =
                    language.format(Message::VcsDiffFailed, &[("error", &error.to_string())]);
                v_flex()
                    .flex_1()
                    .items_center()
                    .justify_center()
                    .gap_2()
                    .child(div().max_w(px(280.0)).text_sm().text_color(theme.danger).child(detail))
                    .child(
                        Button::new("vcs-diff-retry")
                            .label(language.text(Message::VcsDiffRetry))
                            .small()
                            .on_click(cx.listener(|this, _, window, cx| {
                                this.vcs_list.diff.refresh(window, cx);
                            })),
                    )
                    .into_any_element()
            },
            DiffStatus::Ready(document) => render_document(document, &self.scroll, window, cx),
        };
        root.child(body).into_any_element()
    }
}

fn render_document(
    document: &DiffDocument,
    scroll: &gpui::ScrollHandle,
    _window: &mut Window,
    cx: &mut Context<NebulaWorkspace>,
) -> gpui::AnyElement {
    let theme = cx.theme();
    let summary = document.patch.as_ref().map(|patch| {
        h_flex()
            .flex_shrink_0()
            .gap_2()
            .px_1()
            .text_xs()
            .text_color(theme.muted_foreground)
            .children(patch.files.iter().map(|file| {
                h_flex()
                    .gap_1()
                    .child(div().truncate().max_w(px(190.0)).child(file.path.clone()))
                    .child(div().text_color(theme.success).child(format!("+{}", file.added)))
                    .child(div().text_color(theme.danger).child(format!("−{}", file.deleted)))
            }))
    });
    let code_style = {
        let mut surface = div().rounded(px(7.0));
        let mut style = surface.style().clone();
        style.overflow.x = Some(gpui::Overflow::Scroll);
        style.background =
            Some(theme.background.darken(if theme.is_dark() { 0.18 } else { 0.035 }).into());
        style
    };
    v_flex()
        .flex_1()
        .min_h_0()
        .min_w_0()
        .gap_1()
        .when_some(summary, |view, summary| view.child(summary))
        .child(
            div()
                .id("vcs-diff-scroll")
                .flex_1()
                .min_h_0()
                .min_w_0()
                .overflow_y_scroll()
                .track_scroll(scroll)
                .child(
                    TextView::new(&document.text)
                        .w_full()
                        .min_w_0()
                        .selectable(true)
                        .scrollable(false)
                        .style(TextViewStyle {
                            code_block: code_style,
                            highlight_theme: theme.highlight_theme.clone(),
                            is_dark: theme.is_dark(),
                            paragraph_gap: gpui::rems(0.0),
                            ..Default::default()
                        }),
                ),
        )
        .into_any_element()
}

fn fenced_diff(source: &str) -> String {
    let fence =
        "~".repeat(source.split(|ch| ch != '~').map(str::len).max().unwrap_or(0).max(2) + 1);
    format!("{fence}diff\n{source}\n{fence}\n")
}
