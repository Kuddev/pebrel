# Bound the lifetime of running-badge frame requests

## Status

Proposed for [#1342](https://github.com/Kuddev/pebrel/issues/1342).

## Context

An idle development server still owns its terminal. Running is the correct state,
but drawing a small rotating arc should not keep the window busy indefinitely.

## Evidence

[Badge paint](../../../../../pebrel_app/src/gpui_shell/workspace/sidebar.rs) previously
renewed a window timer on every visible frame. Its callback notified the workspace.
The [pinned GPUI](https://github.com/Kuddev/zed/blob/8088bac944afedf2fc3056bf968fbbcea3cdc87d/crates/gpui/src/window.rs#L2007-L2015)
marks ancestors dirty too. Reusing terminal paint does not eliminate workspace
layout or native presentation.

## Decision

Give each running tab and focused pane two seconds of active animation. Keep
one shared frame source at the existing renderer-specific cadence. Then draw
the same arc at the current monotonic phase only on paints requested for other
reasons. A quiet window can show a stationary arc. A change out of Running
ends that episode. Scrolling, hover and incidental repaints do not renew it.

## Rejected alternatives

- Time out a quiet command: this would break task state and programmatic waits.
- Only lower the frame rate: even a slow timer presents an otherwise idle window.
- Put the timer in a child view: ancestor invalidation still applies. A native
  overlay would also need correct clipping, occlusion and capture ordering.

## Consequences

After the initial motion, animation follows the window's existing paint rate,
not a guaranteed frame rate. No new timers, threads or persisted state. The
clock never throttles output, cursor, input or task notifications.

## Validation

[Mounted tests](../../../../../pebrel_app/src/gpui_shell/workspace/terminal_activity.rs)
exercise a five-tab workspace, expiration, output between paints, a second
running tab, and restarting a task. Native CPU comparisons should keep the
window, tab count, renderer and output fixed and measure the application process
separately from its children.

## Supersedes

Only continuous renewal in [the shared frame schedule](2026-12-27-activity-deadline.md)
and [software cadence](2026-12-29-software-activity-cadence.md).

## Revisit when

GPUI supports separately composited animated primitives inside the normal
clipping and stacking order without invalidating the window's view tree.
