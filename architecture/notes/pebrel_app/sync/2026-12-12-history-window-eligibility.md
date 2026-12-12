# Check record eligibility before selecting the history window

## Status
Accepted.

## Context
The history loader rejects entries filed under the wrong category. Sync
previously flattened all local files before validation, losing that check.
On merge, rows unreadable by the loader could occupy the bounded transfer
window before the write path rejected them.

## Evidence
With one valid and one misplaced row in each of two files, the outgoing
tail had four rows instead of two. In a separate offline merge, 2,000
malformed rows with later timestamps evicted the only valid command.

InstaBox x86_64 Linux, Rust 1.97.1 release: selecting 2,000 of 50,000
synthetic local entries with 1,250 distinct out-of-order timestamps used
402,017 allocation or growth calls before and 202,011 after. Cumulative
requested bytes fell from 67,784,426 to 32,629,392. Live allocation growth
was 109,558 bytes in both runs. Each version was measured once, excluding
file I/O, input construction and the reference sort.

## Decision
The [loader](../../../../pebrel_app/src/nebula_history.rs) and transfer
selection share command and scope validation. An outbound local row must
also agree with its source file. An incoming record must fit on one physical
JSONL line; escaped newlines in a command remain valid.

Reuse the bounded ranking heap for the newest eligible rows, ordering by
timestamp and then input position. Reverse its result to emit oldest first.
[Merge](../../../../pebrel_app/src/sync.rs) still deduplicates exact lines
before selecting the tail. Local reads retain repeated submissions.

## Rejected alternatives
Filtering after truncation leaves gaps that cannot be filled without another
pass. Reclassifying misplaced local rows would upload commands that do not
participate in local history.

## Consequences
Selection parses each candidate once and retains at most 2,000 ranked
references. File buffers, the exact-line merge set and writeback ordering
have separate costs. The on-disk format and transfer limit do not change.

## Validation
The sync regressions compare against a stable full sort across files and
exercise malformed, misplaced, repeated and multiline inputs. The VM
comparison also matched the reference sort for all 2,000 returned lines.

## Supersedes
None. Extends [local retention](2026-12-12-history-retention.md).

## Revisit when
Record identity, tie ordering or per-file retention policies change.
