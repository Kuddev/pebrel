# Keep repeated log counts in the terminal projection

## Status

Proposed.

## Context

A log4j warning may wrap onto multiple physical lines. Its timestamp can change
on every emission, including in SSH output without local shell markers. A
repeat count must not change the text consumed by search, selection or PTY
applications. Hive and HBase prompts also need styling without changing cell
positions.

## Evidence

The [terminal snapshot](../../../../../../pebrel_terminal/src/render.rs) and
[pointer mapping](../../../../../../pebrel_app/src/gpui_shell/terminal/view/pointer.rs)
share source coordinates. The old inverse projection stopped on equality at
the top of a slot. For a slot with zero visual height this maps a click on
the following row to the first hidden row. Filtering after grid iteration
also indexes suppressed cells, which can unpack compressed history.

## Decision

Use [the existing vertical projection](../../../../../../pebrel_app/src/gpui_shell/terminal/native_results/viewport.rs).
Keep the entire first logical record and project only its repeated suffix to
zero height. Skip that interval in the inverse mapping even at exact equality.
Skip suppressed rows before indexing cells. The count lives in unused space
on the last physical row, not in a synthetic line. Search temporarily exposes
all records, while drag-copy continues to use the unmodified grid.

[Recognition](../../../../../../pebrel_app/src/gpui_shell/terminal/native_results/repeated.rs)
requires at least four adjacent, completed WARN or INFO records. Compare
cells and styles directly; only digits in a recognized leading timestamp may
vary. Reject hidden or extra content, including inline results. Revalidate
mutable rows every frame and reuse geometry for completed history only until
reflow, history loss or invalidation. Do not store a second copy of log text.

[Prompt chips](../../../../../../pebrel_app/src/gpui_shell/terminal/element/prompt_chip.rs)
are presentation-only. A matching live input or a nearby matching shell
banner is required; the painted span ends at `>`. Explicit application styles,
selection and alternate-screen input take precedence.

## Rejected alternatives

* Dropping duplicates during parsing loses timestamps, changes coordinates and
  makes it impossible to recover exact output after expanding.
* Matching arbitrary numbers or hashing displayed strings alone can conceal
  changed IDs, status codes or links.
* An unrestricted scrollback pass during repaint makes frame cost depend on
  the lifetime of the session and may permanently expand cold rows.

## Consequences

The recognizer bounds catch-up and hidden space to 256 rows or 32,768 cells,
whichever is smaller, and retains at most 32 groups. Records over eight rows,
unknown totals at a scan boundary, and rows without room for the count remain
ordinary output. This deliberately favors complete, readable source over
maximum compression. Disabling automatic command views restores raw display.

## Validation

See [recognition tests](../../../../../../pebrel_app/src/gpui_shell/terminal/native_results/repeated/tests.rs),
[GPUI interaction tests](../../../../../../pebrel_app/src/gpui_shell/terminal/view/reading/tests/log_repeats.rs)
and [prompt tests](../../../../../../pebrel_app/src/gpui_shell/terminal/element/prompt_chip/tests.rs).
The isolated Linux desktop fixture captures both prompts and a repeated group
through the production window capture command.

## Supersedes

None.

## Revisit when

If larger folds are necessary, first give all consumers a sparse source-row
iterator so the snapshot and overlays cannot grow with the entire hidden span.
