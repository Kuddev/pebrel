# Avoid per-pane rebuilds in the activity watchdog

## Status
Proposed for #1342. This bounds two specific costs, not the CPU usage of an
individual user's Windows machine.

## Context
The shell watchdog reads the same short-lived process snapshot for several
panes. It rebuilt the complete parent-to-children table for each pane inside
the shared cache lock. It also copied up to 24 rows from the terminal even for
known ordinary programs whose screen could not supply an agent identity.

## Evidence
The [activity reader](../../../../pebrel_app/src/process_tree.rs) invoked the
same full-table index and sort as one-off close checks on every lookup. A cache
reader could not acquire the cache lock even on a warm hit. `yarn` and `node`
are neither agent identities nor wrappers, so [screen selection](../../../../pebrel_app/src/gpui_shell/terminal/view/notifications.rs)
always rejected their copied text.

## Decision
Make the published snapshot immutable and share ownership only while a reader
uses it. Build its child index lazily once, outside the cache lock. Keep the
existing enumeration, PID reuse checks, time-to-live, BFS ordering and deferred
publication rules. Skip grid access when neither prompt fallback nor screen
detection needs it. Clear obsolete screen evidence without altering task state.

## Rejected alternatives
Serializing enumeration stalls concurrent readers. A longer cache lifetime
can hide new or exited processes. Removing shell checks for all busy panes
breaks wrappers, SSH and multiplexers. Removing visible animation would change
product behavior.

## Consequences
One reverse index can live for the duration of a snapshot instead of a lookup.
Concurrent readers may finish against a previous generation. Ancestor-only
readers never build that index. Shell-boundary and process checks continue even
when screen sampling is ineligible.

## Validation
Tests check lazy indexing, lock availability during callbacks, separate pane
roots, publication of a replacement snapshot, and continued use by earlier
readers. Screen eligibility is compared with actual program selection for
ordinary programs, native agents, wrappers and passthrough mode. Synthetic
measurements use 4,000 rows and 64 reads over 16 roots, not a system CPU trace.

## Supersedes
None.

## Revisit when
A shared event-based process source replaces polling or a provider needs a
new screen fallback.
