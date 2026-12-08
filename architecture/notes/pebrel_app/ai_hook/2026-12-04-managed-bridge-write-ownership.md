# Serialize managed bridge edits at the provider file

## Status

Implemented; all six managed-file regressions passed on Linux ARM64.

## Context

Several Pebrel profiles may share one provider's extension directory. The settings
operation lock belongs to the Pebrel profile, so it cannot serialize edits across
those profiles. Extended-provider adapters claimed the provider-file lock, while
the Pi and OpenCode bridge adapters entered the shared file writer without it.

## Evidence

With the provider-file lock held, the old shared installer still replaced the
bridge. Installation reads the bridge and ownership marker, optionally removes a
legacy file, then writes a new bridge and marker. These operations need one owner
to keep their ownership decision valid through publication.

## Decision

The shared managed-file installer/remover claims the existing atomic-file lock
before reading either bridge or marker. Keep the lease through migration and
publication. Remove the extended adapter's outer acquisition so callers cannot
deadlock by claiming the same lease twice. Missing integrations remain a no-op
during removal, without creating a provider directory.

## Rejected alternatives

- Rely on the settings-directory lock: separate profiles have separate locks.
- Duplicate locking in each provider adapter: the missing adapters caused this
  inconsistent ownership rule.
- Lock only the final write: the ownership decision can already be stale.

## Consequences

Concurrent operations return the existing busy error and can retry. Edited files
remain protected by the existing content/marker comparison. No new background
task, persistent preference or synchronization service is introduced.

## Validation

The old writer failed the held-lock regression. The new tests exercise refused
installation and removal under contention, unchanged bytes while locked, successful
retry after release, and no directory creation for an absent integration. Existing
migration, edited-file preservation and unchanged-byte tests run with the same
production managed-file and atomic-file modules.

## Supersedes

Moves provider-file lock ownership from the extended adapter into the shared
managed-file transaction.

## Revisit when

Provider extensions use an installation API with its own atomic ownership contract.
