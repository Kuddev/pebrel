# Display-paced status island animation

## Status

Implemented on the Windows preview branch. Native cadence and visual acceptance
remain part of preview validation before merging.

## Context

The island must receive hover while another application retains keyboard focus.
That makes GPUI's ordinary inactive-window frame limit inappropriate for its
short expand/collapse animation. The original frame loop also waited for a 16 ms
timer before requesting the next display frame.

## Evidence

- Win32 `WM_MOUSELEAVE` refreshes GPUI's native window hover state without
  dispatching `PlatformInput::MouseExited`. The last element hit test can remain
  inside the island even after the pointer has left its HWND.
- Three native collapse samples at `c523e0f6` produced four distinct HWND sizes
  per transition, with median geometry intervals of 55.735–63.635 ms on a 180 Hz
  display. These are resize intervals, not measurements of presented frames.
- GPUI applies an approximately 33.333 ms limit to inactive windows. A separate
  application timer adds another wait and an asynchronous allocation per frame.
- [IslandView](../../../../../../../pebrel_app/src/gpui_shell/workspace/windowing/status_island/view.rs)
  already owns motion, native geometry and the weak entity used by callbacks.
- The pinned [GPUI change](https://github.com/Kuddev/zed/commit/76167e7b10b6bd6d79869f1509e4b2db69a6401c)
  adds `WindowOptions.animate_when_inactive` with a false default.

## Decision

- Read `window.is_window_hovered()` during island rendering. Retain the 180 ms
  leave delay and generation check, so a brief leave/reentry cancels collapse.
- Opt this auxiliary window into inactive animation. Keep thermal frame limits
  and ordinary windows' default behavior intact.
- Request each motion step directly through `window.on_next_frame`, with one
  pending bit and a weak entity. The option permits requested frames; it does not
  generate a permanent animation loop by itself.
- Stop island requests when motion ends and the native compositor owns the
  rotating SVG. Reduced motion does not register a native rotation.
- Preserve deferred native placement. `SetWindowPos` synchronously reenters GPUI
  through move/resize callbacks and must execute outside App/Window borrows.
- Keep the text editor lazy. Focus may postpone hover collapse while typing;
  submission or expiry rearms the normal leave delay if the pointer is outside.

## Rejected alternatives

- Raising a fixed timer frequency still serializes timer and vsync waits.
- Activating the island on hover would steal keyboard focus to evade throttling.
- Removing native resize or using a full-size transparent HWND would change hit
  testing and intercept clicks outside the compact island.
- A second renderer or process would duplicate state and increase memory use.

## Consequences

The island follows available display callbacks while it needs motion. Native
placement still creates one deferred operation for each changed geometry.
Windows GPUI's global vsync thread remains present; this change does not claim
zero process wakeups, zero allocations or a guaranteed display frame rate.

## Validation

The native hover defect was reproduced before the fix. Bottom, left and right
leave paths and rapid reentry collapsed correctly with the hover fix. The fork
contains a requested-frame regression in its existing `window.rs` tests; running
that isolated upstream workspace test requires dependencies absent from the
local offline cache. Product compilation and native transition sampling remain
the acceptance path. Memory comparisons must use the same six-pane fixture and
distinguish process memory from the island's incremental allocation.

## Supersedes

The hover and frame-scheduling rationale in
[the original island note](../../2027-01-02-minimized-cli-status-island.md).
Window ownership, task projection and deferred native placement remain current.

## Revisit when

Upstream GPUI supplies equivalent inactive-frame opt-in and native leave event
delivery, or measured resize/paint cost becomes the next limiting factor.
