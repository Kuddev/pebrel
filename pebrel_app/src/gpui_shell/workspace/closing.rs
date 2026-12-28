use super::*;
use crate::i18n::Message;

const CLOSE_DIALOG_WIDTH: f32 = 400.0;
const CLOSE_DIALOG_PAD_X: f32 = 22.0;
const CLOSE_DIALOG_PAD_TOP: f32 = 20.0;
const CLOSE_DIALOG_PAD_BOTTOM: f32 = 18.0;
const CLOSE_DIALOG_BASE_HEIGHT: f32 = 118.0;
const CLOSE_DIALOG_BODY_FONT_SIZE: f32 = 13.0;
const CLOSE_DIALOG_BODY_LINE_HEIGHT: f32 = 20.0;

struct BusyCloseDialogCopy<'a> {
    title: &'static str,
    title_selector: &'static str,
    body: SharedString,
    process: &'a str,
    cancel: &'static str,
    cancel_selector: &'static str,
    confirm: &'static str,
    confirm_selector: &'static str,
}

fn close_dialog_body_height(body: SharedString, width: f32, window: &Window) -> f32 {
    let available_width = (width - CLOSE_DIALOG_PAD_X * 2.0).max(1.0);
    let text_style = window.text_style();
    window
        .text_system()
        .shape_text(
            body.clone(),
            px(CLOSE_DIALOG_BODY_FONT_SIZE),
            &[text_style.to_run(body.len())],
            Some(px(available_width)),
            None,
        )
        .map(|lines| {
            lines
                .iter()
                .map(|line| f32::from(line.size(px(CLOSE_DIALOG_BODY_LINE_HEIGHT)).height))
                .sum::<f32>()
                .max(CLOSE_DIALOG_BODY_LINE_HEIGHT)
        })
        .unwrap_or_else(|_| body.lines().count().max(1) as f32 * CLOSE_DIALOG_BODY_LINE_HEIGHT)
}

fn busy_close_dialog(
    dialog: Dialog,
    window: &Window,
    cx: &App,
    copy: BusyCloseDialogCopy<'_>,
) -> Dialog {
    use gpui_component::dialog::{CancelDialog, ConfirmDialog};

    let theme = cx.theme();
    let viewport = window.viewport_size();
    let width = CLOSE_DIALOG_WIDTH.min((f32::from(viewport.width) - 32.0).max(260.0));
    let estimated_height =
        CLOSE_DIALOG_BASE_HEIGHT + close_dialog_body_height(copy.body.clone(), width, window);
    let margin_top = ((f32::from(viewport.height) - estimated_height) * 0.5).max(16.0);
    let process_range = (!copy.process.is_empty())
        .then(|| copy.body.find(copy.process).map(|start| start..start + copy.process.len()))
        .flatten();
    let emphasis = gpui::HighlightStyle {
        color: Some(theme.popover_foreground),
        font_weight: Some(gpui::FontWeight::SEMIBOLD),
        ..Default::default()
    };
    let title_selector = copy.title_selector;
    let cancel_selector = copy.cancel_selector;
    let confirm_selector = copy.confirm_selector;
    let body = copy.body;
    let muted = theme.muted_foreground;

    dialog
        .width(px(width))
        .margin_top(px(margin_top))
        .px(px(CLOSE_DIALOG_PAD_X))
        .pt(px(CLOSE_DIALOG_PAD_TOP))
        .pb(px(CLOSE_DIALOG_PAD_BOTTOM))
        .rounded(px(12.0))
        .border_1()
        .border_color(theme.border)
        .bg(theme.popover)
        .close_button(false)
        .overlay_closable(true)
        .title(
            div()
                .debug_selector(move || title_selector.into())
                .text_size(px(15.0))
                .font_semibold()
                .line_height(relative(1.3))
                .text_color(theme.popover_foreground)
                .child(copy.title),
        )
        .content(move |content, _, _| {
            content.child(
                div()
                    .text_size(px(CLOSE_DIALOG_BODY_FONT_SIZE))
                    .line_height(relative(1.55))
                    .text_color(muted)
                    .child(
                        gpui::StyledText::new(body.clone())
                            .with_highlights(process_range.clone().map(|range| (range, emphasis))),
                    ),
            )
        })
        .footer(
            DialogFooter::new()
                .w_full()
                .gap(px(10.0))
                .child(
                    Button::new(cancel_selector)
                        .debug_selector(move || cancel_selector.into())
                        .aria_label(copy.cancel)
                        .flex_1()
                        .min_w_0()
                        .h(px(34.0))
                        .rounded(px(8.0))
                        .border_1()
                        .border_color(theme.border)
                        .cursor_pointer()
                        .with_variant(ButtonVariant::Secondary)
                        .child(
                            h_flex()
                                .items_center()
                                .justify_center()
                                .gap(px(6.0))
                                .text_size(px(13.0))
                                .font_medium()
                                .line_height(relative(1.0))
                                .child(copy.cancel)
                                .child(crate::gpui_shell::prelude::dialog_keycap("Esc", None)),
                        )
                        .on_click(|_, window, cx| {
                            window.dispatch_action(Box::new(CancelDialog), cx);
                        }),
                )
                .child(
                    Button::new(confirm_selector)
                        .debug_selector(move || confirm_selector.into())
                        .aria_label(copy.confirm)
                        .flex_1()
                        .min_w_0()
                        .h(px(34.0))
                        .rounded(px(8.0))
                        .cursor_pointer()
                        .with_variant(ButtonVariant::Danger)
                        .child(
                            h_flex()
                                .items_center()
                                .justify_center()
                                .gap(px(6.0))
                                .text_size(px(13.0))
                                .font_medium()
                                .line_height(relative(1.0))
                                .child(copy.confirm)
                                .child(crate::gpui_shell::prelude::dialog_keycap(
                                    "↵",
                                    Some(ButtonVariant::Danger),
                                )),
                        )
                        .on_click(|_, window, cx| {
                            window.dispatch_action(Box::new(ConfirmDialog), cx);
                        }),
                ),
        )
        .button_props(
            DialogButtonProps::default()
                .ok_text(copy.confirm)
                .ok_variant(ButtonVariant::Danger)
                .cancel_text(copy.cancel)
                .show_cancel(true),
        )
}

