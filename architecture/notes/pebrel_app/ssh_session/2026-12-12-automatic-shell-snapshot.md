# SSH automatic shell snapshots

## Status
Accepted.

## Context
SSH opens a shell on a time budget shared with hook setup. Explicit management
and WSL also use the remote file planner.

## Evidence
Reading unrelated provider files and invoking Codex before checking the opt-out
spent that budget even on disabled hosts. A conflicting notify command also
prevented reuse of an already installed shell.

## Decision
Read the opt-out first for automatic SSH snapshots. On provider merge failure,
SSH may reuse the shell only when every required asset agrees with its bundled
bytes, digest and version-one ownership receipt. Discard all pending edits.

## Rejected alternatives
Caching a successful bootstrap by host misses later removals and file edits.
Treating an apply failure as a configuration conflict risks starting mixed versions.

## Consequences
Explicit management still reads a full snapshot and reports conflicts. WSL
installation still requires successful provider setup. SSH still falls back
to a plain shell when assets cannot be verified.

## Validation
See scripts/tests/test_remote_hooks.py and pebrel_app/src/ai_hook/remote/tests.rs
for opt-out, discovery, partial edits and ownership conflicts.

## Supersedes
None.

## Revisit when
The shell and provider adapters are installed in separate transactions.
