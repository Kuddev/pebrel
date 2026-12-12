# Keep history coordinates tied to the rows that actually move

## Status

Implemented.

## Context

A top-origin upward scroll advances history. A partial scroll below the top
margin and a downward scroll operate on the live screen only. A height
increase may pull rows back from history, except under ConPTY anchoring.

## Evidence

With one history row H above four live rows A through D, a lower-region
scroll advanced the offset from one to two without adding history. Reverse
index at the origin changed the text copied from H to an empty string.

On the same input, growing from four to six rows in ConPTY mode lost H
at history limits one and two. At limit ten H survived, but its selection
copied A. Ordinary height growth correctly pulled H into the live screen.
These were terminal-core reproductions, independent of a native PTY.

## Decision

[Grid scrolling](../../../../pebrel_terminal/src/grid/mod.rs) updates the
reading offset only where it rotates history. [Selections](../../../../pebrel_terminal/src/selection.rs)
distinguish scrolling from resize so reverse scrolling does not move history
anchors. Keep an exclusive lower margin until discarded rows are identified.

During [height growth](../../../../pebrel_terminal/src/grid/resize.rs), rotate
the newly allocated padding directly to the bottom. Subtract only rows
actually pulled from history. Apply that same displacement to selection and
vi cursor coordinates.

## Rejected alternatives

Clamping a displaced offset would still move readers partway through history.
Using normal upward scrolling to insert padding consumes history capacity;
once full, shrinking the temporary history removes real output.

## Consequences

The existing ring and row reset paths remain authoritative. No saved copy
or extra history capacity is needed. Width reflow still has separate rules.

## Validation

[Parser and resize regressions](../../../../pebrel_terminal/src/term/tests.rs)
compare partial and full scrolls, line insertion and deletion, reverse index,
discarded selections and both height policies at three history limits.

## Supersedes

None.

## Revisit when

The storage growth end changes or ConPTY starts pulling history into newly
visible rows.
