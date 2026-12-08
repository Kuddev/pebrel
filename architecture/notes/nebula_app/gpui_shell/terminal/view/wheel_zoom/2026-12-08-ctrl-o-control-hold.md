# Ctrl+O owns its physical Ctrl hold

## Status

Implemented.

## Context

The reported sequence includes Ctrl+O followed by scrolling while Ctrl remains
held. Fractional wheel accumulation and preserving a scroll gesture's initial
modifier do not cover a fresh wheel gesture that starts after the chord.

## Evidence

Before the chord informed wheel state, eleven full negative wheel deltas after
Ctrl+O could change a 15 px font to the 4 px minimum. The letter's key-up does
not release Ctrl. Windows wheel messages and touchpad Started events can both
arrive while that same Ctrl hold remains active.

## Decision

The focused terminal's existing key dispatcher marks only plain Ctrl+O as owning
the current Ctrl hold. Wheel zoom remains blocked until an actual modifier event,
key event or wheel event reports Ctrl released. A new wheel Started, repeats,
letter key-up, cancellation, idle time or device change does not release the chord.
Terminal focus loss and window deactivation clear the state to recover when a
modifier release occurs outside the focused window.

The marker does not consume, rewrite or rebind Ctrl+O. Its existing local Win32
input-record and SSH byte paths run as before. Other keyboard chords do not mark
the Ctrl hold.

## Rejected alternatives

- Only accumulate fractional deltas: full wheel notches still shrink the font.
- Clear the marker on O key-up or wheel Started: recreates the reported sequence.
- Reserve every Ctrl chord: changes unrelated shortcut and wheel behavior.
- A timeout: the same physical Ctrl hold can outlast it.

## Consequences

Intentional Ctrl+wheel immediately after Ctrl+O requires releasing Ctrl first.
After that release, pressing Ctrl again restores ordinary wheel zoom. Focus loss
also recovers the state when the original physical release was not delivered.

## Validation

`wheel_zoom.rs` tests
`ctrl_o_hold_blocks_full_notches_and_new_gestures_until_control_release` and
`losing_focus_releases_the_chord_without_leaving_a_stale_ctrl_hold` cover the latch
and recovery without wall-clock waits.

`repeated_ctrl_letter_o_does_not_resize_local_or_ssh_terminal` uses the actual
GPUI key, modifier and wheel dispatcher. It sends O repeats/releases, then eleven
full negative line/pixel events while Ctrl stays held; font and grid remain equal.
It preserves the local/SSH input-byte assertions, checks intentional zoom after
Ctrl release, and checks recovery after terminal focus loss.

## Supersedes

None.

## Revisit when

The input layer exposes a stronger physical modifier lifetime contract, or the
reported sequence is shown to require a broader chord policy.
