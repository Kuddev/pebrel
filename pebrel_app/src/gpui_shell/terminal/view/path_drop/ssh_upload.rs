//! Upload ownership ends on submission, disconnect, program change, cancel or pane destruction.
use super::*;
use crate::gpui_shell::prelude::*;
use crate::ssh_sftp::intake::{FileIntake, UploadedPaths};
use gpui::{
    AnyElement, InteractiveElement as _, IntoElement as _, ParentElement as _, Styled as _, div, px,
};

const MAX_QUEUED_UPLOADS: usize = 16;

pub(super) struct QueuedUpload {
    destination: String,
    directory: Option<String>,
    paths: Vec<PathBuf>,
    generation: u64,
}

impl TerminalView {
    pub(super) fn upload_dropped_paths(
        &mut self,
        paths: Vec<PathBuf>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(destination) = self.ready_ssh_destination().map(str::to_owned) else {
            toast::toast(
                window,
                cx,
                ToastKind::Warning,
                ui_language().text(Message::CommonFileUploadDisconnected),
            );
            return;
        };
        let connection = self
            .session
            .as_ref()
            .and_then(|session| session.remote_connection.lock().ok()?.clone());
        let Some(connection) = connection else {
            toast::toast(
                window,
                cx,
                ToastKind::Warning,
                ui_language().text(Message::CommonFileUploadDisconnected),
            );
            return;
        };
        if self.path_drop.pending {
            if self.path_drop.upload.is_some() && self.path_drop.queued.len() < MAX_QUEUED_UPLOADS {
                self.path_drop.queued.push_back(QueuedUpload {
                    destination,
                    directory: self.remote_cwd(),
                    paths,
                    generation: self.path_drop.generation,
                });
                cx.notify();
                return;
            }
            toast::toast(
                window,
                cx,
                ToastKind::Warning,
                ui_language().text(Message::CommonFileUploadBusy),
            );
            return;
        }
        window.focus(&self.focus_handle, cx);
        self.begin_ssh_upload(destination, connection, self.remote_cwd(), paths, window, cx);
    }

    fn begin_ssh_upload(
        &mut self,
        destination: String,
        connection: crate::ssh_session::PaneConnection,
        directory: Option<String>,
        paths: Vec<PathBuf>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let (wake_tx, wake_rx) = tokio::sync::mpsc::channel(1);
        let wake = Arc::new(move || {
            let _ = wake_tx.try_send(());
        });
        match FileIntake::start(destination, connection, directory, paths, wake) {
            Ok((intake, receive)) => {
                self.await_uploaded_paths(intake, receive, wake_rx, window, cx)
            },
            Err(error) => {
                self.file_upload_error(&error.to_string(), window, cx);
                self.start_next_queued_upload(window, cx);
            },
        }
    }

    fn start_next_queued_upload(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.path_drop.pending {
            return;
        }
        while let Some(next) = self.path_drop.queued.pop_front() {
            let connection = self
                .session
                .as_ref()
                .and_then(|session| session.remote_connection.lock().ok()?.clone());
            let Some(connection) = connection else {
                self.path_drop.queued.clear();
                return;
            };
            if next.generation != self.path_drop.generation
                || self.exited.is_some()
                || self.ready_ssh_destination() != Some(next.destination.as_str())
            {
                self.path_drop.queued.clear();
                return;
            }
            self.begin_ssh_upload(
                next.destination,
                connection,
                next.directory,
                next.paths,
                window,
                cx,
            );
            return;
        }
    }

