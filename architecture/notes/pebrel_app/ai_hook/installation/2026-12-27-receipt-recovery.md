# Provider edits are independent of ownership receipt repair

## Status
Proposed for #454.

## Context
A hook file and the receipt are separate writes. An interrupted installation can
leave all desired handlers in the provider file but no receipt. During removal,
the provider file may already have been deleted by its owner.

## Evidence
The shared merge policy treated a receipt mismatch as a reason to rebuild the
whole provider file. Compact JSON with a final CRLF was normalized, and a global
empty-array cleanup removed unrelated event keys. Exact duplicates without a
receipt survived the first pass but not the next one.

## Decision
[Merge groups](../../../../../pebrel_app/src/ai_hook/installation.rs) tracks edits
to provider entries, not just agreement of the two receipts. Only remove an event
key when removing its last owned group. Preserve the first exact desired group
and retain the original bytes when no provider content changed. Local and remote
removal skip absent provider files. Keep existing edited-group rejection.

## Rejected alternatives
Reformatting on every repair makes users and external file watchers observe a
change when none is needed. Trust records are not an installation receipt and
are never generated or inferred by the installer.

## Consequences
No new persisted format or writer is required. Real changes to the installed
commands may still lead to a review; a stable file alone does not prove why an
external client prompted for trust.

## Validation
Shared tests cover CRLF, missing receipts, unrelated empty keys, duplicate
entries, edited commands and repeat installation. [Local](../../../../../pebrel_app/src/ai_hook/local/codex_hooks.rs)
and [remote](../../../../../pebrel_app/src/ai_hook/remote/tests.rs) fixtures cover
removal after an external deletion.

## Supersedes
None. Extends [no-op stability](2026-10-06-hook-noop-stability.md).

## Revisit when
Providers change their ownership semantics or support a single transactional
write of handlers and installation receipts.
