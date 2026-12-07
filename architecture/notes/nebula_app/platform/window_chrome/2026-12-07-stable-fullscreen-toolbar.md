# Stable macOS fullscreen toolbar lifecycle

## Status

Implemented; native transition and screenshot acceptance pending.

## Context

Issue #1179 reports a persistent white strip after entering native fullscreen
in v2.6.6. The stable source uses an empty AppKit toolbar to position the system
window controls. Its toolbar adapter lacks the fullscreen observers previously
merged in main through #1031.

## Evidence

The v2.6.6 version of `nebula_app/src/platform/window_chrome/macos.rs` installs
an ordinary `NSToolbar`. Main commit `9a6e19ed` installs an observer subclass.
The pinned GPUI revision `4f2c269f` makes the titlebar opaque on fullscreen entry
on macOS 15.3 and later. An empty Unified toolbar can therefore leave a native
overlay above the application surface; its color follows the system appearance.

## Decision

Restore main's observer implementation in the stable adapter, retaining the
stable candidate's UnifiedCompact toolbar style. Hide the empty native toolbar
and restore titlebar transparency after entering fullscreen. Show the toolbar
again after leaving fullscreen. Each observer is scoped to its own NSWindow.

AppKit retains the toolbar; selector observers are weak on supported macOS
versions. No independent observer owner or background thread is introduced.

## Rejected alternatives

- Painting a fixed dark strip would mask the system surface and fail light themes.
- Changing only titlebar transparency leaves AppKit's separate toolbar overlay.
- Changing GPUI callbacks would duplicate the existing application adapter.

## Consequences

The stable and main implementations now share the fullscreen behavior. Future
backports of window chrome must preserve the observer lifecycle as well as
toolbar style and geometry.

## Validation

The native fixture opens a real GPUI/AppKit window and runs two complete
fullscreen cycles under light and dark window appearances. It checks toolbar
visibility, titlebar transparency and application control visibility, and captures
both fullscreen and restored windows. It runs through an explicit CI input.

## Supersedes

None. Restores the behavior introduced by #1031 to the stable source lineage.

## Revisit when

GPUI manages the empty native toolbar itself, or the application stops using one.
