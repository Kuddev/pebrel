# Synchronized updates must expire even on a busy poller

## Status

Implemented for review while investigating #201.

## Context

A complete DEC 2026 frame commits on its end marker. A silent producer may
leave a frame open. The existing watchdog used to run only after a poll with
neither readiness events nor messages. Readiness does not imply that any new
terminal bytes arrived.

## Evidence

With a nonblocking Unix socket as the local input source, write a prefix, a
begin marker and one more character. Half-close the peer's write side. Each
level-triggered read sees EOF. With the production event loop, VTE and grid,
the prefix was visible but the second character was still absent three seconds
later despite the one-second watchdog. This is a transport regression case,
not evidence of the exact bytes sent by OMP.

## Decision

Check expiration before polling. Observe the stream's existing input offset
to give a batch that made progress one more nonblocking read opportunity when
the deadline has passed. The next poll without input progress can no longer
prevent committing the pending frame. End markers and renewed deadlines still
come from the parser.

## Rejected alternatives

Checking only whether the poll returned a readable event confuses EOF with
progress. Forcing a commit before reading an already queued end marker can
publish an intermediate frame at the read limit. Delaying every wakeup would
also slow ordinary input and output.

## Consequences

No new timer, allocation, thread or byte buffering. No clock read is added to
the path without a deadline. Continuously arriving data can still hit the
parser's size limit. The change does not make unmarked repaints atomic.

## Validation

The Unix regression in [sync_tests.rs](../../../../pebrel_terminal/src/event_loop/sync_tests.rs)
exercises repeated readiness without a second write. Existing tests cover
normal completion, idle timeouts, image markers and split reads.

## Supersedes

None. Preserves the [shared watchdog](2026-10-23-network-synchronized-frames.md).

## Revisit when

The event loop gains a separate ordered timer queue or reports end-of-stream
as a distinct terminal event.
