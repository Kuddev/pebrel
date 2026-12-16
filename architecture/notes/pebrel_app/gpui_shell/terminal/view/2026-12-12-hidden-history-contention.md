# Retry transient contention during hidden history compaction

## Status

Accepted.

## Context

A hidden terminal schedules one background pass after the configured sleep
interval. The worker uses a weak reference and never waits for the PTY lock.

## Evidence

If another task owned the lock at the deadline, the pass ended before
compacting any row. A wakeup during the pass could not schedule another one,
and a quiet terminal might never receive a subsequent wakeup.

## Decision

The [scheduler](../../../../../../pebrel_app/src/gpui_shell/terminal/view.rs)
allows three extra nonblocking attempts per pass. A miss leaves the row
offset unchanged and reuses the two-millisecond delay between batches.
Never keep a terminal reference or a guard across that delay.

## Rejected alternatives

Waiting on the mutex could interfere with input or outlive the pane. Resetting
the retry budget after every batch would multiply retries by history size.

## Consequences

Each pass can schedule at most three extra timers, independent of scrollback
size. Persistent contention still yields to the busy terminal. Visibility
changes and cancellation use the existing task owner.

## Validation

The [simulated-clock tests](../../../../../../pebrel_app/src/gpui_shell/terminal/view/output_tests.rs)
exercise a single lock miss followed by two batches, continuous contention,
visibility cancellation and reuse of the live session.

## Supersedes

Only the first-miss exit decision in
[cold scrollback](../../../../pebrel_terminal/grid/2026-12-12-cold-scrollback.md).

## Revisit when

Measurements show repeated abandoned passes on otherwise idle panes.
