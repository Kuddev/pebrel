//! Inline rename for entries in the remote SFTP browser.

use super::*;
use gpui::KeyDownEvent;
use gpui_component::input::InputEvent;
use std::ops::Range;

pub(super) struct RemoteRename {
    pub(super) input: Entity<InputState>,
    pub(super) entry: SftpEntry,
    pub(super) old_path: String,
    pub(super) directory: String,
    pub(super) pane: u64,
    pub(super) destination: String,
    pub(super) generation: u64,
    pub(super) pending: bool,
    pub(super) error: Option<String>,
    pub(super) _subscription: Subscription,
}

pub(super) fn initial_selection(name: &str, kind: SftpEntryKind) -> Range<usize> {
    if kind != SftpEntryKind::File {
        return 0..name.len();
    }
    name.rfind('.').filter(|position| *position > 0).map_or(0..name.len(), |position| 0..position)
}

impl NebulaWorkspace {
    pub(crate) fn begin_remote_rename_from_selection(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        if self.remote_browser.rename.is_some() {
            return true;
        }
        if !self
            .remote_browser
            .focus_handle
            .as_ref()
            .is_some_and(|focus| focus.contains_focused(window, cx))
        {
            return false;
        }
        let Some(path) = self.remote_browser.selection.focus().map(str::to_owned) else {
            return true;
        };
        let Some(entry) =
            self.remote_browser.entries.iter().find(|entry| entry.path == path).cloned()
        else {
            return true;
        };
        self.begin_remote_rename(entry, window, cx);
        true
    }

    pub(super) fn begin_remote_rename(
        &mut self,
        entry: SftpEntry,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if entry.is_parent
            || self.remote_browser.rename_working()
            || self.remote_file_operation_busy()
        {
            return;
        }
        let Some(pane) = self.remote_browser.pane else { return };
        let Some(session) = self.remote_browser.browse_sessions.get(&pane) else { return };
        if session.destination() != self.remote_browser.destination {
            return;
        }
        self.remote_browser.context_menu = None;
        self.remote_browser.rename_request_id =
            self.remote_browser.rename_request_id.wrapping_add(1);
        self.remote_browser.rename_task = None;
        let name = entry.name.clone();
        let range = initial_selection(&name, entry.kind);
        let input = cx.new(|cx| {
            let mut input = InputState::new(window, cx)
                .placeholder(workspace_ui_language().text(Message::RemoteRenameHint));
            input.set_value(name, window, cx);
            input.set_selected_range(range, cx);
            input
        });
        let subscription =
            cx.subscribe_in(&input, window, |this, input, event: &InputEvent, window, cx| {
                if this.remote_browser.rename.as_ref().is_none_or(|rename| rename.input != *input) {
                    return;
                }
                match event {
                    InputEvent::PressEnter { .. } => this.commit_remote_rename(window, cx),
                    InputEvent::Blur => {
                        if !this.remote_browser.rename_working() {
                            this.cancel_remote_rename(window, cx);
                        }
                    },
                    InputEvent::Change => {
                        if let Some(rename) = this.remote_browser.rename.as_mut() {
                            rename.error = None;
                        }
                        cx.notify();
                    },
                    _ => {},
                }
            });
        self.remote_browser.rename = Some(RemoteRename {
            input: input.clone(),
            old_path: entry.path.clone(),
            directory: self.remote_browser.path.clone(),
            pane,
            destination: self.remote_browser.destination.clone(),
            generation: self.remote_browser.generation,
            entry,
            pending: false,
            error: None,
            _subscription: subscription,
        });
        input.update(cx, |input, cx| input.focus(window, cx));
        cx.notify();
    }

    pub(super) fn cancel_remote_rename(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.remote_browser.rename_request_id =
            self.remote_browser.rename_request_id.wrapping_add(1);
        self.remote_browser.rename = None;
        self.remote_browser.rename_task = None;
        if let Some(focus) = &self.remote_browser.focus_handle {
            focus.focus(window, cx);
        }
        cx.notify();
    }

