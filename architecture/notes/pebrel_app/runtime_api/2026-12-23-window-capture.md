# Capture the resident client's native pixels, not a terminal reconstruction

## Status

Implemented for review for the GPUI runtime. Not present in the published 2.7.0 binaries.

## Context

Release illustrations need the actual running application's tabs, panels, terminal, fonts and
layout. A grid read or a rebuilt mockup cannot establish what users saw. The terminal may also
show private information, so a lost target must not select another window or the desktop.

## Evidence

The pinned GPUI `Window::render_to_image` is test-only. The existing Windows theme transition
already reads a bounded client surface. The release-note reader selects one version from the
packaged changelog and its acknowledgement is a separate startup operation.

## Decision

An authenticated local `window.capture` resolves a registered window and freezes the active tab
and native target on the UI thread. Capture and PNG encoding run on a background executor. The UI
rechecks identity before replying. Request parameters cannot name an OS window or a filesystem
path. The caller controls local output, exclusive creation, and the previous image used for a
comparison. A release caption is selected from the resident build, not the CLI version or an
unverified commit message. The server never receives a previous screenshot.

Windows uses the existing PrintWindow adapter. macOS checks ownership around a bounded specific
window capture. Linux uses the already locked x11rb library with Composite enabled, only on the
GPUI X11 path. Reading a named pixmap avoids mixing in overlapping windows. The unredirected
fallback requires a complete client copy. Never request a desktop rectangle. Wayland requires a
separate consent-aware design and returns unsupported.

## Rejected alternatives

A screenshot of the entire desktop cropped by screen coordinates can contain other applications.
A server-side file path would let another client write using the resident process's permissions.
Capturing on every redraw or keeping an automatic screenshot history would add steady-state cost
and retain potentially private content. Neither is needed for explicit before/after export.

## Consequences

Only explicit requests pay the capture cost. Native frames are limited to 32 MiB; composed images
are capped at 12 megapixels. The transport admits one capture at a time and the CLI bounds its
reply. No new daemon, persistent store or automatic upload is introduced. Visible terminal text
is not redacted. A side-by-side comparison requires a user-provided baseline.

## Validation

Protocol and CLI tests cover malformed targets, output collisions, pixel order and caption source.
The Linux desktop fixture exercises the resident dispatcher on a visible X11 client and expects
explicit rejection on Wayland. The separate Xvfb fixture covers occlusion and destroyed targets.
Native capture on an interactive Windows or macOS desktop is a separate acceptance check.

## Supersedes

None.

## Revisit when

GPUI exposes a production, per-window capture contract on all three renderers, or Wayland offers
an approved one-window selection and permission flow.
