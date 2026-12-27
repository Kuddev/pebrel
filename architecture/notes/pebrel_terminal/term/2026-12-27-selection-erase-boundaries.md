# TUI status erases must not cancel unrelated selections

## Status
Proposed for the terminal core, related to #1026.

## Context
A mouse-reporting application can clear a trailing status area while the user
holds Shift and selects a session ID at the start of the row. The text remains
visible, but the subsequent explicit copy can see an empty selection.

## Evidence
`CSI K` previously checked an entire row even for a suffix. `CSI J` treated its
partial cursor row as a full row. `CSI X` erased cells without checking whether
they were selected. A sequence that selects columns 4 through 39 then clears
from column 40 therefore lost the selection under EL, but an overlapping ECH
could leave a selection pointing at the replacement content.

## Decision
Before mutating the grid, use [selection coordinates](../../../../pebrel_terminal/src/selection.rs)
and the [erase handler](../../../../pebrel_terminal/src/term/clear.rs) to check
actual simple or block coverage, including both halves of wide characters.
Respect an exclusive column-zero endpoint and preserve an in-progress press
when a status repaint touches only the unselected area. Semantic and logical
line selections retain their conservative row policy. Full clears still discard
selections. No per-cell tracking, snapshot copy, or new frontend contract.

## Rejected alternatives
Saving old text for the next copy could deliver a no-longer-visible ID.
Disabling selection clearing in alternate mode would retain erased contents.
Intercepting application clicks without Shift changes normal TUI interactions.

## Consequences
No new allocation for the coordinate check. With no selection it returns before
examining cells. A real overlap can still cancel a drag; this is not a guarantee
that all screen rewrites preserve selection.

## Validation
[VT tests](../../../../pebrel_terminal/src/term/clear/tests.rs) vary chunk sizes,
selection directions, erase types, block and stream coverage and wide text.
Mounted and native tests separately check the input and clipboard paths.

## Supersedes
None.

## Revisit when
The terminal supports atomic redraw batches with stable text identity across
an actual clear and rewrite of the selected cells.