    fn remote_rename_target_current(&self, rename: &RemoteRename) -> bool {
        self.remote_browser.pane == Some(rename.pane)
            && self.remote_browser.destination == rename.destination
            && self.remote_browser.path == rename.directory
            && self.remote_browser.generation == rename.generation
    }

    pub(super) fn commit_remote_rename(&mut self, _window: &mut Window, cx: &mut Context<Self>) {
        let Some(rename) = self.remote_browser.rename.as_ref() else { return };
        if rename.pending {
            return;
        }
        let name = rename.input.read(cx).value().trim().to_owned();
        let old_name = rename.entry.name.clone();
        if name == old_name {
            self.remote_browser.rename = None;
            cx.notify();
            return;
        }
        if crate::ssh_sftp::validate_name(&name).is_err() {
            if let Some(rename) = self.remote_browser.rename.as_mut() {
                rename.error =
                    Some(workspace_ui_language().text(Message::RemoteRenameInvalid).to_owned());
            }
            cx.notify();
            return;
        }
        let Some(rename_snapshot) = self.remote_browser.rename.as_ref() else { return };
        if !self.remote_rename_target_current(rename_snapshot) {
            self.remote_browser.rename = None;
            cx.notify();
            return;
        }
        if self
            .remote_browser
            .entries
            .iter()
            .any(|entry| entry.path != rename_snapshot.old_path && entry.name == name)
        {
            if let Some(rename) = self.remote_browser.rename.as_mut() {
                rename.error =
                    Some(workspace_ui_language().text(Message::RemoteRenameExists).to_owned());
            }
            cx.notify();
            return;
        }
        let Some(session) = self.remote_browser.browse_sessions.get(&rename_snapshot.pane).cloned()
        else {
            if let Some(rename) = self.remote_browser.rename.as_mut() {
                rename.error = Some(
                    workspace_ui_language().text(Message::FilesRemoteSessionUnavailable).to_owned(),
                );
            }
            cx.notify();
            return;
        };
        let request_id = self.remote_browser.rename_request_id.wrapping_add(1).max(1);
        self.remote_browser.rename_request_id = request_id;
        let pane = rename_snapshot.pane;
        let destination = rename_snapshot.destination.clone();
        let directory = rename_snapshot.directory.clone();
        let old_path = rename_snapshot.old_path.clone();
        let generation = rename_snapshot.generation;
        let new_path = crate::ssh_sftp::normalize_remote_path(&directory, &name);
        if let Some(rename) = self.remote_browser.rename.as_mut() {
            rename.pending = true;
            rename.error = None;
        }
        let request_old_path = old_path.clone();
        let request_directory = directory.clone();
        let request_name = name.clone();
        let task = cx.spawn(async move |this, cx| {
            let result = remote_call(move || async move {
                session.rename_in_dir(&request_directory, &request_old_path, &request_name).await
            })
            .await;
            let _ = this.update(cx, |workspace, cx| {
                if workspace.remote_browser.rename_request_id != request_id {
                    return;
                }
                workspace.remote_browser.rename_task = None;
                let active_directory = workspace
                    .remote_browser
                    .rename
                    .as_ref()
                    .map(|rename| rename.directory.as_str())
                    .unwrap_or_default();
                if workspace.remote_browser.pane != Some(pane)
                    || workspace.remote_browser.destination != destination
                    || workspace.remote_browser.path != active_directory
                    || workspace.remote_browser.generation != generation
                {
                    workspace.remote_browser.rename = None;
                    return;
                }
                let Some(rename) = workspace.remote_browser.rename.as_mut() else { return };
                if rename.pane != pane
                    || rename.destination != destination
                    || rename.generation != generation
                    || rename.old_path != old_path
                {
                    workspace.remote_browser.rename = None;
                    return;
                }
                match result {
                    Some(Ok(entries)) => {
                        workspace.remote_browser.entries = entries;
                        workspace.remote_browser.selection.replace_path(&old_path, &new_path);
                        workspace.remote_browser.rename = None;
                        workspace.remote_browser.error = None;
                        workspace.remote_browser.last_outcome = Some(Message::RemoteRenamed);
                    },
                    Some(Err(error)) => {
                        rename.pending = false;
                        rename.error = Some(
                            workspace_ui_language()
                                .format(Message::RemoteRenameFailed, &[("error", &error)]),
                        );
                    },
                    None => {
                        rename.pending = false;
                        rename.error = Some(
                            workspace_ui_language()
                                .text(Message::FilesRemoteConnectionUnavailable)
                                .to_owned(),
                        );
                    },
                }
                cx.notify();
            });
        });
        self.remote_browser.rename_task = Some(task);
        cx.notify();
    }

