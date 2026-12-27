# Schedule visible activity updates against a shared deadline

## Status
Implemented for native verification of one possible source of excess work in
#1342. No attribution of the reported machine's CPU percentage.

## Context
A foreground server can be quiet for hours but its tab remains Running. The
terminal cache avoids grid capture, yet the activity callback still notified
the entire workspace at the display refresh rate. Multiple badges must share
one schedule and terminal events must never wait for that schedule.

## Evidence
`Window::on_next_frame` in the pinned GPUI explicitly wakes the platform. The
previous callback unconditionally advanced the phase and notified the workspace
whenever a Running badge was painted. At 240 display ticks per second this
could request four times the 60 Hz foreground animation target. Minimizing or
folding the list stops that chain, but this alone is not a Windows profile.

## Decision
Use one workspace-owned timer before requesting a frame, with the original
[deadline](../../../../../pebrel_app/src/gpui_shell/workspace/agents/cadence.rs)
advanced by whole periods. Request vsync two milliseconds early so a 60 Hz
screen need not miss every second refresh. Skip missed periods and advance
rotation using actual elapsed time. Other paints cannot reset a pending timer.

The timer and queued callback both recheck painted visibility and the existing
hidden/minimized checks. The task belongs to the workspace; the callback owns
only a weak reference. Only a subsequent visible paint renews demand.

## Rejected alternatives
Checking time only inside a continuously renewed screen callback still wakes
the platform. Throttling the entire window would affect typing and output.
Reducing the foreground animation to 30 Hz or disabling it on loss of keyboard
focus would change the existing visual contract. No renderer fork or sibling
cache layer is required for this scheduling change.

## Consequences
A visible window pays for one timer per requested animation update. It still
composes chrome when the phase changes. No palette, geometry, icon, motion
period, terminal visibility contract or unrelated frame source changes.

## Validation
The pure clock tests simulate ten seconds at 60, 90, 120, 144, 165 and 240 Hz,
plus delayed frames, jitter and repeated paint. The mounted workspace test checks
multiple running tabs, unrelated redraws, hiding during a pending delay and
restoration. These bound scheduler demand, not real presentation rates or
end-to-end CPU cost.

## Supersedes
Only the direct frame-request timing in [spinner render scope](2026-10-21-spinner-render-scope.md).

## Revisit when
Platform frame timing becomes available, or a native trace shows presentation
rather than update frequency dominates on the reported hardware.
