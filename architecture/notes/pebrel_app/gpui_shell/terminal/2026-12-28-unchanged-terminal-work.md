# Bound redundant work when the terminal has not changed

## Status

Proposed.

## Context

Mouse-aware and alternate-screen applications update their own contents after
receiving input. A remote application may take longer than a frame to reply.
While a command remains active, its badge can continue painting even when the
underlying terminal is quiet. Inactive local panes may also be considered for
sleep without the sleep transaction completing.

## Evidence

A wheel report or translated key used to invalidate the previous grid before
the application produced any response. Independently, a badge frame requested
mutable updates for every terminal pane even when no visibility changed. During
sleep capture, indexing a compressed row installed a full-width expanded copy
in the original grid, including the first row rejected by the byte budget.
These are separate sources of avoidable work; they do not identify the cause
of an individual remote desktop capture artifact or an OS crash.

## Decision

* Leave the existing frame scheduler and input encoding alone. Only local
  viewport changes require an immediate redraw. The application output path
  schedules the response to forwarded wheel events.
* Check current output visibility before mutating a pane. Retain the existing
  hide and reveal transitions, including pointer cancellation, background
  compaction and deferred invalidation of a previously hidden view.
* Borrow compressed rows through the existing text scratch interface when
  capturing a replacement PTY's scrollback. Only retained cells are cloned.
  The byte budget and ordering of saved output are unchanged.

## Rejected alternatives

Throttling the whole window would affect typing and active output. Suppressing
all wheel redraws would delay local history, which has no corresponding PTY
response. Recompressing after capture would still create the full copies and
require mutation of the original grid during a read-only operation.

## Consequences

No new dependencies, retained caches, settings or worker threads. Pointer tests
substitute only local process creation; constructing a failing real ConPTY to
test input routing would introduce unrelated worker and handle lifetimes.
Native PTY startup tests still exercise the production launcher.

## Validation

The GPUI wheel test observes both emitted bytes and view invalidations. The
workspace test counts visibility updates during eight badge frames and a tab
switch. The sleep snapshot test inspects 128 packed rows with both limited and
full budgets and checks the restored text including wide and combining glyphs.
These are work-count checks, not estimates of desktop CPU or GPU load.

## Supersedes

None.

## Revisit when

Revisit if a forwarded input path starts changing visible state synchronously,
or if an inactive pane can accept new mouse gestures without first becoming visible.
