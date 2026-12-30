# Prevent a replacement tab from inheriting a pending close

## Status

Proposed while investigating #1005. One stale press can close an adjacent
split tab. This does not establish the sequence of the original incident.

## Context

Confirmations and menus already retain the original identity, but neither is
involved when the user presses the close glyph and a terminal exits before the
button is released. A single tab can own several live terminal processes.

## Evidence

A [Windows replay](https://github.com/Kuddev/pebrel/actions/runs/52096863760)
created three tabs with one, five and one shell panes. A press on the first
close control followed by a separate close of that first tab left the five-pane
tab at position zero. Releasing the original press then removed all five panes.
The last tab remained. A simple click removed just the intended first tab.
Reordering in that run did not reproduce the removal.

The pinned [GPUI handler](https://github.com/Kuddev/zed/blob/8088bac944afedf2fc3056bf968fbbcea3cdc87d/crates/gpui/src/elements/div.rs#L2955-L2999)
retains a mouse-down in element state, then invokes the current listener on a
hovered release. Row and button keys based only on the storage index give that
pending press to the replacement, even though its listener is newly constructed.

## Decision

Key the row's retained control subtree by the pair of slot and existing live
identity, including a distinct navigation-only item for settings. Reuse the
shared hover name for that identity. The close paths for the middle button and
close glyph also check the observed owner before dispatch, covering callbacks
already captured but not yet replaced by a new frame. A stale action is a no-op;
a new click keeps the normal document, busy process and shutdown checks.

## Rejected alternatives

Looking up the ID only on release is too late after a redraw. Capturing an ID
only in the closure does not prevent GPUI from handing a new listener the old
press. Disabling input for an arbitrary interval after a close would also drop
intentional clicks, and a per-window counter would cancel unrelated controls.

## Consequences

Both layouts retain their hitboxes, sizes, visibility, hover behavior, keyboard
and menu paths. A move or replacement invalidates pending state at that index.
The row now owns a shared copy of the runtime ID instead of formatting a separate
hover string; owner validation compares a single slot and does not scan tabs.
There is no new persisted ID, queue or callback owner.

## Validation

[Mounted tests](../../../../../pebrel_app/src/gpui_shell/workspace/terminal_activity/tests/session_failure.rs)
exercise a real close press in the sidebar and top strip, then a child exit or
move, release over the replacement, both replacement shutdown channels and a
fresh click. Existing settings navigation and busy confirmation tests still apply.

## Supersedes

None. This protects the earlier press-to-dispatch interval, not confirmation.

## Revisit when

The toolkit provides a typed, identity-bound gesture across redraws or the
workspace replaces shared tab controls with separate retained entities.
