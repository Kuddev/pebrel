# Keep the WebDAV transfer limit separate from local history retention

## Status
Accepted.

## Context
The [sync client](../../../../pebrel_app/src/sync.rs) exchanges at most 2,000
eligible records across local, WSL and SSH command histories. Local recording
appends independently, and [ranking](../../../../pebrel_app/src/nebula_history.rs)
counts repeated submissions, including identical commands in the same second.

## Evidence
An isolated fixture started with 2,301 local submissions including an exact
repeat, and one older WSL record. A merged tail with a new local command and
an SSH command replaced the local file with 1,999 records and emptied WSL.
The earlier commands were absent from the transfer, not deleted by the user.

## Decision
Keep the checked file contents until writeback. The transport still uses
stable timestamp order, whole-line deduplication and the existing cap. For
each destination, subtract all existing records from the incoming set, then
merge only missing lines in stable timestamp order. Preserve local repeats
and leave categories without additions untouched. Recheck the destination
contents before rewriting it.

## Rejected alternatives
Raising the packet cap just moves the loss boundary. Appending imported rows
without regard to time makes older commands appear newer. Deduplicating the
entire local file alters usage counts.

## Consequences
An affected category may require sorting more records than the transfer
contains. Unchanged categories avoid writes. The checked files remain in
memory during the local merge, not across a network wait. The existing
check-to-write race and lack of a multi-file transaction remain.

## Validation
The isolated fixture now retains both repeats and the WSL record, adds each
import once, and sends at most 2,000 rows. Applying the same merge again
reports no history change. Tests in the sync module cover an older category,
out-of-order timestamps, repeated submissions and duplicate imports.

## Supersedes
None. Extends [local input consistency](2026-12-12-local-input-consistency.md).

## Revisit when
The protocol adds per-record deletions or the history store changes its
retention, writer coordination or ranking model.
