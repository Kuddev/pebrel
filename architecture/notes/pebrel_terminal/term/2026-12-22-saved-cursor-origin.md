# Save the VT addressing origin with each screen's cursor

## Status

Implemented for review while investigating #461.

## Context

A saved cursor has a physical cell position. DECOM determines whether CUP and
CPR count rows from the top of the page or the top scroll margin. Restoring
just the cell position can combine two different coordinate systems.

## Evidence

On an 8×6 terminal, position the cursor at 1;2, save it, set margins to rows
4–6, enable origin mode and restore. The old parser answered `CSI 6 n` with
`CSI -2;2 R`. A subsequent CUP to 1;2 wrote on row four instead of row one.
This is a reproducible three-row error, not a trace of the reported CLI.

## Decision

Store origin mode beside the saved cursor in each grid. Save it when entering
the alternate screen too. Restore the addressing mode without issuing another
home operation or changing pending wrap. When restoring region-relative mode,
clamp the saved physical row to the current margins. Reset the flag with the
saved cursor and omit it from serialized grid data like the saved cursor itself.

## Rejected alternatives

Clamping only CPR hides invalid reports but leaves the next CUP on the wrong
row. Replaying the saved position as a relative address adds the margin twice.
A single saved flag across screens lets an alternate-screen save overwrite the
primary state.

## Consequences

One additional boolean per grid. No new behavior keyed to a particular CLI,
window height or rendering mode. The currently selected scroll margins remain
in effect; they are not part of the cursor save.

## Validation

[Parser regressions](../../../../pebrel_terminal/src/term/tests.rs) exercise
seven sequences at every split point. An independent xterm 390 run agreed on
all seven saved mode states and six of seven reports. With the saved row above
a newly raised top margin xterm returned row 65534; Pebrel deliberately keeps
the restored cursor inside the addressable region and reports row one.

## Supersedes

None.

## Revisit when

If saved cursor state is persisted or the terminal supports independent left
and right margins in origin mode.
