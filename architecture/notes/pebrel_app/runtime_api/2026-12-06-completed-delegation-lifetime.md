# Retire queued results when their caller disappears

## Status

Implemented; focused production-module checks passed. RuntimeHub integration
regressions await the full application build.

## Context

Issue #83 requires a completed delegated task to return to its original caller.
The worker can finish while that caller is busy, so the result waits in a queue.

## Evidence

Snapshot publication retired unfinished delegations when either endpoint closed
or changed conversation. Completed callbacks were checked only when delivery was
attempted. A caller could disappear and return with its former session ID before
that attempt, allowing an abandoned result to become deliverable again. Until
delivery was attempted, the stale result also occupied callback capacity.

The focused regression retained a queued callback after its caller disappeared.
It passes after applying the same endpoint identity check during publication.

## Decision

Retire queued callbacks alongside unfinished delegations on every published
snapshot. Use the existing endpoint identity matcher. A completed callback needs
only its origin: closing the worker after completion must preserve its result.
Resolve by pane ID so moving the caller between windows preserves delivery.

## Rejected alternatives

- Check only when delivering: an intervening invalid snapshot can be lost.
- Require both endpoints for completed callbacks: closing a finished worker
  would discard a result still waiting for its caller.
- Add an expiry timer: it cannot establish whether a result still has an owner.

## Consequences

An observed caller closure or conversation replacement permanently retires the
queued result. Busy callers retain their results while their identity is valid.
The additional scan is bounded by the existing callback queue limit and uses
borrowed snapshot identities.

## Validation

Ten production-module scenarios using fixture types cover live and closed callers,
replaced sessions, changed providers, changed managed generations, and a managed caller
gaining its first provider session ID. They also distinguish worker retirement
from completed-result retention and verify that restoring a caller cannot revive
an abandoned result. RuntimeHub regressions cover caller replacement/closure
followed by restoration, and worker closure combined with
moving the busy caller to another window before delivery.

## Supersedes

Extends [delegation identity lifetime](2026-12-04-delegation-identity-lifetime.md)
to completed callbacks; unfinished-task retirement keeps its existing contract.

## Revisit when

Completion delivery becomes durable across caller closure or receives a separate
explicit acknowledgement protocol.
