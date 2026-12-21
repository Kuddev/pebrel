# Ctrl must not convert a scroll tail into font zoom

## Status

Implemented for GPUI terminal wheel events.

## Context

A user reported scrolling, releasing the wheel and immediately pressing Ctrl.
The font changed many steps despite no new zoom gesture.

## Evidence

The old path consulted the modifiers of each delta and persisted one font step
for each nonzero Ctrl delta. In the pinned GPUI revision, Windows wheel events
and Linux backends can send only `Moved`. Trackpads can supply a `Started` or
`Ended` phase; the latter can have zero delta and precede momentum.

## Decision

Keep one timestamp per terminal view. A physical scroll without the zoom chord
blocks subsequent Ctrl deltas until 180 ms of quiet. Each suppressed delta
extends the interval. An explicit start resets the decision immediately. End
and cancellation cannot zoom. Consume rejected events before application mouse
reporting, history scrolling, resizing or settings writes. Runtime scroll
requests do not enter the gesture guard.

## Rejected alternatives

Waiting a fixed time after the first delta admits the end of a long fling.
Requiring an explicit start breaks wheels that never send one. Turning zoom
off would discard intentional shortcuts.

## Consequences

No timer, allocation or additional I/O. On devices without phases a deliberate
Ctrl-wheel burst immediately after ordinary scrolling is indistinguishable from
momentum and may require a short pause. A fresh Ctrl gesture is not delayed.

## Validation

`wheel_zoom.rs` exercises 120 consecutive tail events and explicit phase changes
using controlled timestamps. The pointer test sends a scroll, zero-delta end,
Ctrl tail and fresh Ctrl start through GPUI, checking font and scroll position.

## Supersedes

None.

## Revisit when

Prefer platform momentum metadata if GPUI exposes it consistently, or revisit
the gap if input traces show missed intentional zoom gestures.
