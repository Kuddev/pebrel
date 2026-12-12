# Runtime snapshot ownership during publication and callback scans

## Status

Accepted.

## Context

The [hook dispatcher](../../../../pebrel_app/src/gpui_shell/workspace/windowing.rs)
publishes the workspace before checking for delegation results. The watchdog
repeats both operations while a caller is busy. Both run on the app thread.

## Evidence

Previously, publishing an unchanged projection and then scanning an empty
queue cloned the old snapshot twice under the hub mutex. With 64 single-pane
tabs in one window this alone copied 128 pane records, 128 tab records and
their owned strings. Moves and removals also built identical live-pane sets.
Every deferred result added a temporary pane-match vector.

## Decision

Within [the hub](../../../../pebrel_app/src/runtime_api.rs), use one set for
move and removal decisions. Compare the fully stamped projection by reference
and return that projection on equality. Preserve lifecycle-only notifications.
Borrow the snapshot separately from the callback queue. Check at most two
matches for ambiguity and process the queue's initial length, moving deferred
results to its tail.

## Rejected alternatives

Skipping projection when the input looks unchanged misses registry changes.
Taking the first matching pane can route a result to another window.
Draining until empty would immediately retry a busy caller indefinitely.

## Consequences

The queue retains its storage between retries. Delivery still rechecks live
input readiness outside the lock. Independent owners, including subscribers,
continue to receive owned snapshots; there is no new shared lifetime.

## Validation

[Publication tests](../../../../pebrel_app/src/runtime_api/tests.rs) cover
buffer reuse, revisions, subscribers, moves and removals.
[Delegation tests](../../../../pebrel_app/src/runtime_api/tests/delegation_submission.rs)
cover ambiguous IDs, mixed readiness, ordered retries and session replacement.

## Supersedes

None.

## Revisit when

Revisit borrowing if delivery becomes asynchronous inside the hub, or if
workspace snapshots are shared across subscribers instead of cloned.
