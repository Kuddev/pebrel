# Use the settings file time when comparing local and remote preferences

## Status
Accepted.

## Context
The [sync client](../../../../pebrel_app/src/sync.rs) compares two snapshot
timestamps. Newer scalar and key binding values win. Previously, building
the local payload during a pull stamped it with the time of the read. Any
remote update from an earlier second lost even if local preferences had
not changed for days.

## Evidence
An isolated Linux fixture set the remote timestamp to 1,700,000,000 and
varied the local file modification time by -60, 0 and +60 seconds relative
to it. Both snapshots set the same scalar and key combination to different
values. The old code chose the local values all three times. The existing
merge ordering calls for remote, remote and local respectively.

## Decision
Read the modification time and text from the same open file. Use whole
Unix seconds to match the wire format. A missing file is empty at time
zero. Fail the read on a metadata or text error. Retain the remote tie
break, the timestamp assigned at upload and the retry rule for a
precondition failure.

## Rejected alternatives
Always accepting the remote snapshot on pull would discard newer local
edits. A per-setting clock requires tracking deletions and new persistent
state across all writers.

## Consequences
This is still a file-level comparison. A change to a machine-specific
preference also advances the file time. Clock skew between devices and
edits within one second cannot be distinguished by this format.

## Validation
The timestamp regression passed all three orderings with real temporary
files. An offline fixture with no history also verified the local snapshot,
merged settings text, missing file and invalid UTF-8 handling.

## Supersedes
None. See also [snapshot consistency](2026-12-12-local-input-consistency.md).

## Revisit when
The payload tracks individual revisions or file changes independently
of the local filesystem clock.
