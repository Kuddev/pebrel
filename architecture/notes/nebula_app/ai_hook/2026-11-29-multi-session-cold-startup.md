# Multi-session cold startup recovery and Windows hook transport

## Status

Implemented on 2026-11-29. The 2.6.4 backport passed all five native jobs on
2026-12-01 in [run 46543143227](https://github.com/Kuddev/pebrel/actions/runs/46543143227).

## Context

When restoring workspaces with ~15-20+ terminal tabs carrying saved AI sessions on Windows,
several restored sessions either remained idle on a bare shell prompt or lost their live
`SessionStart` hook identity and subsequently degraded to `session_id = None` on the next
checkpoint.

## Evidence

Live capture of a 21-tab cold boot (18 restored `pwsh` tabs + agent CLIs) showed four
compounding failure modes:

1. All restored tabs submitted their agent resume commands as soon as each shell printed a
   prompt, launching a burst of agent CLIs and hooks in the same second under heavy CPU/NTFS
   contention.
2. `TerminalView::flush_pending_shell_command` delegates to `runtime_prompt`, which writes
   the command text without Enter, installs `pending_runtime_submit`, sets `command_started`,
   and sets `running_program`. `reconcile_shell_activity` and `apply_activity_evidence` did
   not guard on `pending_runtime_submit` and treated the absence of a child process after 3s
   as an agent exit. Under multi-tab cold-start contention (where shells took 10-17s before
   spawning the CLI), `clear_foreground_agent_state` cleared `pending_runtime_submit = None`
   (permanently dropping the deferred Enter key) and called `recovery.command_ended()`.
3. `nebula_app/src/ai_hook/windows.rs` kept only a single `CreateNamedPipeW` instance active
   and synchronously ran `parse_envelope` (including up to 200ms of bounded disk scanning for
   Antigravity subagent isolation) and `nearest_agent_ancestor` before creating the next
   instance. Meanwhile `pebrel_hook` retried for only `20 * 5ms = 100ms` before exiting with
   `Outcome::PipeUnavailable`, dropping 5 of 6 simultaneous same-second `SessionStart` hooks.
4. `subagent_registered_in_brain` called `probe_regular_under_root` for every directory entry,
   re-walking all ancestors of the already-verified `brain_root` on every iteration.

## Decision

1. **Protect deferred submit and cold-start windows in process-tree reconciliation**
   ([`runtime.rs`](../../../../nebula_app/src/gpui_shell/terminal/view/runtime.rs)):
   - Skip `reconcile_shell_activity` and `apply_activity_evidence` while
     `pending_runtime_submit`, `pending_shell_command`, or `recovery.preparing()` is active,
     matching `TermEvent::CommandDone` and `prompt_restored`.
   - Record `runtime_submit_sent_at` when `flush_pending_runtime_submit` actually writes Enter
     and track `command_child_observed` once a child process or hook is observed.
   - Keep immediate exit on `evidence.primary_present == Some(false)` and after a child
     process has been observed; require a bounded grace (`30s` during unconfirmed cold
     recovery, `10s` for other unobserved agent launches) before inferring exit solely from
     the absence of a child process.
2. **Make the Windows named-pipe hook transport concurrent and decoupled**
   ([`ai_hook/windows.rs`](../../../../nebula_app/src/ai_hook/windows.rs)):
   - Maintain 8 simultaneously armed `FILE_FLAG_OVERLAPPED` listening pipe instances plus up
     to 24 concurrent overlapped readers with a 1s per-reader deadline on `pebrel-ai-pipe`,
     re-arming each listening slot immediately on accept and cancelling pending I/O cleanly
     before freeing handles on shutdown.
   - Capture both `client_pid` and its nearest AI CLI ancestor (`nearest_agent_ancestor_live`)
     on connect before queuing `(bytes, owner)` through a bounded `sync_channel(256)` to a
     dedicated `pebrel-ai-parse` thread, so short-lived write-only helpers keep their verified
     `agent_pid` even behind slow parser probes and `Server::drop` cancels any queued backlog
     immediately via `StopSignal`.
   - Preserve `PIPE_ACCESS_INBOUND` write-only compatibility with older `pebrel-hook` binaries.
3. **Distinguish transient pipe busy from missing host in `pebrel_hook`**
   ([`nebula_hook/src/main.rs`](../../../../nebula_hook/src/main.rs)):
   - Retry `ERROR_PIPE_BUSY` (`231`) / `WouldBlock` / `Interrupted` with bounded backoff up
     to `1000ms` (inside `FORWARD_TIMEOUT = 2s`), while keeping the `100ms` cap for missing
     endpoints (`NotFound` / `ConnectionRefused`).
4. **Avoid redundant ancestor re-walks during Antigravity brain scans**
   ([`regular_file.rs`](../../../../nebula_app/src/platform/regular_file.rs),
   [`native_events.rs`](../../../../nebula_app/src/ai_hook/native_events.rs)):
   - Verify `is_dir_and_ancestors_no_symlink(brain_root)` once per probe and use
     `probe_regular_under_verified_root` for each directory entry while retaining all
     per-segment and leaf symlink/reparse-point checks.
5. **Stagger background agent resume submissions on multi-tab restore**
   ([`session_recovery.rs`](../../../../nebula_app/src/gpui_shell/workspace/session_recovery.rs),
   [`startup_command.rs`](../../../../nebula_app/src/gpui_shell/terminal/view/startup_command.rs)):
   - Create all tabs and `SessionRecovery` targets synchronously so snapshots remain intact
     from millisecond zero; submit the active tab's agent immediately, space background agent
     submissions by `250ms`, and release a tab's stagger immediately if the user focuses it.

## Rejected alternatives

- **Deferring tab creation itself during `try_restore_session`**: an early checkpoint,
  `publish_runtime_snapshot`, or window close before deferred tabs were inserted would
  overwrite `session.json` with a truncated tab list.
- **Switching Windows pipes to `PIPE_ACCESS_DUPLEX` with an explicit ACK**: breaks wire
  compatibility with older `pebrel-hook.exe` / `nebula-hook.exe` helpers that open the pipe
  write-only.
- **Disabling process-tree exit reconciliation for agents**: would reintroduce stuck running
  badges when an agent exits inside an unintegrated shell without `OSC 133;D` or `SessionEnd`.
- **Expanding `ProbeWorker` into an unbounded thread pool**: risks disk thrash and breaks
  the bounded fail-closed contract in
  [`2026-11-13-antigravity-subagent-isolation.md`](2026-11-13-antigravity-subagent-isolation.md).

## Consequences

- Multi-tab restores remain crash-safe for `session.json` snapshots while avoiding
  simultaneous CLI/hook bursts.
- Windows hook delivery adds one long-lived parser thread (`pebrel-ai-parse`) alongside
  `pebrel-ai-pipe`, with clean teardown via `ai_hook::shutdown()`.
- No new Cargo dependencies or persisted schema changes.

## Validation

- `gpui_shell::terminal::view::runtime::activity_probe_tests::pending_runtime_submit_and_cold_recovery_survive_early_process_absence`
- `gpui_shell::workspace::session_recovery::cold_start_tests::multi_tab_restore_runs_active_tab_immediately_and_staggers_background_agents`
- `ai_hook::windows::tests::burst_clients_never_fail_while_parser_is_slow`
- `ai_hook::windows::tests::stalled_client_does_not_block_other_clients_or_shutdown`
- `ai_hook::windows::tests::exited_client_behind_slow_parser_keeps_its_agent_ancestry`
- `ai_hook::windows::tests::shutdown_cancels_queued_parser_backlog_without_draining_it`
- `process_tree::tests::live_ancestor_lookup_refreshes_fresh_cache_when_pid_is_missing`
- `nebula_hook::tests::busy_pipe_retries_longer_than_missing_endpoint`
- Existing `ai_hook::native_events::subagent_tests` and `platform::regular_file::tests` suites.

## Supersedes

None.

## Revisit when

Windows ConPTY startup latency or Antigravity's external hook payload changes eliminate
local `brain` directory probing during `SessionStart`.
