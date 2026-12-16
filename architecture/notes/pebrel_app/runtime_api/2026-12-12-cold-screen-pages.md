# Preserve compressed history while reading screen pages

## Status
Accepted.

## Context
An independent history reader can request at most 200 rows and 40,000
cells per page, but every page used indexed cell access. Paging through
a hidden terminal expanded all the history it touched. Reading just the
wrap flag in a second pass would have the same effect.

## Evidence
InstaBox x86_64 Linux, Rust 1.97.1 release, two 120 by 34 terminals,
each fed 10,033 numbered CRLF lines with ANSI color, a wide character
and a combining mark. After compaction, both readers captured 50
consecutive pages of 200 rows, starting at zero. The previous and
current [screen readers](../../../../pebrel_app/src/runtime_api/terminal_read.rs)
produced byte-identical JSON for every page.

A counting allocator measured the captures and releases, excluding
serialization. The old reader retained 26,920,000 additional bytes
after dropping the pages. The new reader retained none. The respective
allocation counts were 1,220,150 and 1,210,200. Glyph strings still
belong to the response. These figures do not measure process RSS.

## Decision
Reuse the [row scan](../../../../pebrel_terminal/src/grid/row/cold.rs)
used for terminal text. Read both wrap state and cells from the returned
row before advancing. Each request owns one scratch row; no borrow
survives the capture.

## Rejected alternatives
Reading individual cells through a second decoder would duplicate
terminal attribute handling. Recompressing after each page needs a
mutable grid and would change the caching of previously visible rows.

## Consequences
Repeated pages may decode the same compressed rows again. Live rows
are borrowed. Screen coordinates, palette, glyph budgets and wire
format are unchanged.

## Validation
The mixed history and live page regression compares styles, line wraps,
wide and combining characters and the entire page before and after
compaction. It passed in the offline comparison harness.

## Supersedes
None. Extends [text scans](../../pebrel_terminal/grid/2026-12-12-cold-text-scans.md)
to independent screen pages.

## Revisit when
Repeated reads of the same compressed page dominate capture time.
