# Carry reader image negotiation through to a single grid placement

## Status

Implemented for review. Windows 11 end-to-end validation is pending.

## Context

A slide renderer may probe local-file graphics and direct graphics before
finishing capability discovery with primary device attributes (DA1). A reader
can also select the multipart OSC 1337 transport, which spans multiple control
strings, unlike the ordinary inline File record.

## Evidence

The [reader queries](https://github.com/mfontanini/presenterm/blob/v0.16.1/src/terminal/capabilities.rs)
end at DA1. The bundled Windows console handshake previously pre-wrote a
VT100-style response while the terminal reported SIXEL support. This difference
alone does not establish what a particular ConPTY version passes to its child.
The [multipart writer](https://github.com/mfontanini/presenterm/tree/v0.16.1/src/terminal/image/protocols)
uses 32 KiB parts, larger than the terminal's ordinary metadata allowance.

## Decision

Prime only the bundled host, as before, using the same DA1 bytes as the live
terminal. Continue suppressing exactly one primed reply. Keep file and shared
memory transports disabled, including on local sessions.

Keep a single in-flight multipart record per sniffer. Only accept contiguous
inline parts and publish at FileEnd, using the same dimensions, image event,
quota and synchronized replay path as File. Bound the per-part buffer to 1 MiB
and the assembled payload to the existing 12 MiB image budget. Never allocate
from the declared size or interpret names as file paths. A cancellation,
replacement, unrelated output, invalid part or dropped stream abandons state.

## Rejected alternatives

- Impersonating a different emulator would affect unrelated feature checks.
- Advertising local file reads would let untrusted output request host files.
- Decoding every part separately would break arbitrary base64 boundaries and
  could position an image before the terminal received the final record.

## Consequences

The stream can hold one bounded incomplete image until interrupted or dropped.
The normal text fast path does not allocate. No UI or mobile protocol changed.

## Validation

[Reader integration tests](../../../../pebrel_terminal/tests/inline_image/readers.rs)
exercise split probes, direct display, chunk boundaries, both OSC terminators,
synchronized replay and malformed transfers. Also verify actual slides on
Windows with both console hosts, comparing automatic selection to explicitly
selected direct APC and SIXEL. Wire tests do not establish device results.

## Supersedes

None.

## Revisit when

The bundled host changes its startup negotiation, or a supported writer needs
non-contiguous parts with an unambiguous transfer identifier.
