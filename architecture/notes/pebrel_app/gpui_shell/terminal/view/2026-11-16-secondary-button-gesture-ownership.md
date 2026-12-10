# Application mouse ownership for secondary buttons

## Status

Implemented; native Windows acceptance remains pending.

## Context

[Issue #1005](https://github.com/Kuddev/pebrel/issues/1005) reports mouse input
fragments in several panes and a separate set of pane closures. Inspection found that right/middle motion and release were routed
by the hovered pane, while only left gestures retained their original owner.

## Evidence

The previous pointer dispatcher could send a right/middle drag or release to an
application that never received its press. Ctrl-right-click opened the terminal
context menu, but releasing Ctrl before the button sent an orphan application
release. Neither path invokes a pane-close action.

On baseline `8e5eef38`, four GPUI regressions fail: cross-pane ownership, foreign
drags, context-menu release and modifier changes during a secondary-button drag.

## Decision

Use the existing application gesture for left, middle and right buttons. Store
the originating button with its terminal identity and protocol generation.
Capture motion and the matching release before hit testing another pane. A
different button's release leaves the gesture intact. A new accepted application
press releases the previous gesture before replacing it.

Right-click copy/paste, Ctrl-right-click context menus and Shift selection retain
their existing press admission. Only an admitted application press owns a later
application release. Secondary buttons preserve an existing terminal selection.
Completion-scrollbar release remains left-button-only.

## Rejected alternatives

- Routing secondary-button movement by hover reproduces foreign input.
- Rechecking modifiers on release can lose an admitted press's release or send
  a release after a context-menu click that the application never received.
- Disabling SGR/all-motion reporting would break applications requesting it.

## Consequences

The view still stores one gesture. No new worker, timer, dependency or persistent
state is introduced. Ordinary hover uses all-motion mode; held-button movement
uses the gesture owner. This addresses the demonstrated routing defect; the
reported `555` fragments and bulk pane closures require separate reproduction.

## Validation

`pointer/tests/application_mouse.rs` covers all three buttons crossing pane
boundaries in both directions, foreign drags, modifier changes, unrelated and
duplicate releases, and a context-menu press followed by an unmodified release.
Existing pointer tests retain plain-shell copy/paste and application right-click
coverage. GPUI event tests inspect the bytes queued to each session.

On Linux x86_64 with Rust 1.97.1, all 52 pointer tests and six mouse protocol
tests pass. Native Windows reproduction of the original report is still pending.

## Supersedes

The left-only ownership scope in
[application mouse gesture lifetime](2026-10-28-application-mouse-gesture-lifetime.md).
Its terminal-generation and coordinate-lifetime decisions remain in use.

## Revisit when

GPUI reports all held buttons, or exposes a persistent pointer-capture owner.
Then evaluate multi-button chords using native event evidence.
