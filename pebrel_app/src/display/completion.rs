//! Legacy completion adapter; ownership rules live in completion_context.

use super::{
    Display, NebulaPaneState, nebula_clear_line, nebula_debug_log, settings, suggest_engine,
};

/// Even an empty or unrecognized saved value masks a script default.
pub(super) fn inline_shell_tab((key, value): (&str, &str)) -> Option<bool> {
    key.trim()
        .eq_ignore_ascii_case("inline_shell_tab")
        .then(|| pebrel_settings::parse_bool(value.trim()).unwrap_or(false))
}

/// The legacy writer replaces the whole file. Preserve an explicit opt-out, but don't
/// manufacture an override that would hide a GPUI script default.
pub(super) fn settings_text(
    accept: super::AcceptKey,
    style: super::CompletionStyle,
    inline_shell_tab: Option<bool>,
) -> String {
    let accept = match accept {
        super::AcceptKey::Right => "right",
        super::AcceptKey::Tab => "tab",
        super::AcceptKey::Both => "both",
    };
    let mut text = format!("accept={accept}\ncompletion_style={}", style.settings_value());
    if let Some(enabled) = inline_shell_tab {
        text.push_str(if enabled { "\ninline_shell_tab=1" } else { "\ninline_shell_tab=0" });
    }
    text
}

#[test]
fn legacy_completion_save_keeps_absence_distinct_from_an_explicit_override() {
    use pebrel_settings::{AcceptKeyName, RawSettings, RuntimeSettings};

    for style in super::CompletionStyle::ALL {
        for (saved, value) in [
            ("ghost=0", None),
            ("inline_shell_tab=0", Some(false)),
            ("inline_shell_tab=", Some(false)),
            ("inline_shell_tab=bogus", Some(false)),
            (" INLINE_SHELL_TAB = Yes ", Some(true)),
        ] {
            let parsed = saved.split_once('=').and_then(inline_shell_tab);
            let text = settings_text(super::AcceptKey::Right, style, parsed);
            let raw = RawSettings::from_text(&text);
            // Model a true Luau default without installing process-wide settings.
            let inherited = RawSettings::from_text(&format!("inline_shell_tab=1\n{text}"));
            assert_eq!(
                RuntimeSettings::from_raw(&inherited).inline_shell_tab,
                value.unwrap_or(true)
            );
            assert_eq!(raw.bool_on("inline_shell_tab"), value);
            let settings = RuntimeSettings::from_raw(&raw);
            assert_eq!(settings.completion_style, style);
            assert_eq!(settings.accept, AcceptKeyName::Right);
            assert_eq!(settings.inline_shell_tab, value.unwrap_or_default());
        }
    }
}

impl Display {
    pub fn toggle_ghost(&mut self) {
        self.nebula_ghost_enabled = !self.nebula_ghost_enabled;
        self.persist_nebula_settings();
        self.pending_update.dirty = true;
    }

    /// Cycle the three completion modes (palette /
    /// keybinding path; the settings page goes through
    /// [`Self::set_completion_style_option`]).
    pub fn cycle_completion_style(&mut self) {
        self.nebula_completion_style = self.nebula_completion_style.cycle();
        self.persist_nebula_settings();
        self.pending_update.dirty = true;
    }

    pub fn set_completion_style_option(&mut self, index: usize) {
        if let Some(style) = settings::COMPLETION_STYLE_OPTIONS.get(index) {
            self.nebula_completion_style = *style;
            self.persist_nebula_settings();
        }
        self.nebula_settings_dropdown = None;
        self.pending_update.dirty = true;
    }

    /// Commit the current line to history (on Enter) and reset the buffer.
    ///
    /// `screen_line` (the input read off the grid, i.e. what the shell's own
    /// editor really contained) wins over the keystroke-reconstructed
    /// `line_buf`: the latter desyncs on cursor motion / completion / history
    /// recall and used to commit spliced garbage like "laudeclaude", which the
    /// hint would then resurface as a command the user never typed.
    pub fn nebula_commit_line(&mut self, state: &mut NebulaPaneState) {
        // On Windows the grid read is the only source that sees tab
        // completions; when it failed (no prompt arrow — cmd/ssh/REPL — or a
        // mid-line edit) the keystroke buffer likely holds spliced garbage,
        // and recording that would resurface it forever as a bogus ghost hint
        // (truncated CJK paths were the visible symptom). Better no history
        // entry than a corrupted one.
        #[cfg(windows)]
        let raw = state.screen_line.clone();
        #[cfg(not(windows))]
        let raw = if state.screen_line.trim().is_empty() {
            state.line_buf.clone()
        } else {
            state.screen_line.clone()
        };
        let line = raw.trim().to_owned();
        nebula_debug_log(format!(
            "input_commit cwd={:?} line={line:?} line_buf={:?} screen_line={:?}",
            state.cwd, state.line_buf, state.screen_line
        ));
        let committed =
            if line.is_empty() { state.line_buf.trim().to_owned() } else { line.clone() };
        if line.is_empty() {
            state.completion_submitted(&state.line_buf.clone());
        } else {
            state.record_completion_command(&mut self.nebula_history, &raw);
        }
        // Kept for CommandStart (OSC 133;C): by the time it arrives from the
        // PTY these buffers are already cleared, so the program identity for
        // the tab icon has to be captured here. Fall back to the keystroke
        // buffer so the icon still resolves when the grid read failed. Agent
        // parsing also understands package runners such as npx/uvx.
        state.last_committed = committed;
        if state.running_program.as_deref().and_then(crate::ai_agents::AgentKind::parse).is_some() {
            state.agent_activity.input_sent();
        } else if let Some(agent) =
            crate::ai_agents::AgentKind::parse_command(&state.last_committed)
        {
            state.running_program = Some(agent.slug().to_owned());
            state.command_started = Some(std::time::Instant::now());
            state.agent_activity.begin_command(true);
            state.awaiting_input = false;
            state.finished_unseen = false;
            state.needs_attention = false;
        }
        nebula_clear_line(state);
    }

    /// Feed the shared directory model from an authoritative shell report.
    pub fn nebula_report_cwd(&self, state: &mut NebulaPaneState, cwd: &str) -> bool {
        if state.cwd == cwd {
            return false;
        }
        state.cwd = cwd.to_owned();
        if state.suggest_env.is_this_machine() {
            self.directory_history.record(cwd);
        }
        true
    }

    /// Recompute the inline ghost-text suggestion. `line_override` carries the
    /// grid-read input on Windows (the authoritative screen truth); when `None`
    /// the keystroke-tracked `line_buf` is used (other platforms). A whole
    /// previous command sharing the prefix wins (fish-style history hint);
    /// otherwise the final token gets path completion against the shell-reported
    /// cwd. Cached on `cwd\0buffer` so disk is only touched when the line
    /// changes — not every frame.
    pub(super) fn nebula_update_suggestion(
        &mut self,
        state: &mut NebulaPaneState,
        line_override: Option<String>,
    ) {
        if self.nebula_completion_style != super::CompletionStyle::Hybrid {
            state.completion_popup_requested = false;
        }
        suggest_engine::suggest_update(
            &suggest_engine::SuggestSources {
                history: suggest_engine::HistorySource::Borrowed(&self.nebula_history),
                directories: &self.directory_history,
                commands: Some(self.nebula_commands),
                enabled: self.nebula_ghost_enabled,
                style: self.nebula_completion_style.active_style(state.completion_popup_requested),
            },
            state,
            line_override,
        );
        if state.completion_popup_requested && state.completion_selected.is_none() {
            state.completion_popup_move(1);
        }
    }
}
