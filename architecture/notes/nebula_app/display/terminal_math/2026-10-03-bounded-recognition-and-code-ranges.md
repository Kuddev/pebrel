# Bounded terminal formula recognition and local code protection

## Status

Implemented after the owner's request to retain only measured improvements.

## Context

The shared terminal detector scanned every cell through each delimiter branch.
Every unmatched dollar could then scan the same logical-line suffix again.
Checking a bare bracket's prefix also allocated the whole prefix, even when
its first ordinary letter had already proved it was not a standalone opener.

Explicit Markdown code examples could become formula candidates. Conversely,
the compact-operand evidence rejected complete expressions such as `a+b+c`,
`a+b=123` and `E=mc^{123}`. These issues do not require changes to rendering,
selection, asynchronous layout ownership, or the mathematical layout engine.

## Evidence

An isolated O3 driver used the unchanged baseline recognition functions and
the updated production functions on the same generated input. A million-line,
40-row-page replay reduced core detection from 2.092 seconds to 0.532 seconds.
These numbers exclude VT capture, grid preparation, layout, rasterization and
GPU presentation; they are not a frame-rate guarantee.

The deliberately balanced synthetic accuracy set contains 50,000 formulas
and 50,000 non-formulas. Its baseline missed 15,000 formula variants and
produced 15,000 candidates inside explicit code. It does not represent the
frequency distribution of real user output. Separate boundary fixtures retain
bare delimiters, formulas beside inline code, Unicode variables, soft wraps,
ASCII arrows and native layout compilation.

## Decision

Recognition stays in `display::terminal_math`, shared by the product facade
and the legacy shell. `context.rs` indexes candidate and eligible closing
positions once per captured grid. Closing-neighbor checks and escapes follow
logical lines: soft wrapping preserves context; a hard newline ends it.

The same capture derives explicit fences and matched inline-code ranges.
Only their cells are excluded. An unmatched inline backtick is literal, and
indentation alone is not proof of code in CLI output. Backticks inside a
proved TeX literal-text argument belong to the native mathematical parser.

On a changed capture, newly proved code ranges retire intersecting persisted
formulas through the existing cache owner. The range query is limited to
potentially visible records. An unchanged grid does not repeat retirement.

`source.rs` owns all content evidence and bare recovery predicates. A bounded,
non-recursive check handles compact plain algebra, balanced grouping, scripts,
implicit products and contiguous ASCII arrows. TeX commands retain the native
parser route. Configuration/path exclusions and known bare-command evidence
remain in this authority. The plain bracket stack has a fixed 256-byte bound.

## Rejected alternatives

- Replacing the mathematical parser or introducing a document-layout engine.
- Rejecting an entire row because it contains a backtick, date or diff marker.
- Adding an output-stability delay or disabling formulas without shell marks.
- Changing selection/hover to retain pictures instead of exposing source.
- Treating good LaTeX syntax alone as proof of the author's math intent.

## Consequences

The index is transient and bounded by captured cells. It adds no persisted
format, dependency, background thread or model/API call. It does not infer code
from an opener absent from the captured context; expanding historical code
provenance would require its own lifecycle and cost evidence.

Layout/parser failure still exposes source. Original terminal cells, copied
text and selection coordinates remain authoritative. Code scopes and content
rules are not a promise of zero errors on arbitrary terminal text.

## Validation

The owning tests exercise source evidence through the complete scanner and
native layout, code-fence changes around persisted formulas, escaped delimiters
across soft wraps, historical bracket closers and neighboring-dollar rules.
The GPUI overlay tests cover selection fallback and bitmap publication.
Large replay artifacts remain local probes rather than tracked corpus copies.
Architecture and formatting checks use the existing repository contracts.

## Supersedes

None.

## Revisit when

A real terminal recording loses supported formulas, explicit code reaches the
layout path, or changed-frame indexing exceeds the baseline cost on meaningful
loads. Revisit historical code context only with a source-owned proof and a
bounded capture/invalidating design; do not add a whole-history scan per frame.
