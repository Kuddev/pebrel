# Release expired native result copies without requiring another frame

## Status

Implemented for review during the memory investigation in #1198.

## Context

Inactive panes keep receiving PTY output but stop scheduling paint frames. A
native command result has a weak source and owns a separate parsed copy. The
normal paint path checks for deleted sources and for registry eviction. A pane
left in the background might not run that path again for the rest of its life.

## Evidence

In a controlled replay with two live sources, removing one grid marker and
then evicting the other source left both parsed copies in the hidden view.
After the change the retained count went from two to one to zero, without a
new paint. The small fixture measured the text and line-index capacity only,
not total process RSS. This is bounded extra retention, not proof that the
reported Windows crash was caused by it.

## Decision

On hide and on hidden output wakeups, retain only entities whose sources still
exist and have not been evicted. Check status without copying content chunks.
Do not take the terminal lock, request layout, redraw, or parse new output.
Normal rendering still owns visible placeholders and the projection. Live
entities retain their identity.

## Rejected alternatives

Dropping all command results on hide would also discard live state. Forcing
background frames would negate the existing hidden-pane optimization. Lowering
history or output limits would truncate unrelated data without fixing ownership.

## Consequences

Work is proportional to cached result entities, not scrollback rows or payload
size. No new timer, thread, configuration, or persistence field is required.

## Validation

The [hidden-pane regression](../../../../../../pebrel_app/src/gpui_shell/terminal/view/reading/tests.rs)
exercises both expired and still-live sources using a single stream processor,
with no redraw between mutations and assertions.

## Supersedes

None.

## Revisit when

If native results become shared across panes, or eviction starts notifying
individual view owners directly.
