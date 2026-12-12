# Bound command history updates and ranking

## Status

Accepted.

## Context

[Command history](../../../../pebrel_app/src/nebula_history.rs) keeps up to 5,000
distinct commands per scope. Eviction uses last submission, while hints and
search prefer frequency and break ties by recency. Fuzzy scores determine
admission only. Moving a repeated command or evicting the oldest used to
rewrite every position. A short result list still sorted every match.

## Evidence

One Linux release sample (Rust 1.97.1, memory only) filled one pool with
5,000 distinct 46-byte commands, submitted another 2,000 and then repeated
2,000 retained commands. The two update batches went from 484 and 478 ms
to 0.60 and 0.25 ms. For 16 queries returning eight rows from that pool,
cumulative allocation requests fell from 8,386,976 to 6,144 bytes for a
common prefix and from 21,560,384 to 2,139,968 bytes for three fuzzy terms.
These samples count allocator requests, not resident memory.

## Decision

Share one command string between a lexical index and a submission-ordered
map. Move only the resubmitted command and remove the oldest entry from both
indexes on overflow. Use the submission key itself to break frequency ties.
Keep only the requested best matches in a heap, growing it as matches arrive
instead of allocating the caller's limit. Single suffix lookup keeps its
one-pass best candidate.

[CommandQuery](../../../../pebrel-completions/src/command_search.rs) checks all
the same fuzzy atoms for history without computing unrelated prefix tiers
or allocating a lowercase copy for each matching word.

## Rejected alternatives

Using frequency for eviction would keep stale commands. Sorting every result
retains temporary storage proportional to the match count. A separate fuzzy
parser would duplicate case, normalization and punctuation rules.

## Consequences

Tree nodes cost space and allocation work. In the same sample initial fill
took 1.21 instead of 1.12 ms. Appending and repeating requested 352,808 and
97,376 bytes instead of 340,360 and 92,000, despite fewer allocations. The
trade favors bounded update work and small queries. File order, JSONL format
and scope identities do not change.

## Validation

The history tests compare limited results with full sorting, including zero
and unbounded requests, and check eviction after reuse, shared ownership,
cancellation and scope isolation. The matcher tests compare admission with
single-field scoring, including Unicode, punctuation and oversized queries.

## Supersedes

None.

## Revisit when

Reassess the indexes if the per-scope cap changes substantially or large
result lists, cold loading or retained tree nodes dominate measured costs.
