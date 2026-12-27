//! Checkpoint foreground Codex and Antigravity sessions from pane-owned native handles.

use super::*;
use crate::platform::ai_session_identity::{AntigravityPresence, CodexRollouts};

enum ProbedSession {
    Codex(CodexRollouts),
    Antigravity(AntigravityPresence),
}

// The native status line sits below the empty composer and above an optional
// shortcuts hint. A UUID in output or in a draft is not a status line.
fn displayed_thread_id(screen: &str) -> Option<&str> {
    let mut rows = screen.lines().rev().map(str::trim).filter(|line| !line.is_empty());
    let last = rows.next()?;
    let shortcuts = last.strip_prefix("← for agents · ").unwrap_or(last);
    let id = if shortcuts.starts_with("? for shortcuts") { rows.next()? } else { last };
    (crate::session::valid_uuid(id) && rows.next()? == "› Ask Codex to do anything").then_some(id)
}

impl TerminalView {
    pub(crate) fn prepare_ai_session_save(&mut self, cx: &mut Context<Self>) {
        // A refresh may fail or time out. Keep the last confirmed native ID.
        self.last_ai_session_probe = None;
        self.probe_missing_ai_session(cx);
    }

    pub(crate) fn ai_session_save_pending(&self) -> bool {
        // A failed refresh cannot erase an already durable identity. Pi, Codex,
        // and Antigravity without any native target must finish identifying before safe exit.
        self.ai_session_probe_pending
            || self.session_agent().is_some_and(|agent| {
                matches!(agent.source.as_str(), "pi" | "codex" | "antigravity")
                    && agent.session_id.as_deref().is_none_or(str::is_empty)
            })
    }

    /// Read the active conversation metadata when its hook has not reported an ID.
    /// File and process operations run on the background executor. Only results
    /// for the same foreground command and unchanged identity are applied.
    pub(in super::super) fn probe_missing_ai_session(&mut self, cx: &mut Context<Self>) {
        if self.exited.is_some() || self.ai_session_probe_pending || self.ssh_destination.is_some()
        {
            return;
        }
        let Some(kind) = self
            .running_program
            .as_deref()
            .and_then(crate::ai_agents::AgentKind::parse)
            .filter(|agent| {
                matches!(
                    agent,
                    crate::ai_agents::AgentKind::Codex | crate::ai_agents::AgentKind::Antigravity
                )
            })
        else {
            return;
        };
        if self.last_ai_session_probe.is_some_and(|at| {
            at.elapsed()
                < std::time::Duration::from_secs(if self.ai_session.is_some() { 10 } else { 2 })
        }) {
            return;
        }
        let Some(exec_context) = self.exec_context.clone() else { return };
        let epoch = self.ai_session_probe_epoch;
        let pane_id = self.pane_id;
        let shell_pid = self.session.as_ref().map(|session| session.shell_pid);
        let previous_target = self.session_agent();
        self.ai_session_probe_pending = true;
        self.last_ai_session_probe = Some(std::time::Instant::now());
        let work = cx.background_executor().spawn(async move {
            match kind {
                crate::ai_agents::AgentKind::Codex => {
                    crate::platform::ai_session_identity::probe_codex_session(
                        pane_id,
                        Some(&exec_context),
                        shell_pid,
                    )
                    .map(ProbedSession::Codex)
                },
                crate::ai_agents::AgentKind::Antigravity => {
                    crate::platform::ai_session_identity::probe_antigravity_session(
                        pane_id,
                        Some(&exec_context),
                        shell_pid,
                    )
                    .map(|presence| {
                        ProbedSession::Antigravity(if exec_context.wsl_distribution().is_none() {
                            presence
                                .with_annotation(crate::platform::antigravity_annotations::title)
                        } else {
                            presence
                        })
                    })
                },
                _ => None,
            }
        });
        cx.spawn(async move |this, cx| {
            let result = work.await;
            let _ = this.update(cx, |view, cx| {
                if view.ai_session_probe_epoch == epoch {
                    view.ai_session_probe_pending = false;
                }
                if !probe_result_is_current(
                    view.ai_session_probe_epoch,
                    epoch,
                    view.session_agent() != previous_target,
                    view.running_program.as_deref(),
                    kind,
                ) {
                    return;
                }
                match result {
                    Some(ProbedSession::Codex(rollouts)) => view.apply_codex_rollouts(rollouts, cx),
                    Some(ProbedSession::Antigravity(presence)) => {
                        view.apply_antigravity_presence(presence, cx);
                    },
                    None => {},
                }
            });
        })
        .detach();
    }

