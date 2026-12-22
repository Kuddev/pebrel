# A delayed close must retain the identity of its approved targets

## Status

Implemented for review during the #1005 investigation.

## Context

A tab may exit after a menu opens but before the close command runs. A regular
window also waits for session identities before its final save. While the wait
is pending, the workspace can gain a tab or split, or replace a terminal.

## Evidence

In a controlled replay of the close handlers, removing the preceding tab made
the original index refer to a different tab containing five terminals. The
old callback sent all five a shutdown request. The busy check was too late:
it received the wrong target. The window callback also requested removal after
an unapproved terminal appeared, even with an unchanged terminal count.
Neither reproducer establishes the cause of the original fourteen closures.

## Decision

The [tab command](../../../../../pebrel_app/src/gpui_shell/workspace/tab_menu.rs)
resolves the captured runtime tab ID at activation, and does nothing if that
ID has disappeared. The [window callback](../../../../../pebrel_app/src/gpui_shell/workspace/closing.rs)
uses the terminal entities already retained for session persistence. It cancels
and clears the pending flag if the current window contains a new entity.

## Rejected alternatives

Comparing counts or indices misses replacements. Comparing lists for equality
would also reject a reorder or a terminal that completed normally. Blocking
all workspace changes while waiting would prevent unrelated work.

## Consequences

The next close can run the normal busy and draft checks again. The extra set
is local to the final window callback. No new retained entities, persisted
identifiers, command bindings, layout or dialog changes are needed.

## Validation

[Workspace tests](../../../../../pebrel_app/src/gpui_shell/workspace/terminal_activity/tests/session_failure.rs)
cover target exit, preceding tab exit, same-count replacement and reordering
with natural exit. Probe assertions distinguish actual shutdown requests from
Runtime lifecycle records.

## Supersedes

None.

## Revisit when

Tab or terminal replacement starts preserving entity identity, or window
closure acquires an explicit transaction spanning the asynchronous wait.
