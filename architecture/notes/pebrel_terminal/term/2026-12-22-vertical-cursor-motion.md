# VT relative motion and pending wrap at vertical boundaries

## Status

Implemented in the terminal core, following the investigations of #109, #176 and #461.

## Context

A TUI can reserve a header, footer or input area with DECSTBM while leaving
origin mode off. Mixing screen addresses and relative movement let output cross
that boundary. A filled last column followed by an explicit vertical index could
also move twice when the next graphic arrived.

## Evidence

With a six-column, five-row screen and a 2–4 scrolling region, CUP to row 4
followed by CUD and `X` overwrote the footer on `3b79d48da`. Isolated xterm 390
and tmux 3.4 both kept `X` on row 4. Their responses agreed in all eight margin
fixtures, including movement started outside the region.

In a four-column xterm, `ABCD` from row 2 followed by LF or IND and `X` left the
cursor on row 3, column 4. RI placed it on row 1, column 4. CBT and CHT retained
the pending wrap. tmux's internal emulation differs for some of these cases;
Pebrel follows the xterm contract rather than treating tmux's internal grid as
an oracle for all movements.

## Decision

Clamp relative moves against the physical margins unless the cursor is already
beyond the respective margin. Keep origin-relative addressing for absolute
coordinates. Clear pending wrap for explicit LF, IND and RI. Leave tab handling,
ordinary autowrap and input encoding alone.

## Rejected alternatives

Clamping every CUP to the scrolling region would prevent absolute updates to
reserved rows. Blindly clearing pending wrap on every control would also change
unrelated tab and style behavior.

## Consequences

Only cursor logic changes. No extra grid, timer, allocation or persistent state.
A matching protocol defect is not proof that a particular CLI emitted these bytes.

## Validation

`term/tests.rs` exercises single-byte margin sequences, every split of the
pending-wrap cases, and positive controls for absolute addresses and tab stops.
Both regressions failed before the change. The Linux test workspace replayed
the real VT processor; the reported Windows desktop sessions were not reproduced.

## Supersedes

None.

## Revisit when

New traces show a divergent terminal profile or a different command crossing
reserved rows. Preserve the independent absolute and relative address contracts.