    fn apply_antigravity_presence(
        &mut self,
        presence: AntigravityPresence,
        cx: &mut Context<Self>,
    ) {
        let Some(session) = presence.unique() else {
            // Multiple live presence locks invalidate a previous probe inference.
            // An I/O timeout, hook-confirmed identity, or pending cold resume is preserved.
            if self.ai_session_from_probe && !self.recovery.awaiting_confirmation {
                self.ai_session_from_probe = false;
                self.ai_session = None;
                self.agent_activity.set_antigravity_annotation(None);
                self.recovery = Default::default();
                cx.emit(TerminalViewEvent::SessionIdentityChanged);
                cx.emit(TerminalViewEvent::TitleChanged);
                cx.notify();
            }
            return;
        };
        if !self.recovery.awaiting_confirmation
            && self.ai_session.as_ref().is_some_and(|identity| {
                identity.source == "antigravity" && identity.session_id == session.session_id
            })
        {
            if session.annotation.is_some()
                && self.agent_activity.set_antigravity_annotation(session.annotation.as_deref())
            {
                cx.emit(TerminalViewEvent::TitleChanged);
                cx.notify();
            }
            return;
        }
        let target = crate::session::AgentSession {
            launch_options: None,
            codex_profile: None,
            permission_mode: None,
            source: "antigravity".to_owned(),
            session_id: Some(session.session_id.clone()),
            session_file: None,
        };
        if !self.recovery.accepts(&target)
            || !self
                .agent_activity
                .sync_probed_antigravity_session(session.pid, &session.session_id)
        {
            return;
        }
        log::debug!("agent session identity from active presence lock: pane={}", self.pane_id);
        let previous = self.recovery.target.clone();
        if !self.recovery.confirm(target) {
            return;
        }
        if previous != self.recovery.target {
            cx.emit(TerminalViewEvent::SessionIdentityChanged);
        }
        if self.ai_session.as_ref().is_some_and(|previous| {
            previous.source == "antigravity" && previous.session_id != session.session_id
        }) {
            self.title = "shell".into();
            self.agent_activity.set_antigravity_annotation(None);
        }
        if session.annotation.is_some() {
            self.agent_activity.set_antigravity_annotation(session.annotation.as_deref());
        }
        self.ai_session = Some(crate::display::AiSessionIdentity {
            source: "antigravity".to_owned(),
            session_id: session.session_id,
        });
        self.ai_session_from_probe = true;
        cx.emit(TerminalViewEvent::TitleChanged);
        cx.notify();
    }

