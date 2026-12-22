# Preserve SSH alternate-screen coordinates during a resize preview

## Status

Implemented for review while investigating #109.

## Context

The client can preview a new grid before it commits a PTY size. A drag back
onto the original size needs no SSH `window-change`. During that interval,
tmux continues sending incremental updates for the last committed dimensions.

## Evidence

An alternate-screen resize crops cells and resets the scroll region. Expanding
the grid again does not restore them. In an 80×24 tmux 3.4 PTY capture, the
initial frame contained a status line but a subsequent burst of 75 lines did
not resend it. Replaying that burst between a temporary shrink to 40×12 and a
return to 80×24 lost the status line and displaced the visible log. Removing
only the preview left the same bytes consistent with `tmux capture-pane`.

## Decision

The [SSH shell pump](../../../../pebrel_app/src/ssh_session/lifecycle.rs) keeps
the last full PTY size. While the alternate screen is active, a grid-only
message leaves that geometry intact or restores it if the client entered the
alternate screen during a primary-screen preview. A full resize still updates
the terminal, stream and remote PTY. Primary-screen previews still reflow.

## Rejected alternatives

Sending every preview to the network creates redundant resize and redraw work.
Replaying a saved grid would lose incremental output received since capture.
Reconstructing the status row from its appearance would depend on the application.

## Consequences

No extra grid copy, transport round trip, timer or input delay. The local view
may clip the old geometry until a full resize is committed. This does not
address corrupt output unrelated to resize or prove the original Windows
session used this timing.

## Validation

[Regression tests](../../../../pebrel_app/src/ssh_session/lifecycle/tests.rs)
cover the scroll margin, output during a preview, full resize and screen switch.
In an isolated Linux replay with the production terminal core, four chunk sizes
and six preview cases produced eight mismatches before and none after. This
compares cell contents, not screenshots or a live SSH connection.

## Supersedes

None.

## Revisit when

The transport can acknowledge geometry changes in the output stream or the
terminal supports a reversible alternate-screen preview independent of parsing.
