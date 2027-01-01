//! Resume commands wait for the new shell prompt before publishing live identity.

use super::*;
use crate::display::side_panel::PathQuote;

#[derive(Default)]
pub(super) struct SessionRecovery {
    pub(super) target: Option<crate::session::AgentSession>,
    pub(super) awaiting_confirmation: bool,
    resolving: bool,
    submitted: bool,
    failed: bool,
    choosing_session: bool,
    staged_print: Option<String>,
}

impl SessionRecovery {
    pub(super) fn preparing(&self) -> bool {
        self.resolving || (self.awaiting_confirmation && !self.submitted && !self.failed)
    }

    pub(super) fn accepts_choice_event(&self, event: &crate::ai_hook::AiHookEvent) -> bool {
        use crate::ai_hook::AiHookKind;
        !self.choosing_session
            || (event.source == "codex"
                && (matches!(event.kind, AiHookKind::SessionStart | AiHookKind::PromptSubmit)
                    || (event.codex_hooks.is_none() && event.kind == AiHookKind::TurnDone)))
    }

    pub(super) fn accepts(&self, target: &crate::session::AgentSession) -> bool {
        !(self.awaiting_confirmation
            && self.target.as_ref().is_some_and(|expected| {
                expected.source != target.source
                    || (!self.choosing_session
                        && ((expected.session_id.is_some()
                            && expected.session_id != target.session_id)
                            || (expected.session_file.is_some()
                                && (target.session_file.is_some()
                                    || expected.session_id.is_none())
                                && expected.session_file != target.session_file)))
            }))
    }

    pub(super) fn confirm(&mut self, mut target: crate::session::AgentSession) -> bool {
        if !self.accepts(&target) {
            return false;
        }
        if let Some(previous) = &self.target
            && previous.source == target.source
            && previous.session_id == target.session_id
        {
            if target.codex_profile.is_none() && target.source == "codex" {
                target.codex_profile.clone_from(&previous.codex_profile);
            }
            if target.launch_options.is_none() {
                target.launch_options.clone_from(&previous.launch_options);
            }
            if target.session_file.is_none() {
                target.session_file = previous.session_file.clone();
            }
            // 部分 Hook 不带权限字段；缺字段不代表用户切回默认模式。
            if target.permission_mode.is_none() {
                target.permission_mode = previous.permission_mode.clone();
            }
        }
        self.target = Some(target);
        self.awaiting_confirmation = false;
        self.failed = false;
        self.choosing_session = false;
        true
    }

    pub(super) fn command_ended(&mut self) {
        if self.staged_print.is_some() {
            return;
        }
        if !self.awaiting_confirmation {
            self.target = None;
        } else if self.submitted {
            self.failed = true;
        }
    }

    pub(super) fn observe_staged_submission(&mut self, command: &str) {
        let Some(prefix) = self.staged_print.take() else { return };
        if command.trim() == prefix
            || command
                .trim_start()
                .strip_prefix(&prefix)
                .is_some_and(|tail| tail.starts_with(char::is_whitespace))
        {
            self.submitted = true;
        } else {
            *self = Self::default();
        }
    }
}

pub(super) struct PendingShellCommand {
    text: String,
    epoch: u64,
    stagger_pending: bool,
}

fn resolved_resume_command(
    target: &crate::session::AgentSession,
    shell: PathQuote,
) -> Option<String> {
    let Some(file) = &target.session_file else { return target.resume_command() };
    let prefix = match target.source.as_str() {
        "omp" => "omp --resume",
        "pi" => "pi --session",
        _ => return None,
    };
    let Some(quoted) =
        crate::display::side_panel::drop_text_for_paths(std::slice::from_ref(file), shell)
    else {
        return (target.source == "omp").then(|| target.resume_command()).flatten();
    };
    Some(format!("{prefix} {}", quoted.trim_end()))
}

