# Resolve terminal formula fallback cells only after recognition

## Status

Proposed.

## Context

Scrolling through ordinary output repeatedly ran the GPUI math fallback collector before the scanner knew whether it would place a single formula. This was separate from the regular terminal snapshot. The context search above and below the viewport also indexed packed history cells, expanding the rows for subsequent readers.

## Evidence

In a 200-column, 50-row viewport the old collector visited 10,000 cells even when the cursor or an inline surface excluded all candidates. When two inline formulas shared a row it still resolved every other row for foreground and background fallback. This is excess work independent of the transport. It is not proof of the source of reported flicker on a particular remote machine.

## Decision

[Recognition](../../../../../pebrel_app/src/display/terminal_math/scan.rs) and style resolution remain shared by both renderers. [TerminalMathState](../../../../../pebrel_app/src/display/terminal_math.rs) lets GPUI defer its extra cell collection until visible candidates survive editing and projection checks. An empty result does not invoke the collector. A row mask deduplicates overlapping spans; collect whole rows so an ANSI background beyond the formula still blocks inline reflow. Existing renderers with an available cell slice need no second collection.

Use one scratch row for both context probes and text extraction. An excluded source row remains an opaque full-width obstacle without indexing its cells. No caches or retained copies are added to the session.

## Rejected alternatives

* Restricting fallback to exact formula columns loses suffix style barriers.
* Caching a second full styled grid adds allocation and invalidation work during unrelated terminal output, reflow, and theme changes.
* Skipping context entirely would silently remove formulas clipped by the viewport.

## Consequences

The extra collector scales with candidate rows, not with terminal height for ordinary output. Dense formula frames can still require every row plus a row mask. Recognition itself still consumes the bounded text grid. No end-to-end throughput guarantee follows from collector counts.

## Validation

[Scanner tests](../../../../../pebrel_app/src/display/terminal_math/scan/tests.rs) check the excluded-row barrier and verify packed history stays packed after a clipped display formula is read. [GPUI tests](../../../../../pebrel_app/src/gpui_shell/terminal/math_overlay.rs) enforce no fallback when there are no visible candidates and one fallback row for two formulas sharing a row. These work-count assertions run with the native suite instead of relying on timer thresholds.

## Supersedes

None.

## Revisit when

Reevaluate if recognition consumes a sparse grid, or if profiles show dense formula output rather than ordinary terminal output dominates frame time.
