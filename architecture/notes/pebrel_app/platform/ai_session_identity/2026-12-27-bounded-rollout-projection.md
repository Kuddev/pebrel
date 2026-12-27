# Retain only Codex identities between local header reads

## Status

Implemented for Linux and macOS local probes.

## Context

After a thread switch the same foreground client can hold several rollouts.
A failed lookup preserves a previous checkpoint; a complete ambiguous set lets
[the terminal](../../../../../pebrel_app/src/gpui_shell/terminal/view/runtime/codex_checkpoint.rs)
reject it or select the new thread using independent evidence.

## Evidence

Two user metadata lines with 36 KiB of base instructions each fit the individual
reader. Re-encoding both full lines into one 64 KiB helper-style buffer failed
the local lookup before selection. Conversely, skipping a single oversized file
could make the remaining old thread appear unique. Neither outcome required a
change of pane, foreground group or process.

## Decision

[RolloutProbe](../../../../../pebrel_app/src/platform/ai_session_identity.rs) projects
one bounded line at a time. Retain only distinct verified IDs, absolute rollout
paths and optional valid working directories. Bound retained bytes as well as
records examined, including duplicate descriptors. A failed read, invalid JSON
or exceeded bound aborts the snapshot rather than selecting a partial result.
Keep the separate wire limits for guest output, Darwin descriptor enumeration
and Windows helper replies. Do not change the file format or ownership checks.

## Rejected alternatives

Raising the output limit retains unrelated instructions and moves the failure
to a larger number of files. Returning the first matching file confuses an old
conversation with an active one. Neither file order nor cwd proves ownership.

## Consequences

A local lookup may parse more than 64 KiB in total, but does not accumulate
raw headers. It retains the existing per-file bound, record cap and deadline.
In-flight incomplete writes can defer a refresh. A daemon with no pane-owned
file still provides no new identity. No additional I/O runs on the UI thread.

## Validation

Tests cover order reversal, duplicate descriptors, two 36 KiB headers, no
selection hint, a matching hint, an unreadable or oversized sibling, and both
record and retained-byte exhaustion. Existing foreground and alias tests apply.

## Supersedes

None. Extends [thread switching](2026-11-20-codex-thread-switch.md).

## Revisit when

A provider supplies an authoritative per-client identity, or valid individual
headers exceed the single-file limit.
