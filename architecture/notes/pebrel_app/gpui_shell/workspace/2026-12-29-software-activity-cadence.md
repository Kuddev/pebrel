# Limit activity redraw requests on software-rendered windows

## Status

Candidate for native validation. No end-user CPU percentage is inferred from the scheduler.

## Context

With five tabs and a quiet development server the reporter of
[#1342](https://github.com/Kuddev/pebrel/issues/1342#issuecomment-8143819737)
observed high CPU with the sidebar open even in 2.7.2. Collapsing the sidebar
made a large difference. The previous fixes reuse terminal paint and skip
redundant visibility changes, but a visible spinner still wakes the workspace.

## Evidence

The [paint callback](../../../../../pebrel_app/src/gpui_shell/workspace/sidebar.rs)
arms a shared timer, which ultimately notifies the window. On a software adapter
the CPU also pays for compositing. The pinned GPUI exposes a per-window flag
backed on Windows by [the DXGI adapter descriptor](https://github.com/Kuddev/zed/blob/8088bac944afedf2fc3056bf968fbbcea3cdc87d/crates/gpui_windows/src/directx_renderer.rs#L729-L750).
A remote connection alone is not evidence of software rendering.

## Decision

Sample the renderer at workspace construction. When it explicitly reports software
emulation, schedule the existing running arc at twelve samples per revolution
instead of sixty. Twelve samples keep the 30% arc overlapping frame to frame.
Keep the wall-clock period at one second, and preserve the renderer choice across
both timer cancellation and queued-frame cancellation. Hardware and unknown
adapters retain the previous schedule. The terminal, input and other animations
have independent invalidation paths.

## Rejected alternatives

- Slowing every window or all frame requests would also delay unrelated feedback.
- Treating quiet output as a completed task would misrepresent listening servers.
- Looking up the adapter during paint would move driver work into a hot path.

## Consequences

Software rendering has a less smooth arc. This limits only badge-driven redraw
requests, not CPU use or display refresh rate. A renderer change within the
same workspace is not detected until the workspace is recreated.

## Validation

[Clock tests](../../../../../pebrel_app/src/gpui_shell/workspace/agents/cadence.rs)
exercise 60–240 Hz displays, missed deadlines, repaint storms and a hidden interval.
The [mounted regression](../../../../../pebrel_app/src/gpui_shell/workspace/terminal_activity.rs)
uses five tabs, a single running program, new PTY output between ticks and a
sidebar hide/show cycle. The renderer choice is injected for this regression;
it is not a measurement on the reporter's cloud desktop.

## Supersedes

Only the unconditional frequency choice in [the shared deadline](2026-12-27-activity-deadline.md).

## Revisit when

GPUI exposes a renderer change event or a native comparison identifies a better
way to avoid whole-window presentation for small decorations.