    pub(super) fn remote_rename_input(
        &self,
        row: &SftpEntry,
        cx: &mut Context<'_, Self>,
    ) -> Option<gpui::AnyElement> {
        let rename =
            self.remote_browser.rename.as_ref().filter(|rename| rename.old_path == row.path)?;
        let theme = cx.theme();
        Some(
            div()
                .id(SharedString::from(format!("remote-rename-{}", row.path)))
                .flex_1()
                .min_w_0()
                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                .on_key_down(cx.listener(|this, event: &KeyDownEvent, window, cx| {
                    if event.keystroke.key == "escape" {
                        cx.stop_propagation();
                        this.cancel_remote_rename(window, cx);
                    }
                }))
                .child(
                    Input::new(&rename.input)
                        .small()
                        .w_full()
                        .py_0()
                        .focus_bordered(false)
                        .border_1()
                        .border_color(theme.primary)
                        .bg(theme.background)
                        .rounded(px(3.0))
                        .text_color(theme.foreground),
                )
                .into_any_element(),
        )
    }

    pub(super) fn open_remote_files_context_menu(
        &mut self,
        row: SftpEntry,
        position: Point<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if row.is_parent || self.remote_browser.rename.is_some() {
            return;
        }
        self.remote_browser.selection.select_only(&row.path);
        self.remote_browser.last_outcome = None;
        let owner = cx.entity().downgrade();
        let language = workspace_ui_language();
        let menu = PopupMenu::build(window, cx, move |menu, _, _| {
            let owner = owner.clone();
            let path = row.path.clone();
            let row = row.clone();
            menu.item(
                gpui_component::menu::PopupMenuItem::new(language.text(Message::FilesCopyPath))
                    .icon(IconName::Copy)
                    .on_click(move |_, window, cx| {
                        cx.write_to_clipboard(gpui::ClipboardItem::new_string(path.clone()));
                        crate::gpui_shell::toast::toast(
                            window,
                            cx,
                            crate::display::ToastKind::Success,
                            language.text(Message::EditorClipboardCopied),
                        );
                    }),
            )
            .item(
                gpui_component::menu::PopupMenuItem::new(language.text(Message::RemoteRename))
                    .on_click(move |_, window, cx| {
                        if let Some(owner) = owner.upgrade() {
                            let _ = owner.update(cx, |workspace, cx| {
                                workspace.remote_browser.context_menu = None;
                                workspace.begin_remote_rename(row.clone(), window, cx);
                            });
                        }
                    }),
            )
        });
        menu.focus_handle(cx).focus(window, cx);
        let subscription = cx.subscribe_in(&menu, window, |this, _, _: &DismissEvent, _, cx| {
            this.remote_browser.context_menu = None;
            cx.notify();
        });
        self.remote_browser.context_menu =
            Some(RemoteFilesContextMenu { menu, position, _subscription: subscription });
        cx.notify();
    }
}

#[cfg(test)]
mod tests {
    use super::initial_selection;
    use crate::ssh_sftp::SftpEntryKind;

    #[test]
    fn file_selection_keeps_the_extension_outside_the_initial_range() {
        assert_eq!(initial_selection("app-1.0.0.jar", SftpEntryKind::File), 0..9);
        assert_eq!(initial_selection("README", SftpEntryKind::File), 0..6);
        assert_eq!(initial_selection(".env", SftpEntryKind::File), 0..4);
    }

    #[test]
    fn directory_selection_covers_the_whole_name() {
        assert_eq!(initial_selection("资料", SftpEntryKind::Directory), 0..6);
    }
}