    fn apply_codex_rollouts(&mut self, rollouts: CodexRollouts, cx: &mut Context<Self>) {
        // Check the live footer at delivery, not before dispatching the worker.
        // Only an owned rollout may supply an identity; a footer can veto one.
        let footer = self.runtime_screen_snapshot();
        let Some(session) = rollouts.select(footer.as_deref().and_then(displayed_thread_id)) else {
            // Conflicting or ambiguous evidence invalidates only a prior probe.
            // A failed lookup or a pending cold resume keeps its saved target.
            if self.ai_session_from_probe && !self.recovery.awaiting_confirmation {
                self.ai_session_from_probe = false;
                self.ai_session = None;
                self.recovery = Default::default();
                cx.emit(TerminalViewEvent::SessionIdentityChanged);
                cx.emit(TerminalViewEvent::TitleChanged);
                cx.notify();
            }
            return;
        };
        log::debug!("agent session identity from active rollout: pane={}", self.pane_id);
        let target = crate::session::AgentSession {
            launch_options: self.active_launch_options.as_ref().and_then(|o| o.for_cli("codex")),
            codex_profile: self.active_codex_profile.clone(),
            permission_mode: None,
            source: "codex".to_owned(),
            session_id: Some(session.session_id.clone()),
            session_file: Some(session.session_file),
        };
        let previous = self.recovery.target.clone();
        if !self.recovery.confirm(target) {
            return;
        }
        if previous != self.recovery.target {
            cx.emit(TerminalViewEvent::SessionIdentityChanged);
        }
        self.ai_session = Some(crate::display::AiSessionIdentity {
            source: "codex".to_owned(),
            session_id: session.session_id,
        });
        if let Some(cwd) = session.cwd {
            self.process_event(pebrel_terminal::event::Event::CwdReport(cwd), cx);
        }
        self.ai_session_from_probe = true;
        cx.emit(TerminalViewEvent::TitleChanged);
        cx.notify();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(feature = "gpui-test-support")]
    #[gpui::test]
    fn nine_addressed_rollouts_keep_separate_runtime_index_and_cold_resume_targets(
        cx: &mut gpui::TestAppContext,
    ) {
        use crate::gpui_shell::terminal::view::startup_tests::open;
        let dir = tempfile::tempdir().unwrap();
        let registry = dir.path().join("registry.json");
        crate::ai_sessions::with_qa_registry(registry.clone(), || {
            let mut snapshots = Vec::new();
            for n in 1..=9u64 {
                let (entity, window, _rx) = open(cx);
                let id = format!("0199a213-c2a4-7cf5-8f6b-{n:012}");
                let file = format!("/demo/sessions/rollout-date-{id}.jsonl");
                let serialized = entity.update(window, |view, cx| {
                    view.pane_id = 1000 + n;
                    view.cwd = format!("/demo/project-{n}");
                    for (kind, field) in [
                        ("SessionStart", "session_file"),
                        ("UserPromptSubmit", "transcript_path"),
                        ("Stop", "session_file"),
                    ] {
                        let payload = serde_json::json!({
                            "hook_event_name":kind, "session_id":"qa-shared-group", (field):file,
                        });
                        let wire =
                            format!("pebrel-hook/1 source=codex codex_hooks=full\n{payload}");
                        let event = crate::ai_hook::parse_remote_envelope(
                            wire.as_bytes(),
                            Some(view.pane_id),
                        )
                        .unwrap();
                        assert!(view.handle_ai_hook(&event, cx));
                        assert_eq!(
                            view.runtime_agent().unwrap().session_id.as_deref(),
                            Some(id.as_str())
                        );
                    }
                    serde_json::to_vec(&view.session_agent().unwrap()).unwrap()
                });
                snapshots.push((n, id, file, serialized));
            }
            for (n, id, file, serialized) in snapshots.into_iter().rev() {
                let saved: crate::session::AgentSession =
                    serde_json::from_slice(&serialized).unwrap();
                assert_eq!(saved.resume_command(), Some(format!("codex resume {id}")));
                let (entity, window, _rx) = open(cx);
                entity.update(window, |view, cx| {
                    view.pane_id = 2000 + n;
                    view.cwd = format!("/demo/project-{n}");
                    view.restore_agent(saved, cx);
                    assert!(view.recovery_pending());
                    let other =
                        "/demo/sessions/rollout-date-01a079fa-4a9b-7d93-8a4a-4a7a9edaf247.jsonl";
                    for (expected, path) in [(false, other), (true, file.as_str())] {
                        let payload = serde_json::json!({
                            "hook_event_name":"SessionStart", "session_id":"another-shared-group",
                            "session_file":path,
                        });
                        let wire =
                            format!("pebrel-hook/1 source=codex codex_hooks=full\n{payload}");
                        let event = crate::ai_hook::parse_remote_envelope(
                            wire.as_bytes(),
                            Some(view.pane_id),
                        )
                        .unwrap();
                        assert_eq!(view.handle_ai_hook(&event, cx), expected);
                        assert_eq!(view.recovery_pending(), !expected);
                        assert_eq!(
                            view.session_agent().unwrap().session_id.as_deref(),
                            Some(id.as_str())
                        );
                    }
                    assert_eq!(
                        view.runtime_agent().unwrap().session_id.as_deref(),
                        Some(id.as_str())
                    );
                });
            }
            let raw: serde_json::Value =
                serde_json::from_slice(&std::fs::read(&registry).unwrap()).unwrap();
            let rows = raw["sessions"].as_array().unwrap();
            assert_eq!(rows.len(), 9);
            for n in 1..=9u64 {
                let id = format!("0199a213-c2a4-7cf5-8f6b-{n:012}");
                let row = rows.iter().find(|row| row["id"] == id).unwrap();
                assert_eq!(row["cwd"], format!("/demo/project-{n}"));
            }
        });
    }

