# Theme reveal notification cost and pacing

## Status

Implemented candidate. Targeted GPUI tests pass; native frame-time measurement and
user acceptance of the revised reveal timing remain pending.

## Context

The user reports that day/night transitions feel uneven. The centre-out circular
reveal, the live terminal views and the existing temporary-snapshot lifecycle must
remain intact. Shortening or removing the effect would not address unnecessary
work during its frames.

## Evidence

Both workspace and settings rendering call
[`sync_component_focus_ring`](../../../../../nebula_app/src/gpui_shell/theme.rs).
It previously acquired `Theme::global_mut` and wrote the selected ring colour on
every invocation, including invocations where that colour was unchanged.

In the pinned GPUI revision `7c662384cd77c1d1e1566206920e3a420ea6767b`,
[`App::global_mut`](https://github.com/Kuddev/zed/blob/7c662384cd77c1d1e1566206920e3a420ea6767b/crates/gpui/src/app.rs#L1962)
enqueues `NotifyGlobalObservers` before returning mutable access. Equal-value
assignment therefore still sends a theme-change notification.

A regression using the real GPUI application context and a Theme observer measured
24 notifications from 24 unchanged synchronizations before the fix. The corrected
implementation produces zero for that sequence; changing input modality still
updates the ring and notifies once per actual colour change.

The prior 220ms reveal reused the input-focus curve
`cubic-bezier(0.85, 0, 0.15, 1)`. Its radius progresses from 15.625% to 84.375%
within approximately 46ms. That concentration is separate from actual frame drops.

## Decision

- Read the intended ring colour first, and acquire mutable Theme access only when
  the current colour differs. Compare actual colours, not a cached modality bit,
  so a palette change still takes effect without another input-mode change.
- Keep the public window adapter unchanged. A private input-modality helper holds
  the same production policy and allows direct observer regression coverage.
- Give the window reveal its own 280ms duration and smoothstep progress curve.
  The same central 68.75% of the radius now spans 140ms on the ideal timeline.
  Preserve the existing search/input-focus easing.
- Keep capture, image reuse, crop geometry, cancellation, reduced-motion behavior
  and resource release unchanged.

## Rejected alternatives

- Leaving the global write in every render: a faster easing calculation does not
  eliminate the demonstrated redundant notification.
- Suppressing focus-ring updates altogether: would lose keyboard/pointer feedback
  and palette updates.
- Only shortening the animation: changes total frame count, not single-frame work.
- Adding a renderer fork or new capture thread now: the demonstrated notification
  issue has a local repair; those changes need separate measured justification.

## Consequences

Unchanged focus synchronization no longer broadcasts Theme changes. This is not a
claim that every terminal frame is cached or that the application achieves a fixed
refresh rate. The longer reveal has more potential animation frames, while the
existing synchronous screenshot and per-frame crop preparation still have costs.

## Validation

- Before-fix observer regression: fails with 24 notifications where zero is expected.
- After-fix theme suite: 12 passed, zero failed, one existing desktop-screenshot test
  remains ignored under its original manual-environment condition.
- Existing standalone production geometry/motion harness: five passed, including
  unchanged input-focus timing, device-pixel crop coverage, and the new nominal
  60/120Hz timeline step checks.
- Timeline step checks measure the progress function, not actual delivered frames.
- The production `gpui-shell` Cargo check, scoped rustfmt check and existing
  architecture checker pass. Existing unrelated compiler/configuration warnings
  were not silenced or repaired as part of this change.
- No installed executable was replaced; full native transition/frame-time acceptance
  remains separate from the headless GPUI tests.

## Supersedes

The timing choice in
[the client-frame reveal decision](2026-10-06-client-frame-theme-reveal.md).
Its capture, view ownership, image lifetime and failure handling remain unchanged.

## Revisit when

Native profiling identifies screenshot capture, crop preparation or scene submission
as the dominant remaining cost, or user feedback calls for a different reveal pace.
