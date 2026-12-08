# Bound activity spinner frame demand

Superseded by [60 Hz retained content](2026-12-08-spinner-retained-content.md).

## Status

WIP: implementation and regression fixtures prepared; native validation pending.

## Context

Issue [#1180](https://github.com/Kuddev/pebrel/issues/1180) reports high CPU use
on Windows LTSC and Server. A visible Running badge requests another workspace
frame on every display tick, even when terminal contents have stopped changing.
The existing terminal subtree cache avoids repeated grid capture but still
leaves workspace composition and window presentation at the display cadence.

## Evidence

The previous `arm_activity_spinner_frame` directly queued `on_next_frame` from
each visible paint. Its callback notified the workspace and renewed that chain.
The report's Task Manager screenshot separates Pebrel's process CPU from a
Python child process; changing this scheduler does not establish the cause of
that child's load or the reported font positioning problem.

## Decision

Keep one workspace-owned task until its timer and screen-frame callback finish.
Only request a screen frame after at least 1/30 second since the previous phase
update. Repeated paints and multiple badges share that deadline. A delayed frame
uses elapsed time to preserve the one-second revolution and never replays a
backlog of missed frames.

Both the timer and frame callback recheck actual painted visibility and the
existing hidden/minimized state. Hidden badges cease creating frame demand;
visible background windows continue presenting activity. Workspace destruction
drops the task, while the queued frame callback keeps only a weak reference.
Terminal output, input, cursor updates and other animations retain their own
invalidation sources.

## Rejected alternatives

- Check the deadline inside an unbounded next-frame chain: the window would
  still be woken at display frequency.
- One timer per badge: more tabs would create additional wakeup chains.
- Stop animation on focus loss: a visible background task would look stopped.
- Limit all window updates: delays terminal output and interactive feedback.

## Consequences

The small activity arc updates at most approximately 30 times per second.
Its rendered cadence is now independent of high-refresh displays. Process CPU
depends on the renderer and machine; the native fixture records CPU time and
frame cadence separately instead of asserting a universal CPU percentage.

## Validation

Real-layout regressions cover delayed frame requests, multiple badges with
unrelated redraws, hiding during the deadline, elapsed-time phase progression,
and the existing terminal subtree reuse and hover/scroll visibility contracts.
The opt-in native Windows fixture uses a synthetic terminal and records phase
updates, process CPU time and a window screenshot.

The initial local test command was rejected before compilation because writable
space was 3.26 GiB, below the host's 5 GiB requirement. Native execution remains
pending; this change does not complete #1180's platform acceptance.

The 92 CI planning/native-suite and architecture checker tests pass locally.
Workspace formatting, the architecture baseline check, platform-cfg budget and
diff whitespace checks pass. The four new GPUI regressions and native fixture
have not run yet.

## Supersedes

The display-rate scheduling portion of
[spinner render scope](2026-10-21-spinner-render-scope.md). Its visibility,
terminal caching and SVG mask ownership contracts remain applicable.

## Revisit when

Native measurements show presentation still dominates at this cadence, the
window supports independently presented badges, or motion acceptance identifies
visible stepping that warrants a different local budget.
