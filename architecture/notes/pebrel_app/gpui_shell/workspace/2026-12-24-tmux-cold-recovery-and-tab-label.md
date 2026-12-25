# Cold-restart tmux recovery and tab label preservation

## Status

Accepted for implementation.

## Context

When Pebrel closed while a terminal pane was attached to `tmux` (either over SSH or in a local/WSL shell), `snapshot_session` persisted `AgentSession` (for example Claude Code observed via `remote_tmux.py` or hooks) into `session.json`, while `ResumeTarget` remained memory-only. On reopen, `restore_tab_at` opened a fresh outer shell with `resume_target: None` and injected `claude --resume` into that outer shell, detaching the AI session from `tmux`. Non-custom tab labels could also be lost when a cold-restored shell had not yet emitted a new title or when the old `tmux` session was gone.

## Evidence

- `pebrel_app/src/gpui_shell/workspace/session_recovery.rs` hardcoded `resume_target: None` on cold SSH restore and called `restore_agent` for any saved `AgentSession`.
- `pebrel_app/src/gpui_shell/terminal/view/startup_command.rs` (`session_agent`) returned `ai_session` / `running_program` without checking whether a multiplexer client owned the pane.
- `pebrel_app/src/ssh_session/resume.rs` (`ResumeTarget`) was not serializable and was only populated by the SSH monitor loop, with no local/WSL equivalent.

## Decision

1. Make `ResumeTarget` serializable and add optional `tmux` and `restored_label` fields to `LayoutSession::Pane` (additive on v4).
2. Suppress `session_agent()` whenever `has_active_tmux()` is true (SSH `multiplexer_client` / `resume_target` or local/WSL `local_tmux_target`), so inner AI sessions are never resumed in the outer shell.
3. Add bounded local/WSL `tmux` probing (`ssh_session::probe_local`) using the pane's `PaneExecContext` and `discover.sh` endpoint discovery.
4. On cold restore, always attempt to re-attach `tmux` when a valid `ResumeTarget` was saved (independent of `resume_ai`); if the `tmux` session no longer exists, the `session_created:pid` guard fails closed and falls back to the ordinary shell without launching an outer AI session.
5. Preserve `custom_name` on tabs and panes as before, and persist `restored_label` when `custom_name` is absent, displaying it on reopen until the restored shell reports a new title or directory.

## Rejected alternatives

- Re-launching `claude --resume` in the outer shell when `tmux` is missing: violates the requirement to stay in the ordinary shell rather than pulling inner `tmux` tasks out into the outer shell.
- Running a continuous 2-second `tmux` screen/title/hook poll for local/WSL panes: unnecessary for cold-restart attachment and adds background process overhead.

## Consequences

- Existing v4 `session.json` files without `tmux` or `restored_label` continue to deserialize with `None`.
- Recipe exports clear `tmux` and `restored_label` alongside `agent` so templates remain portable.
- Windows native hosts without WSL do not run POSIX `tmux` probes.

## Validation

- `session::tests::pane_tmux_and_restored_label_round_trip_on_v4`
- `ssh_session::resume::local::tests::parses_default_or_unique_discovered_endpoint_and_rejects_ambiguity`
- `gpui_shell::terminal::view::startup_tests::tmux_recovery::active_tmux_suppresses_outer_agent_snapshot_for_ssh_and_local`
- `gpui_shell::terminal::view::startup_tests::tmux_recovery::restored_tab_label_survives_until_shell_reports_new_title_or_cwd`

## Supersedes

None.

## Revisit when

Local/WSL panes require live inner-pane AI hook routing and screen observation parity with SSH `remote_tmux.py`.
