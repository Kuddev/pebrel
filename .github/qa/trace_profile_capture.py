"""Instrument only the disposable macOS diagnostic build. Never write user text."""
from pathlib import Path

ROOT = Path('nebula_app/src')
VIEW = ROOT/'gpui_shell/terminal/view'
PROFILE = ROOT/'session/codex_profile.rs'
CALL = 'crate::session::codex_profile::fixture_trace'
ARGS = '&self.suggest.line_buf, &self.suggest.screen_line, &self.suggest.last_committed, self.active_codex_profile.as_deref()'


def insert(path, anchor, stage, after=False):
    text=path.read_text()
    if text.count(anchor)!=1:
        raise ValueError(f'{path}: expected one {stage} anchor')
    stmt=f'\n        {CALL}("{stage}", {ARGS});\n'
    path.write_text(text.replace(anchor, anchor+stmt if after else stmt+anchor))


def instrument():
    with PROFILE.open('a') as f:
        f.write(r'''
pub(crate) fn fixture_trace(stage: &str, mirror: &str, screen: &str, submitted: &str, active: Option<&str>) {
    use std::io::Write;
    let Some(path) = std::env::var_os("PROFILE_CAPTURE_TRACE") else { return };
    fn classify(s: &str) -> &'static str {
        match s.trim() {
            "" => "empty", "codex -p qa-work" => "exact", "codex" => "bare",
            v if v.contains("codex -p qa-work") => "contains",
            v if v.starts_with("codex") => "prefix", _ => "other",
        }
    }
    if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(path) {
        let _ = writeln!(f,"{}\t{}\t{}\t{}\t{}", stage,classify(mirror),classify(screen),classify(submitted),active == Some("qa-work"));
    }
}
''')
    insert(VIEW/'completion.rs','        if command_already_active && !native_submission {','enter')
    insert(VIEW/'completion.rs','            // Input belongs to the foreground command, not a new shell submission.','foreground-input')
    insert(VIEW/'completion.rs','        suggest::commit_line(&mut self.suggest);','before-select')
    insert(VIEW/'completion.rs','        suggest::commit_line(&mut self.suggest);','after-select',True)
    insert(VIEW/'runtime.rs','        self.active_codex_profile = None;','clear')
    insert(VIEW/'runtime.rs','        self.interactive_login =\n            crate::ssh::ssh_destination(&self.suggest.last_committed).is_some();','classified')
    insert(VIEW/'agent_activity.rs','        let target = event.session_id.as_ref().filter(|_| !keep_native_identity).map(|id| {','hook-identity')
    insert(VIEW/'runtime/codex_checkpoint.rs','        log::debug!("agent session identity from active rollout: pane={}", self.pane_id);','native-identity')


if __name__=='__main__':
    instrument()
