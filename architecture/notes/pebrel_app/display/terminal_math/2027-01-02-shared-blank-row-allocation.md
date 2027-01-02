# Formula fitting and clipping share exclusive vertical space

## Status

Implemented; geometry regressions are in the existing terminal math tests.

## Context

Issue [#1449](https://github.com/Kuddev/pebrel/issues/1449) reports overlapping
formula rows. Independently lending the same blank row to two formulas lets
both clips extend into it. Fixed allowances inside occupied prose rows also
assume font leading that the terminal has not measured.

## Evidence

Two display formulas can have disjoint source LaTeX columns yet center their
rendered glyphs over the same columns. Each previously borrowed nearly a full
blank row. The former height tolerance could accept more ink than the clip,
cutting scripts even where neighboring formulas were recognized.

The native GPUI suite also exposed three inline regressions after tightening that
budget. A standalone formula at the viewport top could not use a blank row below,
and a multiline inline source lost the height of its own earlier rows. Both were
being treated as if they shared a baseline with prose; fitting then crossed the
existing readable-size floor and preserved literal source instead of a bitmap.

## Decision

Mark neighboring formula rows independently of source columns. Inspect far
enough to see both ends of the maximum combined four-row borrowing span.
Divide shared blank rows at the midpoint, retaining the existing small margin;
occupied rows contribute zero presumed font-leading space. Fitting uses the
same strict height budget as clipping, tries compact style before reducing size,
and retains the minimum readable size and literal fallback.

When every source span is fully visible and has no other text on its row, retain
its complete row extent and allow one-sided free space. Mixed prose and partially
visible inline sources keep the existing last-visible-row anchor and symmetric
borrowing. Fitting, clipping and neighboring-formula ownership use the same row
extent; delimiter style, horizontal projection and copied source do not change.

The recognition evidence rules move into their own module because content
classification is separate from grid scanning and persistent positions.
For [#1448](https://github.com/Kuddev/pebrel/issues/1448), explicit delimiter pairs
accept short scientific subscripts, escaped sets and bounded parenthesized
arithmetic. Two uppercase letters such as `LC` inside explicit delimiters are
treated as a mathematical product. Longer shell names, paths and currency-like
strings keep the existing literal controls; bare delimiters still require
stronger evidence. The compact arithmetic recognizer has a fixed nesting bound.

## Rejected alternatives

- Increase clip height without shared allocation: makes overlap worse.
- Compare source columns to determine whether formulas can collide: displayed
  centering and compaction change their actual columns.
- Keep nominal size by allowing clipped scripts: loses mathematical content.
- Interpret every dollar-delimited word as math: breaks ordinary shell output.

## Consequences

Dense formulas can become smaller or fall back to source text when no readable
layout fits. The parser does not move terminal cells, scrollback or copied text.
The two-letter uppercase rule has deliberate ambiguity for shell variables
written with both opening and closing dollar delimiters.

## Validation

Existing regressions cover zero through four shared blank rows, fitted glyph
height and actual draw-plan clips, differing source columns, occupied prose,
scientific variable examples and non-math controls. The math layout regression
separately verifies that integral subscripts do not inherit the superscript's
italic correction, consistent with OpenType MATH and KaTeX side-script rules.

The complete existing GPUI overlay group passes on Windows (34 tests), including
the three native-CI regressions. The shared terminal-math group passes 82 tests
with one opt-in timing probe ignored. Its standalone cases measure the complete
re-laid-out ink against the owned clips, and preserve the mixed-prose baseline.

## Supersedes

None. Replaces the fixed prose-bleed and height-overrun choices in code.

## Revisit when

The terminal provides measured neighboring glyph bounds or an explicit block
layout contract that can allocate additional rows without guessing.
