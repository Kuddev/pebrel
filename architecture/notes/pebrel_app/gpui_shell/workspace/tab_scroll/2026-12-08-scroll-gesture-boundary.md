# Keep a continuous wheel gesture in its starting region

## Status

Implemented.

## Context

A user reported that fast terminal scrolling followed by moving the pointer over
sidebar tabs could abruptly move a viewport to its beginning or end. The report
does not establish which viewport moved. The sidebar had two matching causes:
each nonzero wheel event advanced one whole row, and a continuous gesture was
routed to whichever element was currently under the pointer.

## Evidence

The pinned GPUI revision `8088bac9` emits pixel scroll Started/Moved/Ended from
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

`pebrel_app/src/gpui_shell/workspace/tab_scroll.rs` covers the state and row rules:

- `phased_gesture_cannot_cross_into_or_out_of_tabs`
- `phase_less_wheels_remain_position_routed`
- `immediate_momentum_stays_owned_but_a_quiet_interval_releases_it`
- `line_notches_stay_one_row_and_fractional_lines_accumulate`
- `tiny_pixel_tail_does_not_become_one_row_per_event`
- `wheel_steps_one_row_and_clamps`

`sidebar_does_not_take_over_a_content_scroll_gesture` in
`pebrel_app/src/gpui_shell/workspace/settings_navigation/ui_tests.rs` sends Started
outside the actual list, moves the pointer inside, then sends large
Moved/Ended/momentum events and checks the list offset. It also verifies that a new
gesture scrolls the list and a phase-less three-line wheel event moves one row.

## Supersedes

None.

## Revisit when

GPUI exposes device identity, explicit momentum phases or native gesture capture,
or a report establishes that the terminal viewport jumps without wheel retargeting.
