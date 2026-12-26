# Reconcile the resume index with Codex rollout metadata

## Status
Proposed for the historical session selection path in #633.

## Context
A past hook can leave the wrong project in `ai_sessions.json`. The history
picker combines this index with local rollouts. It used the first payload with
a `cwd`, even if that was a turn rather than session metadata. Multiple files
for one ID could also produce duplicate resume targets. The scanner ignored
`CODEX_HOME`, unlike hook setup and native probing.

## Evidence
A local replay with temporary homes, two project names and a stale index entry
selected an unrelated turn's cwd. With a custom home it kept the stale project
instead of reading the available native file. A conflicting ID and a guardian
thread also remained actionable as ordinary history.

## Decision
Use the [shared local home](../../../../pebrel_app/src/platform/dirs.rs) and the
[existing metadata ID contract](../../../../pebrel_app/src/session/identity.rs).
[History](../../../../pebrel_app/src/ai_sessions.rs) merges by provider and ID
before applying recency from the registry. Break native ties deterministically.
Only a session header supplies a native directory. Reject a contradictory
thread or an explicit subordinate thread together with its stale index entry.
Keep legacy headers without an ID and hook-only sessions. The read budget
remains the first 64 KiB of at most the requested number of files.

## Rejected alternatives
Updating old index files in place would infer ownership of live terminals from
historical paths. Scanning extra files until a page is full would remove the
picker's bound on I/O when many records are rejected.

## Consequences
A page can have fewer rows after filtering. This does not assign a shared
background process to a pane, change a session snapshot or rewrite history.

## Validation
Temporary-file tests exercise duplicate rollouts, stale hook projects, guardian
and subagent exclusions, disagreement with the filename, legacy headers and
resume/fork commands. Isolated replays cover default and custom homes.

## Supersedes
None.

## Revisit when
Codex changes its thread metadata contract or provides a native history index.
