# Liquid capsules and content underlays

## Status

Implemented from the maintainer's HTML prototype and session-sheet reference.

## Context

The mobile navigation and command controls need transparent lens refraction with
chromatic dispersion. The reference also specifies grouped settings, conversation
cards, Git groups and full-row selection in the session switcher.

## Evidence

Backdrop 1.0.1 provides the lens with chromatic aberration and requires Kotlin
2.2.21 / Compose 1.9.5. Its lens uses Android 13 RuntimeShader; its ordinary blur
requires Android 12. The app continues to support Android 8.

## Decision

Pin Backdrop 1.0.1 and the matching Compose BOM 2025.11.01. Record page content
separately from the floating controls. Apply the 2 dp haze and 18 dp refraction
only to each capsule; labels, caret and actions remain sharp. Reuse the existing
power-saving / reduced-effects environment. Keep Haze for existing sheets and
headers, which do not require lens dispersion.

For older systems and reduced-effects mode, draw a downsampled GPU layer in a bounded
footer strip and progressively blend it into the page background. No bitmap
readback, frame timer or permanent wave animation is introduced. The terminal
keeps its PTY dimensions; a visible cursor is moved above the overlay by drawing
offset, with selection and pointer coordinates using the same offset. Scrollable
lists reserve enough end padding to bring the last item clear of the capsule.

## Rejected alternatives

- Colored gradients do not reproduce the reference's RGB displacement of content.
- Updating to Backdrop 2.x would also migrate this Android app to newer Kotlin and
  Compose Multiplatform versions without a requirement for other platforms.
- Blurring the complete composed capsule would blur input text and controls.
- Replacing the native conversation with the HTML would discard native selection,
  parsed-message reuse and existing SSH conversation behavior.

## Consequences

The new dependency is confined to UI rendering. Theme definitions, transports,
conversation identities and terminal input remain in their existing owners.
The rendered area and downsampled layer are bounded, but physical-device frame costs
must be measured separately from the Android virtual machine.

## Validation

Focused Compose and terminal tests cover navigation targets, draft delivery,
selection and cursor clearance. `LiquidGlassVisualTest` exercises optical and
fallback surfaces, themes, large text and the session sheet on Android.

## Supersedes

The capsule treatment in `2026-11-05-glass-and-chat-timeline.md`. The native
conversation architecture and existing sheet policy remain applicable.

## Revisit when

Measured device frame costs exceed the display budget, or Backdrop stops
supporting the pinned Android Compose stack.