impl TerminalView {
    /// Only an unconfirmed cold resume and the provider's exact missing-ID
    /// error may open a chooser. Ordinary command failures retain their target.
    pub(super) fn codex_restore_target_missing(&self, exit_code: Option<i32>) -> bool {
        // CMD's authoritative process/prompt boundary has no exit code. The
        // exact missing target message still identifies this failed restore.
        if exit_code == Some(0)
            || !self.recovery.awaiting_confirmation
            || !self.recovery.submitted
            || self.recovery.choosing_session
            || self.running_program.as_deref() != Some("codex")
        {
            return false;
        }
        let Some(target) = &self.recovery.target else { return false };
        let Some(id) = target.session_id.as_deref().filter(|_| target.source == "codex") else {
            return false;
        };
        self.runtime_read(0, 80, None).is_ok_and(|read| {
            let compact: String = read.text.split_whitespace().collect();
            compact.contains(&format!("ERROR:NosavedsessionfoundwithID{id}."))
        })
    }

    pub(super) fn choose_codex_recovery_session(&mut self, cx: &mut Context<Self>) {
        // Keep the old target until the user's choice receives a native
        // acknowledgement. Directory similarity cannot recover a missing ID.
        let Some(command) = self.recovery.target.as_ref().and_then(|t| t.codex_picker_command())
        else {
            self.recovery.failed = true;
            return;
        };
        self.recovery.choosing_session = true;
        self.recovery.submitted = false;
        self.recovery.failed = false;
        self.last_command_failed = false;
        self.run_command(command, cx);
        cx.emit(TerminalViewEvent::Notification(crate::notify::Notification::Text {
            body: ui_language().text(crate::i18n::Message::SessionRestoreChooseCodex).to_owned(),
            program: Some("codex".into()),
        }));
    }

    pub(crate) fn can_choose_recovery_session(&self) -> bool {
        self.can_retry_recovery()
            && self.recovery.target.as_ref().and_then(|t| t.codex_picker_command()).is_some()
    }

    pub(crate) fn choose_recovery_session(&mut self, cx: &mut Context<Self>) {
        if self.can_choose_recovery_session() {
            self.choose_codex_recovery_session(cx);
        }
    }

    pub(crate) fn seed_restored_cwd(&mut self, cwd: String, cx: &mut Context<Self>) {
        self.process_event(TermEvent::CwdReport(cwd), cx);
    }

    /// Keep a queued cold resume in the next snapshot without presenting it as
    /// a live foreground agent before the shell accepts the command.
    pub(crate) fn session_agent(&self) -> Option<crate::session::AgentSession> {
        let mut agent = self.session_agent_identity()?;
        if agent.launch_options.is_none() {
            agent.launch_options =
                self.active_launch_options.as_ref().and_then(|o| o.for_cli(&agent.source));
        }
        if agent.source == "codex" && agent.codex_profile.is_none() {
            agent.codex_profile = self.active_codex_profile.clone();
        }
        Some(agent)
    }

    fn session_agent_identity(&self) -> Option<crate::session::AgentSession> {
        if let Some(target) = &self.recovery.target {
            return Some(target.clone());
        }
        let pending = self.pending_shell_command.as_ref();
        if let Some(identity) = &self.ai_session {
            return Some(crate::session::AgentSession {
                launch_options: None,
                codex_profile: None,
                permission_mode: None,
                source: identity.source.clone(),
                session_id: Some(identity.session_id.clone()),
                session_file: None,
            });
        }
        let kind = pending
            .and_then(|request| crate::ai_agents::AgentKind::parse_command(&request.text))
            .or_else(|| {
                self.running_program.as_deref().and_then(crate::ai_agents::AgentKind::parse)
            })?;
        Some(crate::session::AgentSession {
            launch_options: None,
            codex_profile: None,
            permission_mode: None,
            session_file: None,
            source: kind.slug().to_owned(),
            session_id: None,
        })
    }

    pub fn run_command(&mut self, text: String, cx: &mut Context<Self>) {
        self.queue_shell_command(text, std::time::Duration::ZERO, cx);
    }

