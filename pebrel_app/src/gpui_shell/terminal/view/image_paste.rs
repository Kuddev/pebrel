//! Clipboard intake, image staging and paste confirmation share one user action.
//! Image files belong to this pane; asynchronous results never broadcast paths.

use std::collections::VecDeque;
use std::path::Path;
use std::sync::{Arc, Weak};
use std::time::{Duration, Instant};

use pebrel_terminal::Term;
use pebrel_terminal::sync::FairMutex;
use pebrel_terminal::term::TermMode;

use gpui::{ClipboardEntry, ClipboardItem, Context, ParentElement as _, SharedString, Window};
use gpui_component::{Sizable as _, WindowExt as _, checkbox::Checkbox};

use super::{TerminalView, paste_line_count, paste_needs_confirmation, ui_language};
use crate::gpui_shell::prelude::{ButtonVariant, confirm_dialog};
use crate::gpui_shell::toast::{self, ToastKind};
use crate::i18n::Message;

mod lifetime;
use lifetime::{Attachment, Attachments, ImageOwner, Retire};

const MAX_STAGED_BYTES: usize = 128 * 1024 * 1024;
const MAX_QUEUED_IMAGES: usize = 32;

struct QueuedImagePaste {
    bytes: Vec<u8>,
    target: ImageTarget,
    connection: Option<crate::ssh_session::PaneConnection>,
    owner: PasteOwner,
}

// Bind the image when the user pastes, not when an earlier upload finishes.
struct PasteOwner {
    term: Weak<FairMutex<Term<super::session::EventProxy>>>,
    generation: u64,
    program: Option<String>,
    agent: Option<crate::display::AiSessionIdentity>,
    pid: Option<u32>,
    started: Option<Instant>,
}

impl PasteOwner {
    fn capture(view: &TerminalView) -> Self {
        Self {
            term: Arc::downgrade(&view.session.as_ref().unwrap().term),
            generation: view.image_paste.generation,
            program: view.running_program.clone(),
            agent: view.ai_session.clone(),
            pid: view.agent_activity.primary_pid(),
            started: view.command_started,
        }
    }

    fn current(&self, view: &TerminalView) -> bool {
        view.exited.is_none()
            && self.generation == view.image_paste.generation
            && self.started == view.command_started
            && self.program == view.running_program
            && self.agent == view.ai_session
            && self.pid == view.agent_activity.primary_pid()
            && view
                .session
                .as_ref()
                .is_some_and(|session| std::ptr::eq(self.term.as_ptr(), Arc::as_ptr(&session.term)))
    }
}

#[derive(Default)]
pub(super) struct ImagePasteState {
    pub(super) clipboard_retry: Option<gpui::Task<()>>,
    pending: bool,
    pending_ssh: bool,
    cancelling: bool,
    generation: u64,
    queued: VecDeque<QueuedImagePaste>,
    needs_separator: bool,
    attachments: Attachments,
    cleanup: Option<gpui::Task<()>>,
}

impl ImagePasteState {
    pub(super) fn ssh_in_flight(&self) -> bool {
        self.pending && self.pending_ssh
    }

    pub(super) fn ssh_cancelling(&self) -> bool {
        self.cancelling
    }

    pub(super) fn queued_count(&self) -> usize {
        self.queued.len()
    }

    pub(super) fn observe_command_start(&mut self) {
        // A short command can start and finish between asynchronous reads,
        // restoring the same idle timestamp. Expire text and staged images together.
        self.cancel();
        self.attachments.assign(ImageOwner::Draft, ImageOwner::Shell);
    }

    pub(super) fn cancel(&mut self) {
        self.clipboard_retry = None;
        self.generation = self.generation.wrapping_add(1);
        self.queued.clear();
        self.needs_separator = false;
        if self.pending {
            self.cancelling = true;
        }
    }

    pub(super) fn observe_input(&mut self, bytes: &[u8]) {
        self.needs_separator = false;
        if (self.pending || !self.queued.is_empty())
            && !bytes.starts_with(b"\x1b[200~")
            && bytes.iter().any(|byte| matches!(byte, b'\r' | b'\n' | 3 | 26))
        {
            self.cancel();
        }
    }

