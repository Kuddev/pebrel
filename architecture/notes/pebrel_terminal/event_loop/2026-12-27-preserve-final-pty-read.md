# Preserve a successful PTY read when the next read fails

## Status
Proposed for the local PTY worker. Not a diagnosis of the input delays in #113.

## Context
A worker can collect several nonblocking reads before it obtains the grid lock.
A Linux controller can deliver a child's last line and immediately report EIO on
hangup. A second read error does not invalidate the first successful read.

## Evidence
A real raw Linux PTY returned a short UTF-8 prefix before EIO. Reserving the grid
through the second read dropped the entire prefix before recording or parsing.
Without contention the prefix reached the grid but the error bypassed its wakeup.

## Decision
The [reader](../../../../pebrel_terminal/src/event_loop.rs) records a terminal
read error until already-consumed bytes have gone through the ordinary recording,
parser and synchronized-update wake logic. Return that same error immediately
afterwards. Retain the original caller's platform-specific hangup handling.

## Rejected alternatives
Returning only a successful count hides a one-time transport error. Retrying an
error until more data arrives can spin on a closed PTY. Directly painting the
prefix would bypass the normal parser and synchronized-update contract.

## Consequences
No extra read on failure, new buffer, additional wake on empty errors, or change
to the per-turn byte budget. This protects delivered bytes, not output that was
never available to the reader.

## Validation
[Real PTY tests](../../../../pebrel_terminal/src/event_loop/sync_tests.rs) cover
both lock orderings, UTF-8 cells, exact recorded bytes, preservation of EIO and
one wake across a repeated hangup. The failure shape is Linux-specific; normal
ConPTY EOF is not assumed to produce EIO.

## Supersedes
None. Extends [the bounded reader](2026-12-27-enforce-read-budget.md).

## Revisit when
The transport exposes data and termination as one atomic record.