fn tab_terminals(tab: &WorkspaceTab) -> impl Iterator<Item = &Entity<TerminalView>> {
    let panes = match tab {
        WorkspaceTab::Terminal { panes, .. } => panes.as_slice(),
        _ => &[],
    };
    panes.iter().map(|pane| &pane.view)
}

/// A stable tab or window ID does not imply the same sessions are still inside.
/// Do not keep a departed terminal alive just because its dialog is still open.
struct CloseTargets {
    terminals: std::collections::HashSet<gpui::EntityId>,
    drafts: HashMap<gpui::EntityId, SharedString>,
}

impl CloseTargets {
    fn capture(tabs: &[WorkspaceTab], cx: &App) -> Self {
        let terminals = tabs.iter().flat_map(tab_terminals).map(Entity::entity_id).collect();
        let drafts = tabs
            .iter()
            .filter_map(|tab| {
                let file = tab.file_editor(cx)?;
                let view = file.read(cx);
                view.is_dirty().then(|| (file.entity_id(), view.draft(cx)))
            })
            .collect();
        Self { terminals, drafts }
    }

    fn covers_terminals(&self, tabs: &[WorkspaceTab]) -> bool {
        tabs.iter().flat_map(tab_terminals).all(|view| self.terminals.contains(&view.entity_id()))
    }

    fn covers_drafts(&self, tabs: &[WorkspaceTab], cx: &App) -> bool {
        tabs.iter().filter_map(|tab| tab.file_editor(cx)).all(|file| {
            let view = file.read(cx);
            !view.is_saving()
                && (!view.is_dirty() || self.drafts.get(&file.entity_id()) == Some(&view.draft(cx)))
        })
    }
}

impl NebulaWorkspace {
    pub(super) fn request_close_pane(
        &mut self,
        tab_ix: usize,
        pane_id: u64,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(process) = self.busy_process_in_tab(tab_ix, Some(pane_id), cx) else {
            self.close_pane(tab_ix, pane_id, window, cx);
            return;
        };
        if window.has_active_dialog(cx) {
            return;
        }
        let language = crate::gpui_shell::config::ui_language(cx);
        let body: SharedString =
            language.format(Message::WorkspaceCloseRunningProcess, &[("process", &process)]).into();
        let workspace = cx.entity().downgrade();
        window.open_dialog(cx, move |dialog, window, cx| {
            let workspace = workspace.clone();
            busy_close_dialog(
                dialog,
                window,
                cx,
                BusyCloseDialogCopy {
                    title: language.text(Message::WorkspaceClosePaneTitle),
                    title_selector: "confirm-dialog-title",
                    body: body.clone(),
                    process: &process,
                    cancel: language.text(Message::CommonCancel),
                    cancel_selector: "confirm-dialog-cancel",
                    confirm: language.text(Message::CommonClose),
                    confirm_selector: "confirm-dialog-ok",
                },
            )
            .on_ok(move |_, window, cx| {
                let _ = workspace.update(cx, |workspace, cx| {
                    if let Some(current) = workspace.tab_of_pane(pane_id) {
                        workspace.close_pane(current, pane_id, window, cx);
                    }
                });
                true
            })
        });
    }

