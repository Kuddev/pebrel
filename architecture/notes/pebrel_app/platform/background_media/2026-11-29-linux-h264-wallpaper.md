# Pull Linux wallpaper video from the system GStreamer codecs

## Status

Implemented for local MP4/H.264 sources in the desktop video feature.

## Context

The restored scene playback clock can present decoded frames on Linux. Windows
provides H.264 through Media Foundation, and macOS owns playback in AVPlayer.
A Linux build needs both a decoder and a way to keep the rest of the terminal
usable on installations without multimedia plugins.

## Evidence

On Ubuntu 24.04 ARM64 the host supplied GStreamer, the QuickTime demuxer,
the libav H.264 element, the raw video converter and the appsink. It had no
FFmpeg executable. The repository MP4 produced six 160 × 90 BGRA frames with
100 ms cadence. Flushing the pipeline and seeking to the beginning reproduced
the first frame. A separate FFmpeg decode provided color and orientation
reference pixels.

## Decision

Load the public GStreamer and appsink 1.x C APIs on the existing source worker.
Only opaque object references cross the ABI. The dynamic libraries stay resident
after initialization because the native plugin registry outlives individual
sources. A pipeline sets its state to NULL before releasing the file descriptor
and codec objects. The caller never waits for teardown on the UI thread.

The pipeline uses a held regular-file descriptor, QuickTime demuxing and a
fixed H.264 video branch. Its caps admit at most 1280 × 720 at 60 fps before
the software H.264 decoder. Files are checked against the 32 MiB source limit.
GStreamer converts to tightly packed BGRA. Videorate preserves elapsed media
time at the negotiated frame rate for variable-timestamp input. A single
appsink slot applies backpressure, and timed pulls check cancellation and
source failure. The app clock owns the display time, and rewinds at EOS.

The Debian package pulls in the base, good and libav plugins. The portable
packages use the host runtime, and display an installation hint when a codec
element or library is missing. The Nix package includes the libraries and points
the plugin registry at its immutable store paths.

## Rejected alternatives

- Executing an FFmpeg command would add a second playback process and require
  a command-line executable on desktops that already provide codec libraries.
- A generic URI or playback graph could open network transports and audio
  devices outside the local, muted wallpaper contract.
- Directly linking the main executable to optional codec libraries would move
  a video prerequisite into the application's startup path.

## Consequences

Native codecs can keep internal reference frames. The application's CPU leases
cover the BGRA buffers it copies, and its existing GPU budgets cover each
window's image placement. Neither pool measures the codec's entire working set.

## Validation

The native regression exercises cadence, BGRA channels and direction against
the independent reference, checks the final-to-first transition, and verifies
that cancellation returns control and output leases return to zero. A separate
admission test rejects a device and a sparse oversized regular file before a
codec is opened.

## Supersedes

Extends the [platform media boundary](../../gpui_shell/wallpaper/2026-10-06-media-backend-boundaries.md) to Linux H.264 decoding.

## Revisit when

Additional container formats, hardware decoding, a bundled portable codec or
native GPU surfaces have packaging and frame-lifetime qualification.
