# Keep a continuous wheel gesture in its starting region

## Status

Implemented; native workspace event regression awaits a runner with build capacity.

## Context

A user reported that fast terminal scrolling followed by moving the pointer over
sidebar tabs could abruptly move a viewport to its beginning or end. The report
does not establish which viewport moved. The sidebar had two matching causes:
each nonzero wheel event advanced one whole row, and a continuous gesture was
routed to whichever element was currently under the pointer.

## Evidence

The pinned GPUI revision `4f2c269` emits pixel scroll Started/Moved/Ended from
Windows Direct Manipulation. Ordinary Windows wheel events are Lines/Moved.
Linux wheel paths can also emit only Moved. macOS can deliver momentum after the
finger's Ended phase. These platform adapters are in `crates/gpui_windows/src/`,
`crates/gpui_linux/src/` and `crates/gpui_macos/src/events.rs` of that revision.

Previously, 100 events of -0.125 pixels advanced 100 sidebar rows. A real
12.5-pixel tail should not advance even one 40-pixel row. Sidebar hover only
changes scrollbar presentation; it does not reveal or activate a tab.

## Decision

The existing list canvas registers a window capture listener. A pixel Started
records whether it began over the tab list. Later events crossing that boundary
are consumed before either region handles them. Keep that ownership after Ended
so unphased momentum cannot transfer to the other region. A new Started replaces
it; line wheels reset it. A 250 ms gap without wheel events also releases it,
so a later unphased device can start an independent scroll. Continuing momentum
refreshes that inactivity deadline. Streams that never supply Started remain position-routed.

Accumulate sidebar pixel distance into whole rows. Traditional line wheels retain
at most one row per event; fractional line events accumulate. Clear the fractional remainder at
phase boundaries and pointer entry/exit. Scrollbar dragging and wheel state share
a small workspace-owned gesture object; list offsets and selection retain their
existing owners.

## Rejected alternatives

- Reject every Moved event without a sidebar Started: breaks Linux and ordinary
  Windows wheel input.
- Only accumulate distance: reduces small-event amplification but still lets a
  large tail move a different viewport.
- Reveal the active tab on hover: changes manual list position without selection.

## Consequences

Crossing the tab-list boundary pauses the gesture; it does not forward events to
the starting element. A fresh gesture in the new region works normally. Unphased
streams retain pointer routing because their events contain no gesture boundary.

## Validation

Six tests of the extracted production state and row calculations pass, including
immediate momentum, timeout recovery and traditional three-line notch input. A negative
control restoring position routing and sign-only row steps fails three tests.
A second negative control retaining ownership indefinitely and applying all three
line units fails both new regressions.
The workspace regression sends Started outside the list, moves the pointer inside,
then sends large Moved/Ended/momentum events and checks the actual list offset.
It also checks a new gesture and a phase-less line wheel inside the list.
Its native Cargo run stopped before compilation: 4.27 GiB available, 5 GiB required
by the host resource guard. This is not a native Windows reproduction result.

## Supersedes

None.

## Revisit when

GPUI exposes device identity, explicit momentum phases or native gesture capture,
or a report establishes that the terminal viewport jumps without wheel retargeting.
