# Resize the default padding of cold history in place

## Status
Accepted.

## Context
Changing the terminal width used to read every history row, even for short
lines that only gained or lost trailing default cells. Reading forces a cold
row to expand. A hidden pane can therefore lose its memory savings before
anyone views the history.

## Evidence
On an x86_64 Linux InstaBox VM, Rust 1.97.1 release, the VT parser filled a
120 by 34 terminal with 10,000 history rows of numbered ASCII log lines with
a green status field. Each case started with freshly compacted history.
The allocator counted requested buffer sizes during one resize per case,
including the grid's temporary row vectors and the live screen.

| Columns | Allocation or reallocation calls, old / new | Total bytes requested, old / new |
| --- | ---: | ---: |
| 120 to 150 | 20,073 / 73 | 87,436,272 / 1,036,272 |
| 120 to 80 | 20,072 / 72 | 39,109,632 / 709,632 |

Before resize, compaction saved 25,120,000 live allocation bytes compared
with 25,280,000 previously. The new backing costs 16 extra bytes per row
in this build. These are allocation counts and sizes, not process RSS.

## Decision
Keep the packed row directly accessible until its first read. A shared read
initializes one cell vector through `OnceLock`, taking the packed buffers
out of a mutex once. Exclusive access needs no locking. The first write
moves the vector back to normal live storage.

Only change the stored width if both the old and new last cells fall in the
omitted exact-default suffix and the packed capacities still fit half the
new dense size. Clamp the dirty range on shrink. A pending continuation,
an affected wrap or wide glyph, or an already expanded row takes the normal
cell path. Shrinking the live screen still uses cursor-aware reflow.

## Rejected alternatives
Expanding and recompacting after resize still allocates the dense buffers.
Keeping both representations after a read retains duplicate cell data and
image references. Treating every visually empty cell as default would lose
attributes or metadata.

## Consequences
Row traversal and the existing reflow vectors remain. The saving depends on
line lengths and styles. Cold rows still serialize as dense cells, and the
core requires no knowledge of tab visibility.

## Validation
The [row tests](../../../../pebrel_terminal/src/grid/row/cold.rs) check
repeated resizes, concurrent first reads, later writes and dropping unread
images. Wrapped wide-character boundaries are compared cell by cell with
dense grids. The allocation fixture checked history length, text and
padding at four history positions after each resize.

## Supersedes
The closed-over initializer used by [cold scrollback](2026-12-12-cold-scrollback.md).
Its selection and twofold saving rules remain unchanged.

## Revisit when
The packed format stops eliding an exact default suffix or reflow begins to
depend on metadata outside the retained cells.
