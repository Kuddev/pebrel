# Stream GIF wallpaper frames through the ordinary image atlas

## Status

Implemented for the existing GIF feature.

## Context

The product already decodes GIF disposal, frame times and finite loops on every
desktop target. Only the Windows wallpaper renderer could present these frames.
The macOS native video layer accepts video sources, and Linux has no such layer.

## Evidence

At the pinned GPUI revision `4f2c269f`, both Linux window systems select the
WGPU renderer. Its stream texture factory admits native Vulkan. The OpenGL
backend disables that factory after a native cancellation failure. The Metal
atlas implements native postprocess stages and uses the default unsupported
stream texture factory. Both renderers implement ordinary BGRA image insertion
and tile deallocation.

## Decision

Keep one demand-driven decoder worker, app clock and source generation. Move
each decoded buffer into a one-frame GPUI image on the background executor.
Windows supplies its bytes to the existing DirectX stream owner. Linux and macOS
paint the same image through their ordinary atlas, using the still image's
placement, clipping, radius and opacity. macOS videos continue to use AVPlayer.

A source retains its current frame and at most one pending frame. Each window
that paints an atlas image admits the pixel bytes against the existing GPU
budget. Advancing requires an active window that has painted the current
sequence. A compositor that stops drawing therefore stalls the clock after a
bounded amount of work. On replacement the clock removes superseded images
from every atlas before refreshing placements. On source release, deferred
retirement includes the window temporarily borrowed by a settings callback.
The pixel lease follows its frame until retirement.

## Rejected alternatives

- Collecting all frames in an animated GPUI image scales memory with the input
  length and gives multiple windows independent timing.
- Selecting the Vulkan factory for all Linux windows would prevent playback
  on the OpenGL backend.
- Adding a second native GIF layer would repeat composition and source lifetime
  handling for pixels the product already owns.

## Consequences

The still-image setting keeps its single-frame behavior. The GIF setting honors
source loop counts and retains the last frame after finite playback. Logical
pixel budgets bound application admission. Atlas backing textures, driver
staging and the compositor have their own allocation policies.

## Validation

The v2.6.3 Linux archive on X11 and Weston displayed the first fixture color
in still-image mode; explicit GIF mode displayed none of the eight colors.
The regression `replacing_or_closing_an_atlas_frame_retires_every_window`
checks two GPUI window atlases and the source's CPU charge on replacement and
release. The existing decoder fixtures cover disposal, metadata bounds, finite
loops and a 10,000-frame input.

## Supersedes

Extends the presentation boundary in [the streaming GIF decision](2026-10-05-streaming-gif-pipeline.md).

## Revisit when

A shared native stream factory is qualified on both Metal and Linux OpenGL,
or measured upload costs justify distinct native presentation paths.