    pub(super) fn request_close_tab(
        &mut self,
        tab_ix: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(process) = self.busy_process_in_tab(tab_ix, None, cx) else {
            self.close_tab(tab_ix, window, cx);
            return;
        };
        if window.has_active_dialog(cx) {
            return;
        }
        let tab_id = self.tab_meta[tab_ix].runtime_id.clone();
        let targets = Rc::new(CloseTargets::capture(std::slice::from_ref(&self.tabs[tab_ix]), cx));
        let language = crate::gpui_shell::config::ui_language(cx);
        let body: SharedString =
            language.format(Message::WorkspaceCloseRunningProcess, &[("process", &process)]).into();
        let workspace = cx.entity().downgrade();
        window.open_dialog(cx, move |dialog, window, cx| {
            let workspace = workspace.clone();
            let tab_id = tab_id.clone();
            let targets = targets.clone();
            busy_close_dialog(
                dialog,
                window,
                cx,
                BusyCloseDialogCopy {
                    title: language.text(Message::WorkspaceCloseTabTitle),
                    title_selector: "confirm-dialog-title",
                    body: body.clone(),
                    process: &process,
                    cancel: language.text(Message::CommonCancel),
                    cancel_selector: "confirm-dialog-cancel",
                    confirm: language.text(Message::CommonClose),
                    confirm_selector: "confirm-dialog-ok",
                },
            )
            .on_ok(move |_, window, cx| {
                let _ = workspace.update(cx, |workspace, cx| {
                    if let Ok(current) = workspace.runtime_tab_index(&tab_id.0)
                        && matches!(
                            workspace.tabs.get(current),
                            Some(WorkspaceTab::Terminal { .. })
                        )
                        && targets.covers_terminals(std::slice::from_ref(&workspace.tabs[current]))
                    {
                        workspace.close_tab(current, window, cx);
                    }
                });
                true
            })
        });
    }

    /// GPUI 的 should-close 回调必须同步返回：无繁忙进程时直接允许系统关闭；
    /// 有繁忙进程时先返回 false，再由对话框确认回调显式移除窗口。
    pub(super) fn should_close_window(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        self.theme_transition.clear(window);
        windowing::quick_terminal_bounds_changed(self.runtime_window_id, window, cx);
        if self.window_close_pending || self.window_close_confirm_open {
            return false;
        }
        let persist_session = self.window_role == windowing::WindowRole::Regular;
        if persist_session && self.keep_session_on_close(window, cx) {
            return false;
        }
        if self.guard_file_window_close(window, cx) {
            return false;
        }
        self.close_window_after_documents(window, cx)
    }

    /// Continue after document save/discard confirmation. A true result lets
    /// the caller remove the window; false means cancellation or an async close.
    pub(super) fn close_window_after_documents(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        if self.window_close_confirm_open || self.window_close_pending {
            return false;
        }
        let persist_session = self.window_role == windowing::WindowRole::Regular;
        let Some(process) = self.busy_process_in_window(cx) else {
            if persist_session {
                self.finish_close_window(Rc::new(CloseTargets::capture(&self.tabs, cx)), cx);
                return false;
            }
            return true;
        };
        self.window_close_confirm_open = true;
        // Bind consent before displaying the warning, not when OK is clicked.
        let targets = Rc::new(CloseTargets::capture(&self.tabs, cx));

        let language = crate::gpui_shell::config::ui_language(cx);
        let body: SharedString = language
            .format(Message::WorkspaceCloseRunningWindowProcess, &[("process", &process)])
            .into();
        let confirm_workspace = cx.entity().downgrade();
        let close_workspace = confirm_workspace.clone();
        window.open_dialog(cx, move |dialog, window, cx| {
            let confirm_workspace = confirm_workspace.clone();
            let close_workspace = close_workspace.clone();
            let targets = targets.clone();
            busy_close_dialog(
                dialog,
                window,
                cx,
                BusyCloseDialogCopy {
                    title: language.text(Message::WorkspaceCloseWindowTitle),
                    title_selector: "busy-window-title",
                    body: body.clone(),
                    process: &process,
                    cancel: language.text(Message::CommonCancel),
                    cancel_selector: "busy-window-cancel",
                    confirm: language.text(Message::WorkspaceCloseWindowForce),
                    confirm_selector: "busy-window-force",
                },
            )
            .on_ok(move |_, window, cx| {
                let _ = confirm_workspace.update(cx, |workspace, cx| {
                    workspace.window_close_confirm_open = false;
                    if !targets.covers_terminals(&workspace.tabs)
                        || !targets.covers_drafts(&workspace.tabs, cx)
                    {
                        cx.notify();
                        return;
                    }
                    if persist_session {
                        workspace.finish_close_window(targets.clone(), cx);
                    }
                    // `remove_window` 是确认后的最终动作，不会重新触发
                    // should-close，从而避免再次弹出同一确认框。
                    if !persist_session {
                        window.remove_window();
                    }
                });
                true
            })
            .on_close(move |_, _, cx| {
                let _ = close_workspace.update(cx, |workspace, cx| {
                    workspace.window_close_confirm_open = false;
                    cx.notify();
                });
            })
        });
        false
    }

