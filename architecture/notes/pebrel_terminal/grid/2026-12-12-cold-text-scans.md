# Keep read-only text scans from warming an entire history

## Status
Accepted.

## Context
A hidden terminal may still have consumers such as a runtime tail reader.
Indexed access installs a dense row on its first use. A range read retained
every row it touched, even when the caller discarded the resulting text
immediately. Without more output there need not be another compaction pass.

## Evidence
On InstaBox x86_64 Linux, Rust 1.97.1 release, a 120-column, 34-row terminal
received 10,033 numbered short log lines with SGR color, a wide character
and a combining mark. Each case started with a fresh grid. The last row
was empty. A counting allocator measured one bounds-to-string call per case.

| Rows | Input | Allocations and growth calls, before / after | Live byte delta after dropping result, before / after |
| ---: | --- | ---: | ---: |
| 2,000 | Dense | 8,010 / 15 | 0 / 0 |
| 2,000 | Compacted history | 9,976 / 16 | 4,907,136 / 0 |
| 10,034 | Compacted history | 50,149 / 18 | 24,960,000 / 0 |

The first two results contained 71,964 bytes each and the last contained
361,188 bytes. All lines matched the input text without SGR. The 2,000 row
case models a bounded tail; the longer case is a whole-grid selection.
These are allocation requests, not process RSS or a latency benchmark.

## Decision
[Text extraction](../../../../pebrel_terminal/src/term/text.rs) appends
directly to one string. It borrows ordinary rows and reuses a scratch row
for packed input, including a wide character spanning a selection boundary.
The decoder is shared with indexed access. Borrow the backing only during
the copy, never when waiting for an indexed reader to publish its cells or
when consulting another row. The scratch row belongs to this one call.

## Rejected alternatives
Recompressing after a read requires mutable grid access and a second pass.
Decoding characters alone would duplicate the rules for cell flags, tabs,
combining marks and line length.

## Consequences
Repeated scans of the same untouched rows repeat decoding. Indexed reads
continue to initialize once, so ordinary display access keeps its cache.
This does not change the PTY, serialization, selection endpoints or limits.

## Validation
[Row tests](../../../../pebrel_terminal/src/grid/row/cold.rs) compare text
before and after compaction, inspect retained storage and exercise concurrent
indexed and temporary reads. The terminal library release suite passed on
the VM (442 passed, 2 ignored).

## Supersedes
None. Refines the text-read path in [cold scrollback](2026-12-12-cold-scrollback.md).

## Revisit when
Repeated polling of compressed rows dominates measured CPU cost, or a new
consumer needs to retain a borrowed row past the scan.
