# Native procedural wallpaper on macOS

## Status

Implementation under native validation.

## Context

Windows procedural backgrounds use prepared Direct3D programs in GPUI stream
images. The pinned Metal atlas supports terminal postprocessing but does not
implement background shader targets. A background fragment must keep its own
source coordinates, image fit, opacity and clipped placement without capturing
terminal text or altering the terminal effects pipeline.

## Evidence

The existing macOS video path already places an AppKit sibling view immediately
below the GPUI view. Its native layer follows the shared wallpaper geometry and
surface-composition rules. `PlatformAtlas::background_shader_factory` remains an
unsupported default in the pinned macOS atlas; `paint_postprocess` copies the
already rendered scene and expects a target matching the complete surface size.

## Decision

Keep source loading, the 64 KiB input limit, Naga validation and the existing
single-fragment/uniform ABI in one shared background source module. Windows
continues to translate the validated module to HLSL. macOS translates the same
module to MSL and creates its native pipeline on the bounded compiler executor.

The macOS platform adapter owns a CAMetalLayer and its prepared Metal program.
Video and procedural placements use one AppKit clip/fit/opacity implementation.
The application controller owns the selected source, cancellation, playback clock
and window lifecycle. It admits three fixed 960 by 540 BGRA drawable surfaces
against the existing shared GPU budget before constructing a native target.
Only one frame is outstanding per procedural source. Drawable acquisition,
command encoding and completion waits run on the background executor. A command
completion handler retains the program, layer and GPU lease until completion,
including when the application-side await is cancelled.

Animation time advances only while an eligible placement is focused and visible,
the effect is enabled and the system motion preference permits it. A static or
paused source prepares its first frame once. Compilation and native failure
restore the existing ordinary background and its typed error feedback.

## Rejected alternatives

Using terminal postprocessing for a background would capture existing scene
pixels and require surface-sized targets, changing background fit, opacity and
resource costs. Rendering to a CPU bitmap each frame would add readback and
repeat uploads. Extending the GPUI fork would couple this platform capability
to a renderer revision even though the existing native underlay boundary already
provides the required placement semantics.

## Consequences

The native target is independent of window size. Multiple placements share one
compiled program and clock but own separate admitted drawables. Moving the source
into the GPUI scene later would need equivalent clipping, opacity and completion
contracts.

## Validation

Source/ABI tests cover builtins, a disabled custom path, oversize input and invalid
bindings. Native Metal compilation, real pixels, source replacement, motion,
window lifecycle and Windows source-translation regressions remain in progress.

## Supersedes

Extends the native placement boundary from
`../gpui_shell/wallpaper/2026-10-10-macos-native-video-underlay.md` to procedural
backgrounds. The video and GIF decoder lifecycles remain separate.

## Revisit when

GPUI supplies a native Metal background target with the same bounded ownership
and image-placement semantics.
