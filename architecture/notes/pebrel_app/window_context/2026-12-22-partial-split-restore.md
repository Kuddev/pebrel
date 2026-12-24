# Keep saved leaf identity when a legacy split fails to reopen

## Status

Implemented for review in the legacy window adapter, not the GPUI startup path.

## Context

A saved tab names its focused pane by depth-first leaf index. Each leaf may
also own an independent conversation. A failed secondary shell launch collapses
its parent split, so surviving live leaves no longer have the saved indices.

## Evidence

For saved leaves A, B and C, failing to start B yielded live leaves A and C.
Zipping the two traversals sent B's resume command to C, even if C had no ID.
Looking up saved index 2 in the live tree also focused A instead of C.

## Decision

The [legacy snapshot adapter](../../../../pebrel_app/src/window_context/session_snapshot.rs)
records one slot at each spawn attempt, before collapsing the tree. Use that
same slot for focus and for the optional conversation. A failed target gets no
command. Missing pane focus falls back to the first pane. Record the selected
tab at append time too: a skipped tab must not shift focus onto a later one.
SSH owns the first pane's input, while a profile command can own every split
through `spawn_pane_for_profile`. Never submit a resume command to those panes.

## Rejected alternatives

A working directory is not an identity: sibling panes may intentionally share
one. Inserting dummy terminals to preserve indices would add unwanted panes.

## Consequences

The mapping borrows the snapshot only during restoration. It neither persists
new data nor changes the default GPUI adapter or command construction.

## Validation

The adapter tests cover a failed middle split, identical directories, missing
conversation IDs, plain panes, inherited profile commands, SSH seed exclusion,
and missing or out-of-range focus. A synthetic
four-leaf replay varied spawn failures, agent presence, focus and resume mode.
This does not establish the cause of a shared-background identity mismatch.

## Supersedes

None.

## Revisit when

The legacy adapter is retired or snapshots acquire stable, independently
restorable pane identifiers.
