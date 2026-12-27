# One Codex rollout identity across native hook path fields

## Status
Proposed for #633. Applies after an event has been addressed to a pane.

## Context
The native Codex hook decoder accepts `transcript_path` and the common
`session_file` path field. The event also carries a `session_id` that can
represent a runtime group rather than the thread resumed by Codex.

## Evidence
With only `session_file` and a group ID, the previous decoder kept the file
but assigned the group ID to the event. [Resume](../../../../pebrel_app/src/session/identity.rs)
used the filename instead. A following `UserPromptSubmit` for the same rollout
using `transcript_path` carried a different ID from `SessionStart`; lifecycle
ownership could reject the turn. Reusing the same group in several panes also
collapsed the IDs presented to the history index.

## Decision
Select one field in the [hook decoder](../../../../pebrel_app/src/ai_hook/protocol.rs),
with the explicit transcript taking precedence even if null. A recognized
rollout wins for either spelling. Older `session_file` payloads can also name
an absolute non-rollout JSONL alongside a separate thread ID: retain that pair
for cold restore, but do not let it override a verified foreground rollout.
No file field at all retains the legacy ID-only path. Do not change `notify` thread IDs, other
providers' payloads or identities already saved on disk.

## Rejected alternatives
Changing only the resume command would leave live ownership and indexing
inconsistent. Trusting a group when the supplied file is invalid can introduce
an unrelated resume target. Inferring the original pane of a detached shared
server from a path is not evidence of ownership.

## Consequences
No new I/O, discovery, permissions, persisted format or worker. Native hooks with
an explicitly malformed path can still report activity but not a saved thread.
Correctly addressed events are required; this does not reroute a daemon's event.

## Validation
[Envelope and lifecycle tests](../../../../pebrel_app/src/ai_hook/native_tests.rs)
exercise nine independent synthetic pane contexts with the same group and
alternating path fields, Windows paths, both hook modes, precedence and malformed
fields. [The first run](https://github.com/Kuddev/pebrel/actions/runs/52029084508/job/160871140675)
exposed the legacy `conversation.jsonl` case: requiring rollout filenames for
all file fields prevented submission of the saved resume command. Keep that
existing cold-start regression, ID-only hooks and other providers intact.

## Supersedes
None.

## Revisit when
The provider has a documented thread identifier independent of native paths
or changes the semantics of its group and rollout fields.
