# Worker exit before a delegated result

## Status
Accepted.

## Context
A worker may exit without a provider completion. The caller can still be
running and unable to accept a callback when the exit is observed.

## Evidence
Removing pending entries on identity loss released the worker slot silently.
PTY exit can also republish a snapshot containing the previous live worker.

## Decision
Reconcile the registry and PTY lifecycle with the published identities. Only
confirmed termination of a submitted task generates a failure. Consume the
pending entry under the same hub lock as normal completion and use the same
bounded callback queue. Check the original caller before enqueuing and at
delivery. A failed write withdraws any callback queued during that write.

## Rejected alternatives
Waiting for another hook can strand a task permanently. A missing projection
alone cannot prove a process exited. Forwarding arbitrary close reasons would
put external text in the instruction part of the callback.

## Consequences
The first terminal result wins. A busy caller receives it after settling.
Closed or replaced callers, and work that never reached submission, get none.

## Validation
See pebrel_app/src/runtime_api/tests/delegation_submission.rs for PTY exits,
registry closure, replacement, late answers, busy callers and failed writes.

## Supersedes
None.

## Revisit when
Providers supply durable task IDs and an independently acknowledged result channel.
