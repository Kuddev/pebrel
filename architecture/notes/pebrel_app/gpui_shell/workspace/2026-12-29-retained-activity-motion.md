# Retain the running arc independently of workspace layout

## Status

Implemented for the GPUI desktop shell. Related to [#1342](https://github.com/Kuddev/pebrel/issues/1342).

## Context

A listening server, quiet build or agent can keep running without producing
terminal output. The previous two-second animation budget stopped unnecessary
workspace redraws, but left a stationary running arc when the window was quiet.
A status animation must neither depend on incoming bytes nor invent task state.

## Evidence

The [original frame loop](https://github.com/Kuddev/pebrel/blob/064548795ef9eeb6ed687b9f7ad1be9a6b58b3ae/pebrel_app/src/gpui_shell/workspace/agents.rs#L155-L220)
notified the workspace on each active tick. [GPUI invalidates ancestors](https://github.com/Kuddev/zed/blob/59f72975a6f72f57caff72cf39f581afc50e80bf/crates/gpui/src/window.rs#L2007-L2016),
so moving that notification to a nested view is insufficient. A separate
window would not share the application's clipping and stacking order.

## Decision

Keep the track and the status decision in the existing tab UI. Mark the arc as
a [rotating SVG](https://github.com/Kuddev/zed/blob/59f72975a6f72f57caff72cf39f581afc50e80bf/crates/gpui/src/scene/rotation.rs)
in the GPUI scene. Replay keeps the mask and reconstructs paint ordering. An
unclipped decoration without later overlapping paint is eligible for native
composition. An empty set releases the previous native decorations.

On Windows, the [existing DirectComposition target](https://github.com/Kuddev/zed/blob/59f72975a6f72f57caff72cf39f581afc50e80bf/crates/gpui_windows/src/directx_renderer/rotation.rs)
owns a small premultiplied surface and a repeating linear rotation. Reuse that
visual, even on unrelated repaints; change its offset when the tab moves. There
is no extra HWND, input surface, thread, or timer per badge. The matching
[component revision](https://github.com/Kuddev/gpui-component/commit/06984ebbbf1b16fad0cb6cb1195f0158599f04f6)
keeps every GPUI type from the same source.

For an overlapping menu, partial clip, composition failure, or a backend without
native support, advance the retained sprite transforms and request presentation
only. The existing per-window fallback clock stops when the compositor takes
over or the last visible arc leaves. Input and real output keep their own
invalidation paths. No change to OSC 7501, agent hooks or process inference.

## Rejected alternatives

- Lower the frame rate or expire the spinner: neither gives continuous motion.
- Animate a child by notifying it: triggers ancestor invalidation.
- Always place a visual above the swap chain: it can leak through overlays.

## Consequences

Windows composition follows the desktop compositor's cadence. Inline fallback
still submits scene batches but does not reconstruct the workspace or terminal.
The software renderer's conservative cadence applies to this fallback only.
The CPU cost of the window process is distinct from system composition, GPU
work and the command's own CPU time.

## Validation

[Mounted window tests](../../../../../pebrel_app/src/gpui_shell/workspace/terminal_activity.rs)
exercise real SVG assets, continued rotation beyond two seconds, a shared clock,
clipping, hover, split and zoom, immediate output, and absence of workspace
render calls and terminal snapshot recaptures during inline-only ticks.
Windows verification uses an isolated five-tab window with a live HTTP listener
and four idle tabs. Sample the application process without capture, then sample
only the arc with Windows Graphics Capture and unwrap its angle over time.

## Supersedes

[The two-second budget](2026-12-29-bounded-activity-motion.md). Renderer-specific
cadence is retained only for the inline path.

## Revisit when

Upstream GPUI has a portable compositor-backed transform with ordering and
lifetime guarantees. Remove this fork extension when that contract can replace
both native and fallback paths.