    #[test]
    fn thread_footer_belongs_below_the_codex_composer() {
        let prompt = "› Ask Codex to do anything";
        let id = "01a079fa-4a9b-7d93-8a4a-4a7a9edaf247";
        for hint in [
            "",
            "\n  ? for shortcuts",
            "\n  ? for shortcuts      ⚠ 1 warning",
            "\n  ← for agents · ? for shortcuts",
            "\n  ← for agents · ? for shortcuts                      ⚠ 1 warning · f2 to view",
        ] {
            assert_eq!(displayed_thread_id(&format!("{prompt}\n\n  {id}{hint}\n")), Some(id));
        }
        assert_eq!(displayed_thread_id(&format!("{prompt}\nmodel · 80% left")), None);
        for screen in [
            format!("{id}\n{prompt}"),
            format!("shell$\n{id}"),
            format!("{prompt}\n{id}\nnext shell command"),
            format!("{prompt}\n{id}\n← for agents · user output"),
            format!("› user-supplied draft\n{id}"),
        ] {
            assert_ne!(displayed_thread_id(&screen), Some(id));
        }
    }
    #[cfg(feature = "gpui-test-support")]
    #[gpui::test]
    fn checkpoint_tracks_the_visible_codex_thread_after_new(cx: &mut gpui::TestAppContext) {
        use crate::gpui_shell::terminal::view::startup_tests::{feed, open};

        let old = "01a079fa-4a9b-7d93-8a4a-4a7a9edaf247";
        let new = "01a079f7-7e36-7232-882b-f06d3bde9df8";
        let record = |id: &str| {
            let meta = serde_json::json!({"type":"session_meta","payload":{"id":id,
                "source":"cli","thread_source":"user"}});
            format!("12\t5\t/tmp/sessions/rollout-x-{id}.jsonl\t{meta}\n")
        };
        let single = record(old);
        let pair = format!("{single}{}", record(new));
        let (view, window, _rx) = open(cx);
        window.update(|_, cx| {
            view.update(cx, |view, cx| {
                view.running_program = Some("codex".into());
                view.apply_codex_rollouts(CodexRollouts::from_test_records(&single), cx);
                assert_eq!(view.session_agent().unwrap().session_id.as_deref(), Some(old));
                let footer = format!(
                    "› Ask Codex to do anything\r\n\r\n  {new}\r\n← for agents · ? for shortcuts"
                );
                feed(view, footer.as_bytes());
                // A result started before /new can still contain only the old file.
                view.apply_codex_rollouts(CodexRollouts::from_test_records(&single), cx);
                let stale = view.session_agent().unwrap();
                assert!(stale.session_id.is_none() && stale.session_file.is_none());
                assert!(view.ai_session_save_pending());
                assert!(view.runtime_agent().unwrap().session_id.is_none());
                view.apply_codex_rollouts(CodexRollouts::from_test_records(&pair), cx);
                assert_eq!(view.session_agent().unwrap().session_id.as_deref(), Some(new));

                feed(view, b"\x1b[2J\x1b[Hno native ID in this screen");
                view.apply_codex_rollouts(CodexRollouts::from_test_records(&pair), cx);
                let unknown = view.session_agent().unwrap();
                assert_eq!(unknown.source, "codex");
                assert!(unknown.session_id.is_none());
                assert!(unknown.session_file.is_none());

                view.apply_codex_rollouts(CodexRollouts::from_test_records(&single), cx);
                view.recovery.awaiting_confirmation = true;
                feed(view, format!("\x1b[2J\x1b[H{footer}").as_bytes());
                view.apply_codex_rollouts(CodexRollouts::from_test_records(&single), cx);
                assert_eq!(view.session_agent().unwrap().session_id.as_deref(), Some(old));
                assert!(view.recovery.awaiting_confirmation);
                feed(view, b"\x1b[2J\x1b[Hno native ID in this screen");
                view.apply_codex_rollouts(CodexRollouts::from_test_records(&pair), cx);
                assert_eq!(view.session_agent().unwrap().session_id.as_deref(), Some(old));
            });
        });
    }

