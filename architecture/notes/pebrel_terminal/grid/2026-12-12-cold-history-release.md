# Bound work when packing and releasing cold history

## Status
Accepted.

## Context
Hidden panes compact older rows. Clearing history or lowering the scrollback
limit can then discard many of those rows in one operation.

## Evidence
When transient content is possible, storage used to visit every departing
row before checking the cache limit. Mutable access to the cells forces the
lazy initializer, even for an empty dirty range. The expanded rows remained
allocated until the subsequent truncation.

Encoding also cloned every style run and copied all characters before checking
the size limit. Vector growth could reject a row whose actual runs fit.

## Decision
When the spare rows exceed the existing cache allowance, drop them directly.
When keeping them for reuse, still discard transient owners. For encoding,
deduct the fixed backing and used characters before growing the run vector.
Limit the final growth to the remaining run count and check actual retained
capacities before accepting the row.

## Rejected alternatives
Skipping discard for reusable rows retains images and inline content.
Preallocating every row's maximum run count penalizes ordinary plain text.

## Consequences
Bulk truncation drops cold initializers without expanding the grid. For a
120-column row of 24-byte cells, each expansion avoided saves a temporary
2,880-byte cell buffer. This is a payload calculation, not a process RSS
measurement. The cache threshold, twofold saving rule and row format stay fixed.

## Validation
The grid row tests check a wrapped ring with a reusable image, a cold initializer
that must not run, and the last admissible style run plus one extra.

## Supersedes
None. Extends [cold scrollback](2026-12-12-cold-scrollback.md).

## Revisit when
Transient resources need release actions beyond dropping their owners or the
packed representation changes.
