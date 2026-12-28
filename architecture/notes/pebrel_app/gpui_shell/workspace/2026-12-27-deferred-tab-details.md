# Keep launch metadata and tooltip text out of activity-frame work

## Status
Proposed for the tab presentation path observed while investigating #1342.

## Context
An apparently idle development server can remain in the foreground. Its badge
continues to animate. The terminal grid cache avoids recapturing its output, but
both tab strips still assemble a presentation on each workspace render.

## Evidence
`tab_title` and `tab_presentation` each cloned the entire `TabMeta` for one or
more small fields. A live launch can include a profile environment and a vector
of arguments. The resulting presentation also held a newly formatted tooltip
for every terminal, whether or not a hover ever reached GPUI's delay.

## Decision
Borrow the fields of [tab metadata](../../../../../pebrel_app/src/gpui_shell/workspace/tab_presentation.rs)
needed for this frame. Carry a shared title and weak terminal handle to the
existing tooltip builder. Read details only when GPUI requests the tooltip.
Use the original terminal rather than a mutable index and fall back to the row
title if the view no longer exists. Both tab positions share this rule.

## Rejected alternatives
A snapshot of all tooltip components keeps the large per-frame copies. Capturing
the view strongly extends the lifetime of a closed terminal. Looking it up by
index can mix the title with another pane's directory after a reorder. Caching
complete rows would need additional invalidation rules for hover and focus.

## Consequences
The tooltip reads the original pane's observed directory at hover time. No
filesystem or process enumeration is added. No new timer, throttling of PTY
output, changes to geometry, animation rate, user preferences or persisted data.
Shell classification compares borrowed ASCII-insensitive names without making a
lowercase String on each presentation. No claim about CPU on the reporter's PC.

## Validation
[Workspace tests](../../../../../pebrel_app/src/gpui_shell/workspace/terminal_activity.rs)
exercise both positions, a foreground `yarn` label, a cwd change between row
creation and tooltip construction, and a real reorder. Existing spinner tests
continue to require correct hover visibility, scheduling and terminal caching.

## Supersedes
None. Complements [the shared frame deadline](2026-12-27-activity-deadline.md).

## Revisit when
GPUI changes tooltip ownership or the application stops rebuilding tab rows on
workspace-only activity frames.
