# Check mouse ownership after a ready output turn

## Status
Proposed for local PTY input in #1005. Not a diagnosis of the reported mass closure.

## Context
Keys should be written before draining a busy output stream. Encoded mouse
reports differ: the very next output can disable tracking, change encoding or
invalidate the coordinates. Both directions can be ready in one poll. A pending
resize is another such invalidation, even if the child has stopped writing.

## Evidence
The previous worker checked mouse generation at write time but wrote the whole
queue before parsing ready output or applying a pending resize. A press or motion
thus passed the check with the old generation even when the invalidation had
already reached the controller. Literal typed bytes can resemble mouse reports.

## Decision
The [local writer](../../../../pebrel_terminal/src/event_loop/writer.rs) services
the ordinary prefix immediately. When a read or resize is due, pause at the
first tagged report without moving its offset or the following messages. The
[poll loop](../../../../pebrel_terminal/src/event_loop.rs) resumes that queue
following one normal output turn, not following a WouldBlock, interrupt or
child-exit notification. Sample the current tracking state only at dispatch.
An already-started escape sequence is still completed after a generation change.

## Rejected alternatives
Reading to exhaustion first would delay interactive input during a redraw flood.
Skipping over the report to write later keys reorders application input. Parsing
the queued text would confuse literal input or paste with application events.

## Consequences
There is no extra poll or allocation, and no grid lock for ordinary input. The
scope is output negotiated in the serviced batch, not unread bytes in a later
batch or bytes already accepted by an OS pipe. Standalone transports retain
their protocol. No change to term mode negotiation or PTY size authority.

## Validation
[Real PTY tests](../../../../pebrel_terminal/src/event_loop/sync_tests.rs) check
same-turn resize, ordinary redraw, re-enable, motion downgrade and encoding
change, leading and trailing keys, literal lookalikes and partial wheel batches.

## Supersedes
None. Extends [queued reports](2026-12-27-queued-mouse-reports.md) to same-turn
output and geometry.

## Revisit when
The PTY reader and writer no longer share a worker or output-turn budget.
