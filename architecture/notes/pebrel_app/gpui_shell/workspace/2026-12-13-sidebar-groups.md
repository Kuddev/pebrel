# Keep sidebar groups separate from workspace tab positions

## Status

Restored for the desktop sidebar after the 2.6.7 regression.

## Context

The 2.6.6 release line included project and shell grouping. The 2.6.7 release
was built from main, where the sidebar still iterated over stored tabs directly.
The grouping button, row model and associated tests had stayed on the release line.

## Evidence

The 2.6.6 sidebar used a list of headings, dividers and tabs. At `905056c84`,
[sidebar.rs](../../../../../pebrel_app/src/gpui_shell/workspace/sidebar.rs)
used the same index for a tab and its screen row. Adding a heading breaks
that equality. Collapsing a group also changes the visible range without
closing any terminal.

## Decision

The window owns grouping, ordering and collapsed keys. Rendering, scrolling,
active-tab reveal and vertical dragging share
[one row model](../../../../../pebrel_app/src/gpui_shell/workspace/sidebar_groups.rs).
It reads the focused pane's directory and WSL distribution or SSH destination
from memory. The flat path needs no row vector. The menu uses the existing
workspace popup host.

## Rejected alternatives

Sorting stored tabs on every view change would change numbered shortcuts
and top tabs. A separate renderer-only grouping pass would leave scroll
extents and drop targets inconsistent.

## Consequences

A folded tab resolves to its heading for scrolling. Dragging moves members
within their current group. Only an explicit reorder permutes stored tabs
and matching metadata. Session files keep their existing format.

## Validation

The GPUI tests exercise the header trigger, keyboard selection, folding and
dragging from recent order. Row tests distinguish same-name directories and
WSL guests, and check that dragging cannot cross headings.

## Supersedes

None.

## Revisit when

Grouping preferences are saved or projects gain an identity independent of
the working directory.
