# Clickable cells across terminal layout margins

## Status

Proposed for shared desktop terminal hints.

## Context

An application can print one path through an automatic terminal wrap or paint
it in separate, padded rows. The latter lacks a WRAPLINE flag. The existing
table logic relies on borders that plain command output does not have. Shell
quotes next to unmatched closing parentheses can also leak into an open target.

## Evidence

The old matcher returned `E:/'` for `disk_usage('E:/').free`, including the
quote in the dashed range. After stepping over an unmatched closing bracket,
postprocessing inspected the discarded bracket instead of the preceding cell.
The original default path pattern also required a character after the separator
inside quotes. Real terminal fixtures reproduce both that suffix and the missing
second-row dash on an independently painted continuation.

## Decision

Use the same mouse match traversal for persistent dashes and pointer hits. The
built-in grammar may continue HTTP(S), file URIs and already recognized local
paths only at the physical right edge (allowing two padding cells), with
consistent left padding, a matching closing quote or path/query evidence. A
regular adjacent line is not evidence on its own. Do not extend an unquoted web
origin with a sibling name. Bound hard-row discovery to 32 fragments and 64 KiB;
exclude incomplete over-budget targets. Keep the visible ranges separate from
the target text, including for a prefix just above the visible viewport. Check
membership in the actual fragments on release and revalidate against the current
grid before activation. The terminal core, PTY bytes, normal text selection,
custom regex grammar and OSC 8 targets do not change.

## Rejected alternatives

Trimming the final launch argument leaves incorrect dashes and clickable quotes.
Joining hard newlines globally merges unrelated output and changes ordinary
search. Inserting a slash or following the shortest preview invents a target.

## Consequences

There is no infallible way to infer arbitrary hard wraps from plain text. A
short ambiguous word may remain separate. Explicit OSC 8 links and native soft
wraps remain preferable. The added scan inspects a bounded margin before doing
continuation work and does not touch the filesystem.

## Validation

[Grid cases](../../../../../pebrel_app/src/display/hint/wrapped_tests.rs) check
quoted roots, punctuation, visible suffixes, independent targets, budgets and
redraw. [Pointer tests](../../../../../pebrel_app/src/gpui_shell/terminal/view/pointer/tests.rs)
exercise the real gesture with a deterministic copy action instead of launching
an external handler.

## Supersedes

None. Extends the [table decision](2026-10-15-table-link-continuations.md)
without relaxing ordinary hard-line boundaries for generic search.

## Revisit when

New producer recordings identify a different layout boundary or native link
identity becomes available.