    fn queue_shell_command(
        &mut self,
        text: String,
        delay: std::time::Duration,
        cx: &mut Context<Self>,
    ) {
        if text.is_empty() || self.exited.is_some() {
            return;
        }
        self.pending_shell_command_epoch = self.pending_shell_command_epoch.wrapping_add(1);
        let epoch = self.pending_shell_command_epoch;
        let stagger_pending = !delay.is_zero();
        self.pending_shell_command = Some(PendingShellCommand { text, epoch, stagger_pending });
        if stagger_pending {
            let timer = cx.background_executor().timer(delay);
            cx.spawn(async move |this, cx| {
                timer.await;
                let _ = this.update(cx, |view, cx| {
                    if let Some(pending) = view.pending_shell_command.as_mut()
                        && pending.epoch == epoch
                        && pending.stagger_pending
                    {
                        pending.stagger_pending = false;
                        view.flush_pending_shell_command(cx);
                    }
                });
            })
            .detach();
            return;
        }
        self.flush_pending_shell_command(cx);
    }

    /// Focusing a background tab releases any cold-restore stagger immediately.
    pub(crate) fn release_staggered_startup_command(&mut self, cx: &mut Context<Self>) {
        if let Some(pending) = self.pending_shell_command.as_mut()
            && pending.stagger_pending
        {
            pending.stagger_pending = false;
            self.flush_pending_shell_command(cx);
        }
    }

    fn prediction_startup_command(&self, text: &str, cx: &Context<Self>) -> Option<String> {
        use crate::display::side_panel::{PathQuote, drop_text_for_paths};
        use crate::prompt_suggestions::launcher;

        if !cx.try_global::<Settings>().is_some_and(|settings| settings.prompt_suggestions_enabled)
            || self.ssh_destination.is_some()
            || !self
                .exec_context
                .as_ref()
                .is_some_and(|context| context.wsl_distribution().is_none())
            || !self.suggest.suggest_env.is_this_machine()
        {
            return None;
        }
        launcher::command_agent(text)?;
        let executable = std::env::current_exe().ok()?;
        let shell = self.path_quote();
        let call_operator = if matches!(&shell, PathQuote::PowerShell) { "& " } else { "" };
        let quoted = drop_text_for_paths(&[executable.to_str()?.to_owned()], shell)?;
        launcher::decorate(text, &format!("{call_operator}{quoted}"))
    }

    pub fn seed_ai_session(&mut self, source: String, session_id: String, cx: &mut Context<Self>) {
        if session_id.is_empty() {
            return;
        }
        if self.pending_shell_command.is_some()
            || self.running_program.as_deref() == Some(source.as_str())
        {
            self.recovery = SessionRecovery {
                target: Some(crate::session::AgentSession {
                    launch_options: None,
                    codex_profile: None,
                    permission_mode: None,
                    source,
                    session_id: Some(session_id),
                    session_file: None,
                }),
                awaiting_confirmation: true,
                ..SessionRecovery::default()
            };
            cx.emit(TerminalViewEvent::TitleChanged);
            cx.notify();
        }
    }

    pub(crate) fn restore_agent(
        &mut self,
        agent: crate::session::AgentSession,
        cx: &mut Context<Self>,
    ) {
        self.restore_agent_with_delay(agent, std::time::Duration::ZERO, cx);
    }

    /// Keep the durable conversation metadata on a verified live PTY without
    /// claiming the provider is still in the foreground or submitting a resume.
    /// A new hook, a native probe or the next command boundary supersedes it.
    pub(crate) fn attach_agent(&mut self, mut agent: crate::session::AgentSession) {
        agent.normalize_identity();
        self.active_launch_options.clone_from(&agent.launch_options);
        self.active_codex_profile = agent.codex_profile.clone().filter(|_| agent.source == "codex");
        self.recovery = SessionRecovery { target: Some(agent), ..Default::default() };
    }