    fn finish_close_window(&mut self, targets: Rc<CloseTargets>, cx: &mut Context<Self>) {
        self.window_close_pending = true;
        let panes = self.prepare_session_save(cx);
        let handle = self.window_handle;
        cx.spawn(async move |this, cx| {
            let ready = wait_for_session_ids(&panes, cx).await;
            if !ready && !confirm_incomplete_session(handle, cx).await {
                let _ = this.update(cx, |workspace, cx| {
                    workspace.window_close_pending = false;
                    cx.notify();
                });
                return;
            }
            let _ = handle.update(cx, |_, window, cx| {
                let _ = this.update(cx, |workspace, cx| {
                    // Recheck the same approval after the session-ID wait.
                    if !targets.covers_terminals(&workspace.tabs) {
                        workspace.window_close_pending = false;
                        cx.notify();
                        return;
                    }
                    if !targets.covers_drafts(&workspace.tabs, cx) {
                        workspace.window_close_pending = false;
                        let language = crate::gpui_shell::config::ui_language(cx);
                        crate::gpui_shell::toast::banner(
                            window,
                            cx,
                            crate::display::ToastKind::Warning,
                            language.text(crate::i18n::Message::UpdateDraftChanged),
                        );
                        cx.notify();
                        return;
                    }
                    if workspace.save_clean_window_session(window, cx).is_err() {
                        workspace.window_close_pending = false;
                        let language = crate::gpui_shell::config::ui_language(cx);
                        crate::gpui_shell::toast::banner(
                            window,
                            cx,
                            crate::display::ToastKind::Warning,
                            language.text(crate::i18n::Message::SessionSaveFailed),
                        );
                        cx.notify();
                        return;
                    }
                    window.remove_window();
                });
            });
        })
        .detach();
    }

    pub(super) fn prepare_session_save(
        &mut self,
        cx: &mut Context<Self>,
    ) -> Vec<Entity<TerminalView>> {
        let panes = self.tabs.iter().flat_map(tab_terminals).cloned().collect::<Vec<_>>();
        for pane in &panes {
            pane.update(cx, |view, cx| view.prepare_ai_session_save(cx));
        }
        panes
    }
}

/// Missing provider metadata must not make closing impossible. Consent covers
/// missing identities only: draft approval and durable-save failures still block.
pub(super) async fn confirm_incomplete_session(
    handle: gpui::AnyWindowHandle,
    cx: &mut gpui::AsyncApp,
) -> bool {
    let prompt = handle.update(cx, |_, window, cx| {
        use crate::i18n::Message;
        let language = crate::gpui_shell::config::ui_language(cx);
        window.activate_window();
        window.prompt(
            gpui::PromptLevel::Warning,
            language.text(Message::SessionExitIncompleteTitle),
            Some(language.text(Message::SessionExitIncompleteBody)),
            &[language.text(Message::EditorCancel), language.text(Message::SessionExitAnyway)],
            cx,
        )
    });
    let Ok(prompt) = prompt else { return false };
    matches!(prompt.await, Ok(1))
}

