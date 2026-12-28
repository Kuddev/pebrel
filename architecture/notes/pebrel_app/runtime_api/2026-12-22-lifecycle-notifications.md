# Runtime lifecycle notifications must not republish old pane topology

## Status

Implemented for review while investigating the lifecycle records in #1005.

## Context

An exit needs to wake subscribers immediately, even before the workspace has
assembled its next complete snapshot. A pane can be moving to another window
or waiting for its first published appearance at that point.

## Evidence

The old path recorded a terminal event, cloned the current snapshot, released
the hub lock and called `publish` on that clone. An unrelated exit could consume
a pending move before the new window was present, retiring a live Agent and
creating a false `closed` record. A newly registered Agent could be retired in
the same way. Both sequences reproduce without thread scheduling tricks.

In a separately instrumented ordering test, inserting a newer fourteen-pane
snapshot between the two lock acquisitions made the old snapshot replace it.
This models stale observations, not actual PTY termination; it does not establish
what caused the reported Windows processes to stop.

## Decision

Update the lifecycle list and revision under the original lock. Reconcile
pending delegations and notify subscribers using the same bounded nonblocking
path as before. Only a complete workspace publication can consume a relocation,
update the pane topology, project Agents or infer missing runs.

## Rejected alternatives

Rechecking only the revision does not prevent a stale projection when a move or
registration has not reached the next snapshot yet. Waiting for another GUI
publication would delay genuine exit notifications.

## Consequences

No extra snapshot clone between locks or second live-pane scan. The first
terminal cause still wins, and the next workspace snapshot remains authoritative.
No wire schema, persistence, thread or window behavior change.

## Validation

`runtime_api/tests/pane_lifecycle.rs` covers intervening exits, subscriptions,
register-before-first-snapshot and duplicate causes. Existing relocation and
worker-exit tests protect sequence numbers, active runs and callback delivery.

## Supersedes

None. Extends [snapshot dispatch](2026-12-12-snapshot-dispatch.md).

## Revisit when

If lifecycle events start carrying a complete, ordered topology or the hub
moves to a different snapshot ownership model.