    pub(crate) fn restore_agent_with_delay(
        &mut self,
        mut agent: crate::session::AgentSession,
        delay: std::time::Duration,
        cx: &mut Context<Self>,
    ) {
        agent.normalize_identity();
        self.active_launch_options.clone_from(&agent.launch_options);
        self.active_codex_profile = agent.codex_profile.clone().filter(|_| agent.source == "codex");
        self.recovery = SessionRecovery {
            target: Some(agent.clone()),
            awaiting_confirmation: true,
            ..SessionRecovery::default()
        };
        let local_omp_file = agent.source == "omp"
            && agent.session_file.is_some()
            && self.suggest.suggest_env.is_this_machine();
        if (agent.source != "pi" && !local_omp_file) || self.ssh_destination.is_some() {
            if let Some(command) = agent.resume_command() {
                self.queue_shell_command(command, delay, cx);
            } else if agent.source == "codex"
                && agent.session_id.as_deref().is_none_or(str::is_empty)
            {
                self.choose_codex_recovery_session(cx);
            } else {
                self.recovery.failed = true;
                cx.emit(TerminalViewEvent::Notification(crate::notify::Notification::Text {
                    body: ui_language().text(crate::i18n::Message::SessionRestoreFailed).to_owned(),
                    program: Some(agent.source),
                }));
                cx.notify();
            }
            return;
        }
        // File verification/search runs in the same local/guest environment and
        // returns only native metadata. A slow result cannot replace a new attempt.
        self.recovery.resolving = true;
        let epoch = self.ai_session_probe_epoch;
        let context = self.exec_context.clone();
        let cwd = self.cwd.clone();
        let saved = agent.clone();
        let work = cx.background_executor().spawn(async move {
            crate::platform::pi_session::resolve(&saved, context.as_ref(), &cwd)
        });
        cx.spawn(async move |this, cx| {
            let result = work.await;
            let _ = this.update(cx, |view, cx| {
                if view.exited.is_some() || view.recovery.target.as_ref() != Some(&agent) {
                    return;
                }
                if view.ai_session_probe_epoch != epoch {
                    view.recovery.resolving = false;
                    view.recovery.failed = true;
                    return;
                }
                view.recovery.resolving = false;
                match result {
                    Ok(target) => {
                        let command = resolved_resume_command(&target, view.path_quote());
                        view.recovery.target = Some(target);
                        if let Some(command) = command {
                            view.queue_shell_command(command, delay, cx);
                        } else {
                            view.recovery.failed = true;
                        }
                    },
                    Err(error) => {
                        log::warn!(
                            "{} recovery target could not be resolved: {error:?}",
                            agent.source
                        );
                        view.recovery.failed = true;
                        let message =
                            if error == crate::platform::pi_session::ResolveError::Ambiguous {
                                crate::i18n::Message::SessionRestoreAmbiguous
                            } else {
                                crate::i18n::Message::SessionRestoreFailed
                            };
                        cx.emit(TerminalViewEvent::Notification(
                            crate::notify::Notification::Text {
                                body: ui_language().text(message).to_owned(),
                                program: Some(agent.source.clone()),
                            },
                        ));
                    },
                }
                cx.emit(TerminalViewEvent::TitleChanged);
                cx.notify();
            });
        })
        .detach();
    }

    pub(crate) fn recovery_pending(&self) -> bool {
        self.recovery.awaiting_confirmation
    }

    /// Ticket completion requires a working shell or a native-confirmed agent.
    /// A created tab, queued command, failed PTY or failed resume is insufficient.
    pub(crate) fn recovery_ready(&self) -> bool {
        if self.error.is_some()
            || self.exited.is_some()
            || self.recovery_pending()
            || self.pending_shell_command.is_some()
        {
            return false;
        }
        if self.ai_session.is_some() {
            return true;
        }
        let Some(session) = &self.session else { return false };
        crate::display::nebula_shell_ready_from_raw_grid(
            &session.term.lock(),
            &self.suggest.suggest_env,
        )
    }

    pub(crate) fn can_retry_recovery(&self) -> bool {
        self.recovery.failed
            && !self.recovery.resolving
            && self.recovery.target.is_some()
            && self.running_program.is_none()
            && self.pending_shell_command.is_none()
    }

    pub(crate) fn retry_recovery(&mut self, cx: &mut Context<Self>) {
        if self.can_retry_recovery()
            && let Some(target) = self.recovery.target.clone()
        {
            self.restore_agent(target, cx);
        }
    }

