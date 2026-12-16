# Probing foreground Antigravity conversations via presence locks

## Status

Implemented for pane-owned native handle probes on Windows, Linux, WSL and macOS.

## Context

Antigravity CLI does not emit a `SessionStart` hook when resuming an idle
conversation (`agy --conversation <id>`) or when a user starts bare `agy` and
picks a conversation interactively. Hook callbacks (`PreInvocation`, `Stop`)
only fire after the user sends a prompt. Until then, `TerminalView.ai_session`
remained `None` (so runtime snapshots reported `session_id: null`) and bare
interactive panes saved a source-only `AgentSession` with no ID, preventing
cold-boot restoration.

## Evidence

Live inspection of Antigravity CLI processes across resumed idle panes, bare
interactive sessions and active turns with subagents showed that every live
foreground `agy` process holds exactly one open regular disk file handle at
`~/.gemini/antigravity-cli/presence/<uuid>.lock` matching its active
conversation UUID. Subagents run inside the primary process without opening a
separate presence lock. Switching conversations closes the prior lock and opens
the newly selected `<uuid>.lock`.

## Decision

Extend the existing bounded, pane-owned native identity probe to support
Antigravity alongside Codex, reusing the single persistent Windows probe worker
(framing a 1-byte target selector ahead of the shell PID and creation time),
Linux `/proc`, WSL guest `/proc` and macOS `lsof`:

- Restrict candidate processes to verified pane descendants matching
  Antigravity CLI names (`agy`, `antigravity`, `antigravity-cli`) and, on
  Linux/WSL, the pane environment, process instance and attached controlling
  terminal. On Linux, WSL and macOS, require the candidate to be in the
  terminal's foreground process group. Two CLI jobs can both retain locks
  after only one returns to the foreground. On macOS the kernel's terminal
  device and foreground group are sampled again after `lsof`.
- Accept only regular file handles whose canonical parent matches the
  canonicalized `<home>/.gemini/antigravity-cli/presence` directory and whose
  basename is `<uuid>.lock` (re-verifying `GetFileInformationByHandle` identity
  on Windows without touching the live handle cursor).
- Fail closed whenever more than one distinct presence lock is open: clear only
  probe-derived live identity, never erasing a pending cold-resume target or a
  hook-confirmed session.
- Synchronize between-turn conversation switches (`Idle`/`Done`, matching PID)
  with `AgentActivity`'s Antigravity owner and foreground lease without
  fabricating hook coverage or allowing mid-turn replacement.
- Include `"antigravity"` in `ai_session_save_pending()` so shutdown waits for
  an in-flight identification before persisting `session.json`.

## Rejected alternatives

- Guessing the active conversation from `history.jsonl`, `brain/` mtimes or
  working directory cannot distinguish multiple Antigravity panes sharing one
  project directory.
- Exposing `recovery.target.session_id` directly in `runtime_agent()` before
  live confirmation would conflate a durable restore intent with a verified
  live session and still leave interactively launched bare `agy` panes without
  an ID.

## Consequences

Resumed and interactively selected Antigravity panes publish their live
`session_id` to runtime snapshots and `session.json` within the existing 2-second
probe interval without waiting for a user turn, and in-pane `/resume` switches
stay synchronized with both persistence and subsequent hooks. SSH panes remain
hook-driven because host handle inspection cannot inspect remote processes.

## Validation

- Cross-platform parser, path-boundary, process-name and macOS `lsof` unit
  tests in `session::identity`, `platform::process_snapshot`,
  `platform::ai_session_identity::antigravity` and `macos`.
- Windows native handle-probe integration test in
  `platform::ai_session_identity::windows::tests` verifying CMD/PowerShell
  descendants, read-write sharing without cursor mutation, decoy rejection
  outside `USERPROFILE`, multi-lock ambiguity and recycled-PID rejection.
- Linux `/proc` and WSL guest probe test covering symlinked
  `.gemini/antigravity-cli`, decoy rejection and detached-process exclusion.
- GPUI `TerminalView` regression test covering bare launch, cold-restore
  confirmation, ambiguity handling, mid-turn refusal and between-turn `/resume`
  hook handoff.

## Supersedes

Extends [the reusable Windows probe worker](windows/2026-10-23-reusable-probe-process.md)
and [in-pane thread checkpointing](2026-11-20-codex-thread-switch.md).

## Revisit when

Antigravity CLI emits a guaranteed `SessionStart` (and conversation-switch)
hook on resume and interactive picker selection.