    pub(super) fn observe_key(&mut self, key: &gpui::Keystroke) {
        if (self.pending || !self.queued.is_empty())
            && (key.key == "enter"
                || key.modifiers.control && matches!(key.key.as_str(), "c" | "z"))
        {
            self.cancel();
        }
    }
}

/// A clipboard retry or a confirmation can outlive the originating editor.
/// In particular, a bracketed block must not turn into ordinary shell input.
#[derive(Clone)]
struct TextTarget {
    term: Weak<FairMutex<Term<super::session::EventProxy>>>,
    epoch: u64,
    paste_generation: u64,
    started: Option<Instant>,
    mode: TermMode,
}

impl TextTarget {
    fn capture(view: &TerminalView) -> Option<Self> {
        let term = &view.session.as_ref()?.term;
        Some(Self {
            term: Arc::downgrade(term),
            epoch: view.prompt_input_epoch,
            paste_generation: view.image_paste.generation,
            started: view.command_started,
            mode: *term.lock().mode() & (TermMode::BRACKETED_PASTE | TermMode::ALT_SCREEN),
        })
    }

    fn current(&self, view: &TerminalView) -> bool {
        view.exited.is_none()
            && !view.ssh_failed()
            && view.marked_text.is_none()
            && self.epoch == view.prompt_input_epoch
            && self.paste_generation == view.image_paste.generation
            && self.started == view.command_started
            && view.session.as_ref().is_some_and(|session| {
                std::ptr::eq(self.term.as_ptr(), Arc::as_ptr(&session.term))
                    && self.mode
                        == *session.term.lock().mode()
                            & (TermMode::BRACKETED_PASTE | TermMode::ALT_SCREEN)
            })
    }
}

enum ClipboardPayload {
    Text(String),
    Image(Vec<u8>),
    Files(Vec<std::path::PathBuf>),
}