    pub(super) fn flush_pending_shell_command(&mut self, cx: &mut Context<Self>) {
        if self.pending_shell_command.as_ref().is_none_or(|pending| pending.stagger_pending)
            || self.pending_runtime_submit.is_some()
            || self.exited.is_some()
        {
            return;
        }
        let Some(session) = &self.session else { return };
        let ready = {
            let term = session.term.lock();
            !term.mode().intersects(TermMode::ALT_SCREEN | TermMode::VI)
                && crate::display::nebula_shell_ready_from_raw_grid(
                    &term,
                    &self.suggest.suggest_env,
                )
        };
        if !ready {
            return;
        }
        let pending = self.pending_shell_command.take().expect("checked above");
        if self.recovery.awaiting_confirmation
            && self.recovery.target.as_ref().is_some_and(|target| {
                target.launch_options.as_ref().is_some_and(|o| o.needs_print_input())
                    && target.resume_command().as_deref() == Some(pending.text.as_str())
            })
        {
            // A print invocation with no new input can fail or resume a deferred tool.
            // Leave the validated command editable; only the user submits the next request.
            let draft = format!("{} ", pending.text);
            if self.runtime_prompt(draft.clone(), false, cx).is_err() {
                self.pending_shell_command = Some(pending);
                return;
            }
            self.suggest.line_buf = draft;
            self.recovery.staged_print = Some(pending.text);
            cx.notify();
            return;
        }
        let kind = crate::ai_agents::AgentKind::parse_command(&pending.text);
        // Retain the native command for session/recovery identity. Only its
        // submission gets the local launcher; installation runs in that process.
        let submission = self
            .prediction_startup_command(&pending.text, cx)
            .unwrap_or_else(|| pending.text.clone());
        if let Err(error) = self.runtime_prompt(submission, true, cx) {
            log::warn!("Could not submit startup command: {error:?}");
            self.pending_shell_command = Some(pending);
            return;
        }
        self.recovery.submitted = self.recovery.awaiting_confirmation;
        self.active_launch_options = crate::session::submitted_launch_options(&pending.text);
        self.active_codex_profile =
            crate::session::codex_profile::launch_profile(&pending.text).map(str::to_owned);
        if let Some(kind) = kind {
            self.running_program = Some(kind.slug().to_owned());
            // Submission is not a provider acknowledgement. Keep the recovery
            // target durable, and publish live identity only after a hook/probe.
            self.ai_session = None;
            self.agent_activity.begin_command(true);
        }
        cx.emit(TerminalViewEvent::TitleChanged);
        cx.notify();
    }
}

#[cfg(all(test, feature = "gpui-test-support"))]
#[gpui::test]
fn isolated_codex_restore_waits_for_the_shell_and_never_guesses_a_thread(
    cx: &mut gpui::TestAppContext,
) {
    use super::startup_tests::{feed, open};
    use pebrel_terminal::event_loop::Msg;
    let id = "0199a213-c2a4-7cf5-8f6b-d746fbb6e86c";
    for known in [true, false] {
        let (view, window, _) = open(cx);
        let snapshot = view.update(window, |view, cx| {
            view.suggest.line_buf = "codex --no-daemon resume --last".into();
            view.commit_line(cx);
            assert_eq!(view.running_program.as_deref(), Some("codex"));
            if known {
                view.seed_ai_session("codex".into(), id.into(), cx);
            }
            serde_json::to_vec(&view.session_agent().unwrap()).unwrap()
        });
        let (next, window, receiver) = open(cx);
        next.update(window, |next, cx| {
            next.restore_agent(serde_json::from_slice(&snapshot).unwrap(), cx);
            assert!(receiver.try_iter().all(|msg| !matches!(msg, Msg::Input(_))));
            feed(next, b"\x1b]133;A\x07user@host:~$ ");
            next.flush_pending_shell_command(cx);
            let expected = if known {
                format!("codex --no-daemon resume {id}")
            } else {
                "codex --no-daemon resume".into()
            };
            let input: Vec<_> = receiver
                .try_iter()
                .filter_map(|msg| match msg {
                    Msg::Input(bytes) => Some(bytes.into_owned()),
                    _ => None,
                })
                .collect();
            assert_eq!(input, [expected.into_bytes()]);
            assert!(next.recovery_pending());
        });
    }
}

