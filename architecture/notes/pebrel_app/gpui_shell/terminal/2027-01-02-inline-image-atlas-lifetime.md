# Inline image cache retirement owns GPU eviction

## Status

Implemented; GPUI atlas regression added to the existing inline-image tests.

## Context

Issue [#1447](https://github.com/Kuddev/pebrel/issues/1447) reports growth after
terminal image workloads. The cache bounded decoded CPU frames, but dropping
its `Arc<RenderImage>` did not evict uploaded entries from GPUI's window atlas.

## Evidence

The pinned GPUI `App::drop_image` visits windows and `Window::drop_image` removes
all frames of an image. A current window is temporarily outside `App.windows`
while an update callback executes. Calling the app-only eviction path from that
callback can therefore miss the texture it is meant to release.

## Decision

`InlineImageStore` retires expired or evicted render images explicitly. Paint
drains retirement with the current window; decoder completion and pane release
defer draining until windows have been returned to the app. `TerminalView` owns
the release callback, so closing a hidden pane clears its cached textures as
well as its queued work. Resource identity and grid placement lifetimes remain
owned by the terminal, and existing decoded-frame and queue budgets stay intact.

## Rejected alternatives

- Rely on reference counts to reclaim atlas entries: CPU ownership is not the
  GPU cache eviction mechanism.
- Always call `drop_image` without a window synchronously: misses the active
  window during nested updates.
- Clear every window's atlas on each terminal update: invalidates unrelated
  images and creates avoidable reuploads.

## Consequences

Retired images can survive until the current UI update finishes, but do not
remain cached for the life of an unrelated window. Multi-frame textures retire
all uploaded frames. No terminal protocol or grid storage format changes.

## Validation

The existing GPUI test module uploads both frames through the real image paint
API, verifies cache eviction and grid erasure, then releases the actual pane
entity and checks the atlas. Separate existing tests retain decode cancellation,
weak ownership and decoded-cache limits. These checks address resource lifetime;
they are not a measurement of a vendor GPU driver's total reserved memory.

## Supersedes

None; complements the existing image/math projection ownership decision.

## Revisit when

GPUI assumes atlas eviction ownership or terminal images become shared resources
across independently owned panes.
