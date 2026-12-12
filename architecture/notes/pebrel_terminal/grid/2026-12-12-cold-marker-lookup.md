# Keep sparse marker lookup independent of history expansion

## Status
Accepted.

## Context
Resizing invalidates the reading epoch even when only the default padding
changes. The next [source index rebuild](../../../../pebrel_app/src/gpui_shell/terminal/native_results/viewport.rs)
looked up column zero by cell index on every line. That installed a dense
copy even for rows with no markers, undoing the savings of a cold resize.

## Evidence
On InstaBox x86_64 Linux with Rust 1.97.1 release, each case started with
a fresh 120 by 34 terminal. The VT processor received 10,033 numbered
short lines with SGR color and CRLF. After compacting 10,000 history rows,
resizing to 100 by 34 advanced the reading epoch.

A counting allocator measured just the column-zero scan of all 10,034
rows, including the test for a marker at offset zero. Both scans found
zero sources. Indexed access made 10,000 allocations and retained an
additional 21,960,000 bytes. The marker lookup made zero allocations
and retained zero additional bytes. These are allocation deltas, not RSS.

## Decision
The [row](../../../../pebrel_terminal/src/grid/row/cold.rs) owns the query.
The encoder starts a run for every cell with extra data. A marker at
column zero can only occur in the first run, and that run must start at
zero. Clone just the marker while the backing is locked. If an indexed
reader has taken it, use the published row after releasing the lock.

## Rejected alternatives
Using a scratch row would avoid retaining cells but still decode every
column to answer a question about the first. A second index in the
terminal would need to track every change in marker ownership.

## Consequences
Discovery still visits each row. Only rows with markers need to share
their surface. The application still validates candidate rows against
their contents and may expand them for that purpose.

## Validation
All 11 cold-row tests passed in the release build. Cases include first
and continuation markers, a marker away from column zero, marker-free
rows and lookups before compression, after resize and after expansion.

## Supersedes
None. This preserves the benefit of [resizing default padding](2026-12-12-cold-padding-resize.md)
through marker discovery.

## Revisit when
The packed format changes how it records extra data or markers can start
outside column zero.