    #[cfg(feature = "gpui-test-support")]
    #[gpui::test]
    fn antigravity_presence_probe_populates_runtime_and_durable_identity_and_tracks_switches(
        cx: &mut gpui::TestAppContext,
    ) {
        use crate::gpui_shell::terminal::view::startup_tests::open;

        let first = "01a079fa-4a9b-7d93-8a4a-4a7a9edaf247";
        let second = "01a079f7-7e36-7232-882b-f06d3bde9df8";
        let third = "01a079f8-7e36-7232-882b-f06d3bde9df9";
        let lock_line = |pid: u32, id: &str| {
            format!(
                "{pid}\t10\t/home/user/.gemini/antigravity-cli/presence/{id}.lock\tantigravity_presence\n"
            )
        };
        let (view, window, _rx) = open(cx);
        window.update(|_, cx| {
            view.update(cx, |view, cx| {
                // 1. Interactively launched bare `agy` starts without a session ID.
                view.running_program = Some("antigravity".into());
                assert!(view.ai_session_save_pending());
                assert_eq!(view.runtime_agent().unwrap().session_id, None);
                assert_eq!(view.session_agent().unwrap().session_id, None);

                view.apply_antigravity_presence(
                    AntigravityPresence::from_test_records(&lock_line(32656, first)),
                    cx,
                );
                assert!(!view.ai_session_save_pending());
                assert_eq!(view.runtime_agent().unwrap().session_id.as_deref(), Some(first));
                assert_eq!(view.session_agent().unwrap().session_id.as_deref(), Some(first));
                assert!(!view.runtime_agent().unwrap().hook_seen);

                for title in ["Initial conversation", "Renamed conversation"] {
                    let presence = AntigravityPresence::from_test_records(&lock_line(32656, first))
                        .with_annotation(|id| {
                            assert_eq!(id, first);
                            Some(title.to_owned())
                        });
                    view.apply_antigravity_presence(presence, cx);
                    assert_eq!(view.agent_activity.task_title(), Some(title));
                }

                // 2. Ambiguity clears a probe-only identity, but preserves a pending cold resume.
                let pair = format!("{}{}", lock_line(32656, first), lock_line(32656, second));
                let ambiguous = AntigravityPresence::from_test_records(&pair)
                    .with_annotation(|_| panic!("ambiguous presence must not read an annotation"));
                view.apply_antigravity_presence(ambiguous, cx);
                assert_eq!(view.agent_activity.task_title(), None);
                assert_eq!(view.runtime_agent().unwrap().session_id, None);
                assert_eq!(view.session_agent().unwrap().session_id, None);

                // 3. Cold restore waits for confirmation; matching lock confirms & publishes session_id.
                view.seed_ai_session("antigravity".into(), first.into(), cx);
                assert!(view.recovery_pending());
                assert_eq!(view.runtime_agent().unwrap().session_id, None);
                // Mismatched lock or ambiguous locks must not overwrite pending cold restore.
                view.apply_antigravity_presence(
                    AntigravityPresence::from_test_records(&lock_line(32656, second)),
                    cx,
                );
                assert!(view.recovery_pending());
                assert_eq!(view.session_agent().unwrap().session_id.as_deref(), Some(first));
                view.apply_antigravity_presence(AntigravityPresence::from_test_records(&pair), cx);
                assert!(view.recovery_pending());
                assert_eq!(view.session_agent().unwrap().session_id.as_deref(), Some(first));

                view.apply_antigravity_presence(
                    AntigravityPresence::from_test_records(&lock_line(32656, first)),
                    cx,
                );
                assert!(!view.recovery_pending());
                assert_eq!(view.runtime_agent().unwrap().session_id.as_deref(), Some(first));

                // 4. Real hook takes over cleanly; mid-turn probe mismatch is ignored; idle switch updates owner.
                let start_wire = format!(
                    "nebula-hook/1 source=antigravity pane={} event=tool-complete\n{{\"conversationId\":\"{first}\"}}",
                    view.pane_id
                );
                let mut start =
                    crate::ai_hook::parse_remote_envelope(start_wire.as_bytes(), Some(view.pane_id))
                        .unwrap();
                start.agent_pid = Some(32656);
                start.task_title = Some("Previous conversation task".into());
                assert!(view.handle_ai_hook(&start, cx));
                assert!(!view.ai_session_from_probe);

                // Mid-turn (`Working`): a different probed session must be refused.
                view.apply_antigravity_presence(
                    AntigravityPresence::from_test_records(&lock_line(32656, second)),
                    cx,
                );
                assert_eq!(view.runtime_agent().unwrap().session_id.as_deref(), Some(first));

                // Ambiguity cannot erase a hook-confirmed identity.
                view.apply_antigravity_presence(AntigravityPresence::from_test_records(&pair), cx);
                assert_eq!(view.runtime_agent().unwrap().session_id.as_deref(), Some(first));

                // After turn completes (`Done`), switching conversation via `/resume` updates both
                // session identity and hook ownership so subsequent hooks for the new session pass.
                let done_wire = format!(
                    "nebula-hook/1 source=antigravity pane={} event=done\n{{\"conversationId\":\"{first}\",\"terminationReason\":\"model_stop\",\"fullyIdle\":true}}",
                    view.pane_id
                );
                let mut done =
                    crate::ai_hook::parse_remote_envelope(done_wire.as_bytes(), Some(view.pane_id))
                        .unwrap();
                done.agent_pid = Some(32656);
                assert!(view.handle_ai_hook(&done, cx));
                view.title = "Previous native title".into();

                // Foreign PID switch is rejected; matching primary PID succeeds.
                view.apply_antigravity_presence(
                    AntigravityPresence::from_test_records(&lock_line(99999, third)),
                    cx,
                );
                assert_eq!(view.runtime_agent().unwrap().session_id.as_deref(), Some(first));

                view.apply_antigravity_presence(
                    AntigravityPresence::from_test_records(&lock_line(32656, second)),
                    cx,
                );
                assert_eq!(view.runtime_agent().unwrap().session_id.as_deref(), Some(second));
                assert_eq!(view.session_agent().unwrap().session_id.as_deref(), Some(second));
                assert_eq!(view.agent_activity.task_title(), None);
                assert_eq!(view.title, "shell");

                // Next turn hook on the switched conversation is accepted without SessionStart.
                let next_wire = format!(
                    "nebula-hook/1 source=antigravity pane={} event=tool-complete\n{{\"conversationId\":\"{second}\"}}",
                    view.pane_id
                );
                let mut next =
                    crate::ai_hook::parse_remote_envelope(next_wire.as_bytes(), Some(view.pane_id))
                        .unwrap();
                next.agent_pid = Some(32656);
                assert!(view.handle_ai_hook(&next, cx));
                assert_eq!(view.runtime_agent().unwrap().session_id.as_deref(), Some(second));
            });
        });
    }
}
