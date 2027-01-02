# Admit 1080p video without enlarging presentation buffers

## Status

Implemented and qualified with native Media Foundation fixtures on Windows 11
Home, build 22631. The reported Windows 10 environment remains unqualified.

## Context

Issue [#1415](https://github.com/Kuddev/pebrel/issues/1415) reports a Windows 10
H.264 background at 1920×1080 that does not play. The adapter explicitly rejected
anything larger than 1280×720 and the UI replaced that reason with a generic
playback failure. A 1080p BGRA frame exceeds the existing 4 MiB frame envelope.

## Evidence

Microsoft documents that
[advanced source-reader processing](https://learn.microsoft.com/en-us/windows/win32/medfound/mf-source-reader-enable-advanced-video-processing)
supports resizing through the requested `MF_MT_FRAME_SIZE`. Basic video
processing only guarantees color conversion/deinterlacing and cannot stand in
for an explicit resize contract.

## Decision

Admit native H.264 up to 1920×1080, 60 fps and 32 MiB. Request a proportional
RGB32 output no larger than 1280×720 using advanced video processing. Small
sources retain their original dimensions. Validate negotiated subtype, storage
alignment, aperture and stride before accepting any sample, preserving the
existing 16-pixel padding handling and 4 MiB sample bound.

File size, source dimensions, codec and frame rate failures carry typed platform
errors. The wallpaper layer selects localized user messages without parsing
logs or embedding translation identifiers in the decoder. Other failures keep
the existing fallback message and detailed log.

## Rejected alternatives

- Raise the accepted dimensions while leaving buffer checks unchanged: still
  rejects samples and exceeds presentation budgets.
- Increase every CPU/GPU budget to hold native 1080p: unnecessary for the current
  background display requirement and increases retained per-window memory.
- Resize pixels on the UI thread: blocks terminal input and presentation.
- Claim GPU presentation means hardware H.264 decode: this path deliberately
  retains software decode and its worker ownership.

## Consequences

Decoder internals may retain native reference frames; the existing leases bound
owned output/sample envelopes, not opaque codec process memory. Presentation,
prefetch and cancellation lifetimes remain unchanged. Linux decoder admission
is unaffected by this Windows-specific change.

## Validation

Geometry tests cover 1080p and 4:3 reduction, unchanged 540p/720p, zero dimensions
and oversized sources. The existing media-worker test module includes an opt-in
native check using six-frame H.264 fixtures: 24 requested frames must cross at
least three loops, retain correct output dimensions/colors, remain within the
existing budgets and release bytes/jobs after cancellation. I18n contract tests
cover generated message identifiers and English/Chinese catalog alignment.

The native check passed on Windows 11 with 1920×1080 and 960×540 H.264 fixtures:
the former produced 1280×720 output and the latter retained 960×540. Both decoded
24 frames from six-frame sources and released retained bytes/jobs after close.
The red/blue reference fixtures explicitly convert BT.601 input to BT.709 and
tag color space, primaries and transfer as BT.709; strict expected-color checks
depend on that fixture contract. The run exercises software decoding and does
not qualify hardware H.264 decode or the reporter's Windows 10 installation.

## Supersedes

The source-size admission in
[the original worker decision](../../gpui_shell/wallpaper/2026-10-04-system-video-worker.md);
its COM ownership, bounded work exchange and output-buffer contracts remain.

## Revisit when

Higher-resolution sources, hardware decode, additional codecs or a different
platform require independently measured admission and lifetime contracts.
