# Preserve the published 2.6.7 baseline

## Status

Proposed for review with the pinned main release gate.

## Context

The batch counter follows published manifests to reject a second count of the
same defect after a port. The 2.6.7 packages were built directly from main.

## Evidence

The [public release](https://github.com/Kuddev/pebrel/releases/tag/v2.6.7)
points to `905056c84ce2522a3e2ab7db245f60192ef71a11`. Its tree includes the
[published fixes](../../../docs/release-notes/v2.6.7.md) but no
`packaging/release-batch.json`. Reading the previous batch from this tag
therefore failed before counting even one new fix. The preparation manifest
at `be6192a7c` lists 25 identifiers that correspond to fixes in these notes.

## Decision

When the v2.6.7 manifest is absent, verify the exact tagged commit, use those
25 identifiers and the issue IDs from the published Fixed section, then
continue the normal manifest walk at v2.6.6. The preparation commit is
historical evidence only. The check runs using public history alone.

## Rejected alternatives

Moving the tag would change the public package source. Treating a missing
manifest as an empty history would allow repeated fixes to count again.

## Consequences

Other missing tags and manifests still block release. A reviewer must still
identify duplicate fixes filed under new IDs or without issue references.

## Validation

The Git fixture checks a mismatched commit, a valid direct release, traversal
to the previous ledger and a later missing manifest. The public tag walk
must include both `issue-1187` and the older `issue-1134`.

## Supersedes

None. Extends the [pinned source decision](2026-12-01-complete-main-release-source.md).

## Revisit when

A replacement ledger includes audited historical identifiers independently
of the published trees.
