# First alternate-screen frame during a primary preview

## Status

Proposed fix for a reproducible geometry mismatch related to #109.

## Context

Local and SSH transports can preview a primary grid resize while the child
continues to address the committed PTY. A screen switch can occur mid-read.

## Evidence

With an 80×24 PTY and a 40×12 preview, the old screen switch copied the
preview dimensions. A status write at row 24, column 79 was clamped to row 12,
column 40. Restoring the dimensions later cannot recover the original address.

A second path previously promoted a preview into a PTY resize. For example,
queuing a real 25-column resize followed by a 30-column grid preview before
an output burst drained sent 30 to the child. Returning to 25 then required no
commit from the view, leaving the producer at the wrong width.

## Decision

The local queue coalesces commits and previews separately. Apply the newest
commit at the stream boundary and keep at most one newer preview for the
next drain. The input-during-output test now asserts that the PTY receives 25,
not the uncommitted 30. It still checks input order and old-coordinate writes.

Both transports supply the committed size with the selected grid size.
[`Term`](../../../../pebrel_terminal/src/term/screen.rs) retains it during a
preview and restores it before copying the cursor on alternate entry. A full
resize clears this state even when its dimensions match the preview.

## Rejected alternatives

Waiting for the next resize or checking the mode after a read misses a repaint
in the same packet as DECSET 1049.

## Consequences

An interrupted preview incurs one resize at screen entry. The ordinary byte
path needs no mode check. SSH stream geometry follows PTY commits.

## Validation

[Synthetic SSH tests](../../../../pebrel_app/src/ssh_session/lifecycle/tests.rs)
cover the first frame, incremental scrolling and a commit before entry.
[Local PTY tests](../../../../pebrel_terminal/src/event_loop/sync_tests.rs)
exercise prequeued resizes and verify the status row as well as movement of
the scroll region immediately above it.

## Supersedes

The timing of geometry restoration in the [preview policy](../event_loop/2026-12-22-local-alternate-screen-preview.md).

## Revisit when

Primary previews can render without changing the parser's grid dimensions.
