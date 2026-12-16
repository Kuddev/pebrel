# Local inputs across a WebDAV round trip

## Status

Accepted.

## Context

The [sync client](../../../../pebrel_app/src/sync.rs) merges selected settings
and the most recent 2,000 eligible history records. It may fetch a remote
snapshot between reading the local files and applying the merge. A failed
conditional upload can add another round trip.

## Evidence

With a synthetic transport, appending a command during the first fetch lost
the command on writeback. Clearing history during the fetch restored the old
lines. An empty remote skipped writeback but uploaded the pre-clear snapshot.
After a precondition failure the second merge could discard local edits.
Separately, treating an unreadable file as empty allowed a successful write
to replace its original bytes.

## Decision

Only missing files represent empty inputs. Read the history tail and settings
again before writing either. Compare both against the inputs used for the
merge and abort on an observed conflict. For an empty remote, refresh the
local payload before the first upload. Rebuild the local side of a retry from
disk, keeping the initial upload timestamp for precedence.

## Rejected alternatives

Reusing a stale payload with a fresh ETag protects only the remote side.
Holding a local lock during the network wait could block command recording
and would not cover edits by other processes.

## Consequences

An empty remote costs an additional local read. A conflict can require a new
sync request. Comparisons cover settings text and the eligible history tail;
they do not serialize writers between the last check and a filesystem write.
The file format, opt-in policy and retry limit remain unchanged.

## Validation

The isolated tests in [sync.rs](../../../../pebrel_app/src/sync.rs) cover
unreadable files, changed preferences, appended and cleared history, missing
files and stable ordering at the retention limit. The transport fixture also
checked the outbound payload after first-contact and retry races.

## Supersedes

None.

## Revisit when

History writers share a transaction boundary or the sync payload acquires
per-record deletion semantics.
