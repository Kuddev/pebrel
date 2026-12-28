# Preview resize geometry belongs to the active terminal screen

## Status

Implemented for review while investigating #176.

## Context

Like the [SSH pump](../../pebrel_app/ssh_session/2026-12-22-alternate-screen-resize.md),
the local PTY can receive temporary grid changes without a corresponding child
resize. The primary screen can reflow. The alternate screen instead crops
cells and resets margins, so even a cancelled preview can lose state.

## Evidence

A real Unix PTY and production event loop with a 20×8 alternate screen lost a
status character at column 19 on row 8 during a 10×4 preview. The child kept
writing with a bottom scroll margin at row 7. Restoring the original viewport
did not restore the character. In another test, a child that switched to its
alternate screen during a primary preview saw a grid of 22×8 instead of the
last committed 16×6. Neither case requires a visual renderer.

## Decision

Keep the committed geometry in the local transport loop, using the original
grid as the starting size until the first full resize. Under the terminal lock,
use the same [target selection](../../../../pebrel_terminal/src/event_loop.rs)
for both transports. The small pure function borrows the terminal and returns
only the target size, or no mutation for an already aligned alternate screen.
Transport owners still perform their own stream updates, notifications and
actual PTY changes. Cell metrics by themselves never commit a new PTY size.

## Rejected alternatives

Reading the mode in the view would make the decision before earlier output was
parsed. Suppressing all previews breaks primary-screen reflow. Copying the SSH
condition into the local controller leaves two authorities for the same VT rule.

## Consequences

A preview still wakes the local viewport even if the grid was preserved.
The local loop stores one size, not a copy of either grid. The selection runs
only on resize, not on ordinary output. A program can still send its own clear
or render an incomplete frame; the change does not alter that output.

## Validation

[PTY regressions](../../../../pebrel_terminal/src/event_loop/sync_tests.rs)
exercise separate preview messages, incremental log output, the scroll region,
primary reflow, alternate entry and a later full commit. SSH regressions cover
the same policy in the channel pump. Windows ConPTY and the original Codex
split layout require separate validation.

## Supersedes

None. The prior SSH policy now shares its implementation with the local PTY.

## Revisit when

The terminal offers a non-destructive alternate-screen preview, or transports
can tag output with the actual geometry generation that produced it.