    fn await_uploaded_paths(
        &mut self,
        intake: FileIntake,
        mut receive: tokio::sync::oneshot::Receiver<Result<UploadedPaths, String>>,
        mut wake: tokio::sync::mpsc::Receiver<()>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let term = Arc::downgrade(&self.session.as_ref().unwrap().term);
        let generation = self.path_drop.generation;
        let destination = self.ssh_destination.clone();
        let owner = (
            self.running_program.clone(),
            self.ai_session.clone(),
            self.agent_activity.primary_pid(),
            self.command_started,
        );
        self.path_drop.pending = true;
        self.path_drop.upload = Some(intake);
        cx.notify();
        cx.spawn_in(window, async move |this, cx| {
            let result = loop {
                tokio::select! {
                    result = &mut receive => break result.unwrap_or_else(|_| Err("File upload stopped".to_owned())),
                    Some(()) = wake.recv() => {
                        if this.update(cx, |_, cx| cx.notify()).is_err() { return; }
                    },
                }
            };
            let _ = this.update_in(cx, |view, window, cx| {
                view.path_drop.pending = false;
                view.path_drop.upload = None;
                cx.notify();
                let same_term = view.session.as_ref().is_some_and(|session| {
                    term.upgrade().is_some_and(|term| Arc::ptr_eq(&term, &session.term))
                });
                let current_owner = (view.running_program.clone(), view.ai_session.clone(), view.agent_activity.primary_pid(), view.command_started);
                if !same_term
                    || view.ready_ssh_destination() != destination.as_deref()
                    || generation != view.path_drop.generation
                    || owner != current_owner
                {
                    view.path_drop.queued.clear();
                    toast::toast(window, cx, ToastKind::Warning, ui_language().text(Message::CommonDropPathsExpired));
                    return;
                }
                match result {
                    Ok(uploaded) => {
                        if drop_text_for_paths(&uploaded.paths, PathQuote::Posix).is_some() {
                            view.insert_dropped_paths(&uploaded.paths, false, window, cx);
                            uploaded.retain();
                        } else {
                            toast::toast(window, cx, ToastKind::Warning, ui_language().text(Message::CommonDropPathsInvalid));
                        }
                    },
                    Err(error) => view.file_upload_error(&error, window, cx),
                }
                view.start_next_queued_upload(window, cx);
            });
        }).detach();
    }

    fn file_upload_error(&self, error: &str, window: &mut Window, cx: &mut Context<Self>) {
        toast::toast(
            window,
            cx,
            ToastKind::Warning,
            ui_language().format(Message::CommonFileUploadFailed, &[("error", error)]),
        );
    }

    pub(in super::super) fn file_upload_indicator(
        &self,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let language = ui_language();
        let (mut label, cancelled, is_image) = if let Some(upload) = self.path_drop.upload.as_ref()
        {
            let progress = upload.progress();
            let cancelled = upload.cancelled();
            let base = if cancelled {
                language.text(Message::CommonFileUploadCancelling).to_owned()
            } else if progress.total == 0 {
                language.text(Message::CommonFileUploadPreparing).to_owned()
            } else {
                language.format(
                    Message::CommonFileUploadProgress,
                    &[("percent", &format!("{:.0}", progress.fraction() * 100.0))],
                )
            };
            let queued = self.path_drop.queued.len();
            let text = if queued > 0 && !cancelled { format!("{base} (+{queued})") } else { base };
            (text, cancelled, false)
        } else if self.image_paste.ssh_in_flight() {
            let cancelled = self.image_paste.ssh_cancelling();
            let base = if cancelled {
                language.text(Message::CommonFileUploadCancelling).to_owned()
            } else {
                language.text(Message::CommonFileUploadPreparing).to_owned()
            };
            let queued = self.image_paste.queued_count();
            let text = if queued > 0 && !cancelled { format!("{base} (+{queued})") } else { base };
            (text, cancelled, true)
        } else {
            return None;
        };
        if label.is_empty() {
            label = language.text(Message::CommonFileUploadPreparing).to_owned();
        }
        Some(
            h_flex()
                .debug_selector(|| "file-upload-progress".into())
                .absolute()
                .top(px(4.0))
                .right(px(12.0))
                .gap_2()
                .px_2()
                .py_1()
                .rounded(px(4.0))
                .bg(cx.theme().popover)
                .text_color(cx.theme().foreground)
                .text_sm()
                .child(div().child(label))
                .child(
                    Button::new("cancel-file-upload")
                        .debug_selector(|| "cancel-file-upload".into())
                        .ghost()
                        .small()
                        .label(language.text(Message::CommonCancel))
                        .disabled(cancelled)
                        .on_click(cx.listener(move |view, _, _, cx| {
                            if is_image {
                                view.image_paste.cancel();
                            } else {
                                view.path_drop.invalidate();
                            }
                            cx.notify();
                        })),
                )
                .into_any_element(),
        )
    }
}

#[cfg(all(test, feature = "gpui-test-support"))]
mod tests;