pub(super) async fn wait_for_session_ids(
    panes: &[Entity<TerminalView>],
    cx: &mut gpui::AsyncApp,
) -> bool {
    let deadline = std::time::Instant::now() + Duration::from_secs(3);
    loop {
        let pending =
            cx.update(|cx| panes.iter().any(|pane| pane.read(cx).ai_session_save_pending()));
        if !pending {
            return true;
        }
        if std::time::Instant::now() >= deadline {
            return false;
        }
        cx.background_executor().timer(Duration::from_millis(25)).await;
    }
}

#[cfg(all(test, feature = "gpui-test-support"))]
mod tests {
    use super::*;
    use gpui::TestAppContext;

    #[gpui::test]
    async fn missing_identity_prompt_supports_cancel_and_explicit_close(cx: &mut TestAppContext) {
        cx.update(|cx| {
            cx.set_global(crate::gpui_shell::config::Settings::load(
                pebrel_settings::ThemeName::Nord,
            ));
        });
        let handle = cx.add_empty_window().update(|window, _| window.window_handle());
        for (message, expected) in [
            (crate::i18n::Message::EditorCancel, false),
            (crate::i18n::Message::SessionExitAnyway, true),
        ] {
            let answer = cx.update(|cx| crate::gpui_shell::config::ui_language(cx).text(message));
            let task =
                cx.spawn(
                    move |mut cx| async move { confirm_incomplete_session(handle, &mut cx).await },
                );
            cx.run_until_parked();
            assert!(cx.has_pending_prompt());
            cx.simulate_prompt_answer(answer);
            assert_eq!(task.await, expected);
            assert_eq!(
                cx.windows(),
                vec![handle],
                "the prompt cannot stop a pane before durable saving"
            );
        }
    }

    #[derive(Default)]
    struct CloseDialogProbe;

    impl Render for CloseDialogProbe {
        fn render(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) -> impl IntoElement {
            div().size_full().children(gpui_component::Root::render_dialog_layer(window, cx))
        }
    }

    #[gpui::test]
    fn busy_close_dialog_keeps_opaque_surface_and_balanced_buttons(cx: &mut TestAppContext) {
        use std::{cell::Cell, rc::Rc};

        cx.update(|cx| {
            gpui_component::init(cx);
            cx.set_reduce_motion(true);
            cx.set_global(crate::gpui_shell::config::Settings::load(
                pebrel_settings::ThemeName::Nord,
            ));
            crate::gpui_shell::theme::apply_chrome_theme(cx);
            let mut transparent_shell = cx.theme().background;
            transparent_shell.a = 0.0;
            gpui_component::Theme::global_mut(cx).tokens.background = transparent_shell.into();
        });
        let (_, cx) = cx.add_window_view(|window, cx| {
            let view = cx.new(|_| CloseDialogProbe);
            gpui_component::Root::new(view, window, cx)
        });
        let confirmed = Rc::new(Cell::new(false));
        let cancelled = Rc::new(Cell::new(false));
        cx.update(|window, cx| {
            let panel = cx.theme().popover;
            assert_eq!(panel.a, 1.0);
            let confirmed = confirmed.clone();
            let cancelled = cancelled.clone();
            window.open_dialog(cx, move |dialog, window, cx| {
                let mut dialog = busy_close_dialog(
                    dialog,
                    window,
                    cx,
                    BusyCloseDialogCopy {
                        title: "Close this tab?",
                        title_selector: "confirm-dialog-title",
                        body: "codex is still running. Closing it will stop it.".into(),
                        process: "codex",
                        cancel: "Cancel",
                        cancel_selector: "confirm-dialog-cancel",
                        confirm: "Close",
                        confirm_selector: "confirm-dialog-ok",
                    },
                );
                assert_eq!(dialog.style().background, Some(panel.into()));
                let confirmed = confirmed.clone();
                let cancelled = cancelled.clone();
                dialog
                    .on_ok(move |_, _, _| {
                        confirmed.set(true);
                        true
                    })
                    .on_cancel(move |_, _, _| {
                        cancelled.set(true);
                        true
                    })
            });
        });
        cx.update(|window, cx| {
            let _ = window.draw(cx);
        });
        let cancel = cx.debug_bounds("confirm-dialog-cancel").expect("cancel bounds");
        let ok = cx.debug_bounds("confirm-dialog-ok").expect("confirm bounds");
        assert!(
            (f32::from(cancel.size.width) - f32::from(ok.size.width)).abs() <= 2.0,
            "close dialog buttons must stay balanced: cancel={cancel:?}, ok={ok:?}"
        );
        cx.simulate_click(cancel.center(), gpui::Modifiers::default());
        assert!(cancelled.get());
        assert!(!confirmed.get());
    }
}