fn clipboard_payload(item: ClipboardItem) -> Option<ClipboardPayload> {
    // Native file copies may also offer a text representation. Only the file
    // payload authorizes reading/uploading; path-looking text stays ordinary text.
    let files: Vec<_> = item
        .entries
        .iter()
        .filter_map(|entry| match entry {
            ClipboardEntry::ExternalPaths(paths) => Some(paths.paths()),
            _ => None,
        })
        .flatten()
        .cloned()
        .collect();
    if !files.is_empty() {
        return Some(ClipboardPayload::Files(files));
    }
    if let Some(text) = item.text().filter(|text| !text.is_empty()) {
        return Some(ClipboardPayload::Text(text));
    }
    item.into_entries().find_map(|entry| match entry {
        ClipboardEntry::Image(image) => Some(ClipboardPayload::Image(image.bytes)),
        _ => None,
    })
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum ImageTarget {
    Host,
    Wsl(Option<String>),
    Ssh(String),
}

struct StagedImage {
    path: String,
    attachment: Attachment,
}

enum StageError {
    Budget,
    Failed(String),
}

impl TerminalView {
    pub fn paste(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.paste_with(window, cx, crate::platform::clipboard_text_sequence, |cx| {
            cx.read_from_clipboard()
        });
    }

    // A clipboard listener can still hold OpenClipboard when a speech tool sends
    // Ctrl+V. Do not sleep on the UI thread or consume the next clipboard instead.
    pub(super) fn paste_with(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
        sequence: impl Fn() -> Option<u32> + 'static,
        mut read: impl FnMut(&mut gpui::App) -> Option<ClipboardItem> + 'static,
    ) {
        self.image_paste.clipboard_retry = None;
        let generation = sequence();
        let started = cx.background_executor().now();
        if let Some(item) = read(cx) {
            if let Some(payload) = clipboard_payload(item) {
                self.apply_paste(payload, window, cx);
            }
            return;
        }
        let Some(generation) = generation else { return };
        self.retry_busy_text(window, cx, started, generation, sequence, read);
    }

    // Start the budget at the original read, even if the foreground task
    // starts late. Only a known generation can reach this path.
    pub(super) fn retry_busy_text(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
        started: Instant,
        generation: u32,
        sequence: impl Fn() -> Option<u32> + 'static,
        mut read: impl FnMut(&mut gpui::App) -> Option<ClipboardItem> + 'static,
    ) {
        let Some(target) = TextTarget::capture(self) else { return };
        if !window.is_window_active()
            || !self.focus_handle.is_focused(window)
            || !target.current(self)
        {
            return;
        }
        // Focus may visit a child input and return between two reads. The
        // parent's focus-out handler does not fire for that transition.
        let blur = cx.on_blur(&self.focus_handle, window, |view, _, _| {
            view.image_paste.clipboard_retry = None;
        });
        let executor = cx.background_executor().clone();
        let deadline = started + Duration::from_millis(150);
        self.image_paste.clipboard_retry = Some(cx.spawn_in(window, async move |this, cx| {
            let _blur = blur;
            // Target the original time slots, not intervals after a possibly
            // delayed read. A late wake consumes every slot it has passed.
            let mut last_read = Duration::ZERO;
            for offset in [10, 35, 90, 135].map(Duration::from_millis) {
                if offset <= last_read {
                    continue;
                }
                let due = started + offset;
                executor.timer(due.saturating_duration_since(executor.now())).await;
                let retry = this.update_in(cx, |view, window, cx| {
                    if executor.now() > deadline
                        || !target.current(view)
                        || !window.is_window_active()
                        || !view.focus_handle.is_focused(window)
                        || sequence() != Some(generation)
                    {
                        return false;
                    }
                    let Some(item) = read(cx) else { return true };
                    // A delayed read never initiates a file or image transfer.
                    if executor.now() <= deadline
                        && sequence() == Some(generation)
                        && let Some(payload @ ClipboardPayload::Text(_)) = clipboard_payload(item)
                        && target.current(view)
                    {
                        view.apply_paste(payload, window, cx);
                    }
                    false
                });
                if !matches!(retry, Ok(true)) {
                    break;
                }
                last_read = executor.now().saturating_duration_since(started);
            }
        }));
    }

    fn apply_paste(
        &mut self,
        payload: ClipboardPayload,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match payload {
            ClipboardPayload::Text(text) => {
                if self.try_native_clipboard_paste(&text, true, cx) {
                    return;
                }
                let lines = paste_line_count(&text);
                if pebrel_settings::RuntimeSettings::load().multiline_paste_confirm
                    && paste_needs_confirmation(&text, self.term_mode())
                {
                    self.confirm_paste(text, lines, window, cx);
                } else {
                    self.paste_now(&text, cx);
                }
            },
            ClipboardPayload::Image(bytes) => self.paste_image(bytes, window, cx),
            ClipboardPayload::Files(paths) => self.drop_external_paths(&paths, window, cx),
        }
    }

    fn image_target(&self) -> ImageTarget {
        if let Some(destination) = &self.ssh_destination {
            return ImageTarget::Ssh(destination.clone());
        }
        self.exec_context
            .as_ref()
            .and_then(|context| context.wsl_distribution())
            .map_or(ImageTarget::Host, |distro| ImageTarget::Wsl(distro.map(str::to_owned)))
    }

    fn paste_image(&mut self, bytes: Vec<u8>, window: &mut Window, cx: &mut Context<Self>) {
        self.image_paste.attachments.forget_disconnected_files();
        let issue = if self.session.is_none() || self.exited.is_some() {
            Some(Message::CommonImagePasteExpired)
        } else if self.image_paste.attachments.remaining() == 0 {
            log::warn!("Pasted images reached the 128 MiB limit for pane {}", self.pane_id);
            Some(Message::CommonImagePasteLimit)
        } else if self.ssh_destination.is_some() && self.ready_ssh_destination().is_none() {
            Some(Message::CommonImagePasteDisconnected)
        } else if self.image_paste.pending && self.image_paste.queued.len() >= MAX_QUEUED_IMAGES {
            Some(Message::CommonImagePasteBusy)
        } else {
            None
        };
        if let Some(issue) = issue {
            toast::toast(window, cx, ToastKind::Warning, ui_language().text(issue));
            return;
        }

        let target = self.image_target();
        let connection = self
            .session
            .as_ref()
            .and_then(|session| session.remote_connection.lock().ok()?.clone());
        if matches!(target, ImageTarget::Ssh(_)) && connection.is_none() {
            toast::toast(
                window,
                cx,
                ToastKind::Warning,
                ui_language().text(Message::CommonImagePasteDisconnected),
            );
            return;
        }
        let paste =
            QueuedImagePaste { bytes, target, connection, owner: PasteOwner::capture(self) };
        if self.image_paste.pending {
            self.image_paste.queued.push_back(paste);
            cx.notify();
            return;
        }
        self.begin_image_paste(paste, false, window, cx);
    }

    fn start_next_queued_image(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.image_paste.pending {
            return;
        }
        while let Some(next) = self.image_paste.queued.pop_front() {
            if !next.owner.current(self) || next.target != self.image_target() {
                continue;
            }
            self.begin_image_paste(next, true, window, cx);
            return;
        }
    }

    fn begin_image_paste(
        &mut self,
        paste: QueuedImagePaste,
        from_queue: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let QueuedImagePaste { bytes, target, connection, owner } = paste;
        let staged_target = target.clone();
        let remaining = self.image_paste.attachments.remaining();
        self.image_paste.pending = true;
        self.image_paste.pending_ssh = matches!(target, ImageTarget::Ssh(_));
        self.image_paste.cancelling = false;
        if self.image_paste.pending_ssh {
            cx.notify();
        }
        let work = cx.background_executor().spawn(async move {
            let png =
                super::super::inline_image::clipboard_png(&bytes).map_err(StageError::Failed)?;
            if png.len() > remaining {
                return Err(StageError::Budget);
            }
            stage_image(staged_target, connection, png).await.map_err(StageError::Failed)
        });
        cx.spawn_in(window, async move |this, cx| {
            let result = work.await;
            let _ = this.update_in(cx, |view, window, cx| {
                let was_ssh = view.image_paste.pending_ssh;
                view.image_paste.pending = false;
                view.image_paste.pending_ssh = false;
                view.image_paste.cancelling = false;
                if was_ssh {
                    cx.notify();
                }
                if !owner.current(view) || target != view.image_target() {
                    // Later pastes may belong to a new prompt. Validate each
                    // independently rather than clearing the entire queue.
                    view.start_next_queued_image(window, cx);
                    if owner.generation != view.image_paste.generation {
                        return;
                    }
                    toast::toast(
                        window,
                        cx,
                        ToastKind::Warning,
                        ui_language().text(Message::CommonImagePasteExpired),
                    );
                    return;
                }
                match result {
                    Ok(staged) => {
                        let current_connection = view
                            .session
                            .as_ref()
                            .and_then(|session| session.remote_connection.lock().ok()?.clone());
                        if !staged.attachment.belongs_to(current_connection.as_ref()) {
                            view.image_paste.queued.clear();
                            toast::toast(
                                window,
                                cx,
                                ToastKind::Warning,
                                ui_language().text(Message::CommonImagePasteExpired),
                            );
                            return;
                        }
                        let owner = if view
                            .running_program
                            .as_deref()
                            .and_then(crate::ai_agents::AgentKind::parse)
                            .is_some()
                        {
                            ImageOwner::AgentDraft
                        } else if view.command_running && !view.command_running_disproved {
                            ImageOwner::Shell
                        } else {
                            ImageOwner::Draft
                        };
                        view.image_paste.attachments.push(staged.attachment, owner);
                        // A staged path is valid for this endpoint only.
                        let text = if from_queue && view.image_paste.needs_separator {
                            format!(" {}", staged.path)
                        } else {
                            staged.path
                        };
                        view.paste_now_impl(&text, false, cx);
                        view.image_paste.needs_separator = true;
                    },
                    Err(StageError::Budget) => {
                        log::warn!(
                            "Pasted image would exceed the 128 MiB limit for pane {}",
                            view.pane_id
                        );
                        toast::toast(
                            window,
                            cx,
                            ToastKind::Warning,
                            ui_language().text(Message::CommonImagePasteLimit),
                        );
                    },
                    Err(StageError::Failed(error)) => {
                        log::warn!("image paste failed: {error}");
                        toast::toast(
                            window,
                            cx,
                            ToastKind::Warning,
                            ui_language()
                                .format(Message::CommonImagePasteFailed, &[("error", &error)]),
                        );
                    },
                }
                view.start_next_queued_image(window, cx);
            });
        })
        .detach();
    }

    pub(super) fn retire_command_images(&mut self, cx: &mut Context<Self>) {
        self.retire_pasted_images(Retire::Command, cx);
    }

    pub(super) fn observe_agent_image_lifetime(
        &mut self,
        event: &crate::ai_hook::AiHookEvent,
        cx: &mut Context<Self>,
    ) {
        use crate::ai_hook::AiHookKind;

        match event.kind {
            AiHookKind::PromptSubmit => {
                self.image_paste.attachments.assign(ImageOwner::AgentDraft, ImageOwner::Agent);
            },
            AiHookKind::SessionEnd => self.retire_pasted_images(Retire::AgentSession, cx),
            AiHookKind::TurnDone if event.active_background_tasks() == 0 => {
                self.retire_pasted_images(Retire::AgentTurn, cx);
            },
            _ => {},
        }
    }

    fn retire_pasted_images(&mut self, source: Retire, cx: &mut Context<Self>) {
        self.image_paste.attachments.retire(source, Instant::now());
        self.schedule_image_paste_cleanup(cx);
    }

    fn schedule_image_paste_cleanup(&mut self, cx: &mut Context<Self>) {
        if self.image_paste.cleanup.is_some() {
            return;
        }
        let Some(expires) = self.image_paste.attachments.next_expiry() else { return };
        let timer =
            cx.background_executor().timer(expires.saturating_duration_since(Instant::now()));
        self.image_paste.cleanup = Some(cx.spawn(async move |this, cx| {
            timer.await;
            let Ok(cleanup) = this.update(cx, |view, cx| {
                let expired = view.image_paste.attachments.take_expired(Instant::now());
                cx.background_executor().spawn(lifetime::remove(expired))
            }) else {
                return;
            };
            let result = cleanup.await;
            let _ = this.update(cx, |view, cx| {
                view.image_paste.cleanup = None;
                view.image_paste.attachments.finish_cleanup(result, Instant::now());
                view.schedule_image_paste_cleanup(cx);
            });
        }));
    }

    // Freeze text with the dialog so a later clipboard change cannot alter it.
    fn confirm_paste(
        &mut self,
        text: String,
        lines: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(target) = TextTarget::capture(self) else { return };
        let language = ui_language();
        let runs_line_by_line = !target.mode.contains(TermMode::BRACKETED_PASTE);
        let title: SharedString =
            language.format(Message::CommonPasteLines, &[("lines", &lines.to_string())]).into();
        let body: SharedString = if runs_line_by_line {
            language.pick(
                "shell 会把这些内容逐行执行。请确认来源可信。",
                "The shell will run these lines one by one. Make sure you trust the source.",
            )
        } else {
            language.pick(
                "内容会作为一整块交给当前程序，不会逐行执行；但行数不少，请确认来源可信。",
                "The app receives this as a single paste and will not run it line by line, but \
                 it is a lot of text — make sure you trust the source.",
            )
        }
        .into();
        let ok_text: SharedString = language.pick("粘贴", "Paste").into();
        let cancel_text: SharedString = language.pick("取消", "Cancel").into();
        let text = Arc::new(text);
        let view = cx.entity().downgrade();
        let never_ask_again = Arc::new(std::sync::atomic::AtomicBool::new(false));
        window.open_dialog(cx, move |dialog, window, _cx| {
            let text = text.clone();
            let view = view.clone();
            let target = target.clone();
            let checked = never_ask_again.load(std::sync::atomic::Ordering::Relaxed);
            let checkbox_state = never_ask_again.clone();
            let persist_state = never_ask_again.clone();
            confirm_dialog(
                dialog,
                window,
                title.clone(),
                body.clone(),
                ok_text.clone(),
                cancel_text.clone(),
                ButtonVariant::Primary,
            )
            .child(
                Checkbox::new("nebula-paste-never-ask")
                    .label(language.pick("不再询问", "Don't ask again"))
                    .checked(checked)
                    .small()
                    .on_click(move |checked, window, _| {
                        checkbox_state.store(*checked, std::sync::atomic::Ordering::Relaxed);
                        window.refresh();
                    }),
            )
            .on_ok(move |_, _window, cx| {
                let _ = view.update(cx, |this, cx| {
                    if !target.current(this) {
                        return;
                    }
                    if persist_state.load(std::sync::atomic::Ordering::Relaxed) {
                        let _ = pebrel_settings::persist_keys(&[(
                            "multiline_paste_confirm",
                            "0".to_owned(),
                        )]);
                    }
                    this.paste_now(&text, cx);
                });
                true
            })
        });
    }
}

async fn stage_image(
    target: ImageTarget,
    connection: Option<crate::ssh_session::PaneConnection>,
    png: Vec<u8>,
) -> Result<StagedImage, String> {
    let bytes = png.len();
    if let ImageTarget::Ssh(_) = target {
        let (sender, receiver) = futures::channel::oneshot::channel();
        let connection = connection.ok_or("SSH pane connection closed")?;
        let owner = connection.clone();
        crate::ssh_sftp::upload_clipboard_image_on_pane(connection, png, move |result| {
            let staged = result.map(|path| StagedImage {
                attachment: Attachment::remote(path.clone(), owner, bytes),
                path,
            });
            let _ = sender.send(staged);
        });
        return receiver.await.map_err(|_| "image upload stopped".to_owned())?;
    }
    let file = crate::clipboard::stage_image_png(&png).map_err(|error| error.to_string())?;
    let path = match target {
        ImageTarget::Host => file.to_str().ok_or("image path is not UTF-8")?.to_owned(),
        ImageTarget::Wsl(distro) => wsl_image_path(distro.as_deref(), &file)?,
        ImageTarget::Ssh(_) => unreachable!(),
    };
    if path.chars().any(char::is_control) {
        return Err("image path contains a control character".to_owned());
    }
    Ok(StagedImage { path, attachment: Attachment::local(file, bytes) })
}

#[cfg(windows)]
fn wsl_image_path(distro: Option<&str>, path: &Path) -> Result<String, String> {
    use std::time::Duration;

    let system = std::env::var_os("SystemRoot").ok_or("Windows system directory is unavailable")?;
    let executable = Path::new(&system).join("System32").join("wsl.exe");
    let command = || {
        let mut command = std::process::Command::new(&executable);
        crate::platform::process::hidden_command(&mut command);
        if let Some(distro) = distro {
            command.args(["--distribution", distro]);
        }
        command.arg("--exec");
        command
    };
    let mut convert = command();
    convert.args(["wslpath", "-u"]).arg(path);
    let output = crate::display::side_panel::command_output_with_timeout(
        convert,
        Some(Duration::from_secs(30)),
    )
    .map_err(|error| error.to_string())?;
    if !output.status.success() {
        return Err("WSL could not resolve the clipboard image path".to_owned());
    }
    let guest = parse_wsl_image_path(&output.stdout)?;
    let mut readable = command();
    readable.args(["test", "-r", &guest]);
    let output = crate::display::side_panel::command_output_with_timeout(
        readable,
        Some(Duration::from_secs(30)),
    )
    .map_err(|error| error.to_string())?;
    if !output.status.success() {
        return Err("the WSL distribution cannot read the clipboard image".to_owned());
    }
    Ok(guest)
}

#[cfg(not(windows))]
fn wsl_image_path(_distro: Option<&str>, _path: &Path) -> Result<String, String> {
    Err("WSL image staging requires Windows".to_owned())
}

fn parse_wsl_image_path(bytes: &[u8]) -> Result<String, String> {
    let path = std::str::from_utf8(bytes)
        .map_err(|_| "WSL image path is not UTF-8")?
        .trim_end_matches(['\r', '\n']);
    if !path.starts_with('/') || path.chars().any(char::is_control) {
        return Err("WSL returned an invalid image path".to_owned());
    }
    Ok(path.to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(feature = "gpui-test-support")]
    #[gpui::test]
    fn delayed_text_target_expires_on_mode_command_and_session_changes(
        cx: &mut gpui::TestAppContext,
    ) {
        use super::super::startup_tests::{feed, open};
        let (view, window, _) = open(cx);
        view.update(window, |view, cx| {
            let idle = TextTarget::capture(view).unwrap();
            view.mark_command_running();
            let running = TextTarget::capture(view).unwrap();
            view.mark_command_running();
            assert!(running.current(view), "the same command was reported twice");
            view.finish_foreground_command(Some(0), cx);
            assert!(!idle.current(view), "a later idle prompt cannot inherit a confirmation");

            feed(view, b"\x1b[?2004h");
            let target = TextTarget::capture(view).unwrap();
            assert!(target.current(view));
            feed(view, b"\x1b[?1003h");
            assert!(target.current(view), "unrelated mouse mode does not change the editor");
            feed(view, b"\x1b[?2004l");
            assert!(!target.current(view), "a bracketed block must not become ordinary input");
            let target = TextTarget::capture(view).unwrap();
            feed(view, b"\x1b[?1049h");
            assert!(!target.current(view));
            let target = TextTarget::capture(view).unwrap();
            view.command_started = Some(Instant::now());
            assert!(!target.current(view));
            let target = TextTarget::capture(view).unwrap();
            view.write_input(b"x".to_vec(), cx);
            assert!(!target.current(view));
            let target = TextTarget::capture(view).unwrap();
            let _replacement = view.install_completion_test_session();
            assert!(!target.current(view));
        });
    }

    #[test]
    fn image_only_clipboard_is_preserved_and_text_keeps_priority() {
        let image = gpui::Image::from_bytes(gpui::ImageFormat::Png, vec![1, 2, 3]);
        let item = ClipboardItem::new_image(&image);
        assert!(
            matches!(clipboard_payload(item), Some(ClipboardPayload::Image(bytes)) if bytes == [1, 2, 3])
        );
        let mut mixed = ClipboardItem::new_image(&image);
        mixed.entries.push(ClipboardEntry::String(gpui::ClipboardString::new("text".into())));
        assert!(
            matches!(clipboard_payload(mixed), Some(ClipboardPayload::Text(text)) if text == "text")
        );
    }

    #[test]
    fn native_files_take_priority_but_path_looking_text_never_uploads() {
        let path = std::path::PathBuf::from("report.pdf");
        let item = ClipboardItem {
            entries: vec![
                ClipboardEntry::String(gpui::ClipboardString::new("report.pdf".into())),
                ClipboardEntry::ExternalPaths(gpui::ExternalPaths(vec![path.clone()].into())),
            ],
        };
        assert!(
            matches!(clipboard_payload(item), Some(ClipboardPayload::Files(files)) if files == [path])
        );
        for text in ["C:\\Users\\me\\report.pdf", "/home/me/report.pdf"] {
            assert!(
                matches!(clipboard_payload(ClipboardItem::new_string(text.into())), Some(ClipboardPayload::Text(value)) if value == text)
            );
        }
    }

    #[test]
    fn command_boundary_invalidates_a_pending_image_even_without_a_local_key() {
        let mut state = ImagePasteState { pending: true, ..Default::default() };
        let generation = state.generation;
        state.observe_command_start();
        assert_ne!(state.generation, generation);
        assert!(state.cancelling);
    }

    #[test]
    fn submission_cancels_pending_image_but_typing_and_bracketed_paste_do_not() {
        let mut state = ImagePasteState { pending: true, ..ImagePasteState::default() };
        state.observe_input(b"prompt");
        state.observe_input(b"\x1b[200~line one\rline two\x1b[201~");
        assert_eq!(state.generation, 0);
        state.observe_input(b"\r");
        assert_eq!(state.generation, 1);
        state.observe_key(&gpui::Keystroke {
            modifiers: gpui::Modifiers { control: true, ..gpui::Modifiers::default() },
            key: "c".to_owned(),
            key_char: None,
        });
        state.observe_key(&gpui::Keystroke {
            modifiers: gpui::Modifiers::default(),
            key: "enter".to_owned(),
            key_char: None,
        });
        assert_eq!(state.generation, 3);
    }

    #[test]
    fn wsl_paths_preserve_spaces_and_reject_host_or_multiline_paths() {
        assert_eq!(
            parse_wsl_image_path(b"/custom/c/My Images/paste.png\r\n").unwrap(),
            "/custom/c/My Images/paste.png"
        );
        assert!(parse_wsl_image_path(b"C:\\paste.png\r\n").is_err());
        assert!(parse_wsl_image_path(b"/tmp/paste.png\ncommand").is_err());
        assert!(parse_wsl_image_path(&[0xff]).is_err());
    }

    #[test]
    fn staged_files_are_unique_and_removed_when_their_owner_is_dropped() {
        let first = crate::clipboard::stage_image_png(b"first").unwrap();
        let second = crate::clipboard::stage_image_png(b"second").unwrap();
        assert_ne!(first.to_path_buf(), second.to_path_buf());
        assert_eq!(std::fs::read(&first).unwrap(), b"first");
        let path = first.to_path_buf();
        drop(first);
        assert!(!path.exists());
        assert_eq!(std::fs::read(&second).unwrap(), b"second");
    }
}