#[cfg(all(test, feature = "gpui-test-support"))]
#[gpui::test]
fn local_omp_recovery_queues_only_a_matching_session_file(cx: &mut gpui::TestAppContext) {
    let directory = tempfile::tempdir().unwrap();
    let file = directory.path().join("project session.jsonl");
    let id = "0199a213-c2a4-7cf5-8f6b-d746fbb6e86c";
    let mut slot = serde_json::json!({"type":"title","v":1,"title":"","updatedAt":"now","pad":""});
    slot["pad"] = " ".repeat(255 - slot.to_string().len()).into();
    assert_eq!(slot.to_string().len(), 255);
    let (view, window, _) = super::startup_tests::open(cx);
    for matches in [true, false] {
        let header =
            serde_json::json!({"type":"session","id": if matches { id } else { "another" }});
        std::fs::write(&file, format!("{slot}\n{header}\n")).unwrap();
        view.update(window, |view, cx| {
            view.session = None;
            view.suggest.suggest_env = crate::display::SuggestEnv::Local;
            view.exec_context =
                Some(crate::runtime_exec::PaneExecContext::from_pty_options(&Default::default()));
            view.restore_agent(
                crate::session::AgentSession {
                    launch_options: None,
                    codex_profile: None,
                    permission_mode: None,
                    source: "omp".into(),
                    session_id: Some(id.into()),
                    session_file: Some(file.to_str().unwrap().into()),
                },
                cx,
            );
        });
        window.run_until_parked();
        view.update(window, |view, _| {
            let text = &view.pending_shell_command.as_ref().unwrap().text;
            if matches {
                let quoted = crate::display::side_panel::drop_text_for_paths(
                    &[file.to_str().unwrap().into()],
                    view.path_quote(),
                )
                .unwrap();
                assert_eq!(text, &format!("omp --resume {}", quoted.trim_end()));
            } else {
                assert_eq!(text, &format!("omp --resume {id}"));
                assert!(view.session_agent().unwrap().session_file.is_none());
            }
        });
    }
}

#[cfg(all(test, feature = "gpui-test-support"))]
mod prediction_tests {
    use super::*;
    use gpui::TestAppContext;

    #[gpui::test]
    fn native_prediction_launch_requires_enabled_local_host_context(cx: &mut TestAppContext) {
        let (view, window, _) = super::super::startup_tests::open(cx);
        view.update(window, |view, cx| {
            let context = |program: &str| {
                crate::runtime_exec::PaneExecContext::from_pty_options(
                    &pebrel_terminal::tty::Options {
                        shell: Some(pebrel_terminal::tty::Shell::new(program.into(), vec![])),
                        ..Default::default()
                    },
                )
            };
            let command = "claude --resume abc --fork-session";
            cx.global_mut::<Settings>().prompt_suggestions_enabled = true;
            view.exec_context = Some(context("bash"));
            view.suggest.suggest_env = crate::display::SuggestEnv::Local;
            assert!(
                view.prediction_startup_command(command, cx)
                    .unwrap()
                    .ends_with(&format!("predict {command}"))
            );
            assert!(view.prediction_startup_command("codex resume abc", cx).is_none());
            cx.global_mut::<Settings>().prompt_suggestions_enabled = false;
            assert!(view.prediction_startup_command(command, cx).is_none());
            cx.global_mut::<Settings>().prompt_suggestions_enabled = true;
            view.exec_context = Some(context("wsl.exe"));
            assert!(view.prediction_startup_command(command, cx).is_none());
            view.exec_context = Some(context("bash"));
            view.ssh_destination = Some("fixture-host".into());
            assert!(view.prediction_startup_command(command, cx).is_none());
            view.ssh_destination = None;
            view.suggest.suggest_env = crate::display::SuggestEnv::Shell {
                scope: crate::nebula_history::HistoryScope::Ssh("fixture-host".into()),
            };
            assert!(view.prediction_startup_command(command, cx).is_none());
            view.suggest.suggest_env = crate::display::SuggestEnv::Local;
            view.exec_context = None;
            assert!(view.prediction_startup_command(command, cx).is_none());
        });
    }
}
