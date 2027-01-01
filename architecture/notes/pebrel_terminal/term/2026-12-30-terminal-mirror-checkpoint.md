# Resume a terminal mirror from logical screens

## Status

Proposed for Session Host attachment.

## Context

A second UI can attach while a full-screen application covers a shell with
scrollback. Exiting the application must reveal that shell at the same cursor
and addressing origin. Replaying old output through the stream processor can
reissue clipboard requests, command events and PTY replies.

## Evidence

[Grid serde](../../../../pebrel_terminal/src/grid/mod.rs) skips both cursors
and the [saved origin](2026-12-22-saved-cursor-origin.md).
[Screen switching](../../../../pebrel_terminal/src/term/screen.rs) exchanges
the grids and keyboard stacks. Cloning [cold rows](../../../../pebrel_terminal/src/grid/row/cold.rs)
expands their backing in the host. A scan with a reusable scratch row leaves
the compressed history in place.

At 200 columns, 10,000 history rows contain two million cells. With 20 fields
per row and four distinct styles per field, the history has 800,000 runs.
Repeating a full JSON cell at every change would repeat the same four style
objects 200,000 times each. The [PTY writer](../../../../pebrel_terminal/src/event_loop/writer.rs)
also checks the negotiated mouse generation. Recreating mode bits alone can
leave the mirror sending reports that the original host drops.

## Decision

Capture an owned [checkpoint](../../../../pebrel_terminal/src/term/checkpoint.rs)
under the same lock as the stream boundary. Serialize it after unlocking.
Send logical rows oldest first, omitting exact default suffixes. Each screen
stores a style table and pairs of unsigned 32-bit run length and style index.
Runs span rows and count only explicit cells. NUL marks the second cell of a
wide pair, preserving width decisions without a style change for every glyph.
The capture cache holds up to 4,096 lookup keys. A hit requires equal cell
attributes, including hyperlinks and combining tails.

Rebuild both grids from checked dimensions, independent of ring offsets and
cache capacity. Restore the count of evicted rows to preserve absolute line
numbers. Reconstruct an open emoji cluster from its single glyph in an
isolated terminal. Plain combining marks and interrupted graphemes can be
valid cell text without a resumable emoji cursor. Keep the text and discard
an inconsistent continuation hint. After validation, install both screens,
titles, modes and the host mouse generation silently and mark a full redraw.

## Rejected alternatives

An ANSI repaint would go through effectful handlers and lose saved state.
The [display snapshot](../grid/2026-09-28-bounded-display-snapshot-decoding.md)
omits protocol state by design. Serializing the raw ring would expose reusable
rows and make storage invariants part of the transport contract.

## Consequences

The checkpoint keeps the newest primary history within 100,000 rows and
16,777,216 total grid cells including both visible screens. Older rows count
as evicted. Restore rejects oversized visible screens and more than 16,777,216
additional code points per screen. Each run must be nonempty and reference a
valid style. Together the runs must cover exactly the stored text. A repeated tail
consumes the mark budget at each cell. Capture still scans the grid under
lock. Unique RGB colors or links can require a style per run. The transport
must bound encoded frames before JSON decoding.

The stream owner must order resize and output relative to capture and handle
partial UTF-8, VT sequences and synchronized output. VTE also owns the previous
character for REP. A fresh parser cannot repeat a pre-attach character until
it has seen printable input. Client listeners must filter effects from live
output. The checkpoint itself omits image and inline payloads, command and
prompt records, program status, selection, vi navigation and preview geometry.
Theme defaults, focus and clipboard policy stay local. The transport owns
compatibility negotiation for the JSON schema and VTE enum mappings.

## Validation

[Regression cases](../../../../pebrel_terminal/src/term/checkpoint/tests.rs)
compare uninterrupted output with a JSON round trip followed by bytewise
delivery. They cover alternate exit, saved state, scrollback eviction, mouse
renegotiation, Unicode continuations and silent rejection of corrupt runs.

`dense_ansi_history_json_budget` feeds SGR output for 10,000 history rows
and one filled visible row. Its 800,080 runs take 6,400,640 bytes of tuple
storage before spare capacity. The compact JSON row and run arrays account
for 6,830,688 bytes by construction. The test checks the complete checkpoint
against 7 MiB, compares all restored rows and reports capture, serialization,
deserialization and restore times separately. Timing is diagnostic only.

## Supersedes

None.

## Revisit when

The stream processor gains a portable continuation API, a new terminal mode
carries separate state, or clients need image and shell-integration history.
