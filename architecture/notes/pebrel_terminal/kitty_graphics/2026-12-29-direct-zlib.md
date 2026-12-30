# Bound zlib decoding at the graphics APC direct transfer boundary

## Status

Implemented for review.

## Context

Clients can send one zlib stream across several direct graphics commands.
The first command selects compression with `o=z`. The signed placement layer
`z` has a separate meaning.

## Evidence

The [wire regression](../../../../pebrel_terminal/src/event_loop/kitty_tests.rs)
uses a four-byte RGBA sample whose zlib representation occupies twelve bytes.
Applying the uncompressed wire limit rejects this valid sample. Charging just
the compressed length would allow expansion beyond the declared geometry.

## Decision

[KittyGraphics](../../../../pebrel_terminal/src/kitty_graphics.rs) assembles
base64 under the existing transfer cap. For raw input, allow zlib framing
and block overhead relative to the declared byte count. Bound both compressed
input and output to 48 MiB. Require exactly the declared raw byte count or
apply the existing PNG header and bitmap admission checks to the inflated
container. Validate before replacing an image or answering a data query.

Use the locked Rust dependency `miniz_oxide` directly in the terminal crate.
Its core inflater reports consumed bytes, output exhaustion and checksum
errors. Require a single complete stream that consumes the entire input.

## Rejected alternatives

- The bounded vector helper discards the consumed byte count, so it accepts
  a valid stream followed by unrelated bytes.
- Inflating in the renderer would defer validation until after the terminal
  acknowledged a query or replaced an existing image.

## Consequences

Compressed transfers incur one synchronous inflate after base64 decoding.
Output grows within its limit and the retained image owns only the inflated
body. Plain transfers bypass inflation. PNG pixel decoding stays with the
existing worker. No file or shared-memory transport is enabled.

## Validation

The graphics APC tests exercise split uploads, exact pixels, feature and
data replies, corrupt or excessive streams, and preservation of earlier images.

## Supersedes

Only the unsupported compression statement in
[image numbers and current-cell selection](2026-11-17-image-number-and-cell-selection.md).

## Revisit when

A client requires different compression bounds, or measured replay latency
warrants moving inflation while preserving ordered replies and image ownership.
