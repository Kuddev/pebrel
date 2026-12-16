# Revalidate SSH trust at first-use confirmation

## Status
Accepted.

## Context
Confirmation runs asynchronously. Two connections to the same endpoint can
both observe an unknown key before either user decision has completed.

## Evidence
Appending immediately after confirmation could duplicate an identical pin or
add a second, conflicting key. An unsuccessful save still admitted the session.

## Decision
After approval, take the existing application writer lock, open a regular file
without following leaf links, and repeat verification on the append handle.
Reuse an identical pin, refuse a conflict and append only while still unknown.
Reject a failed write. Do not hold a file or lock during user interaction.

## Rejected alternatives
Replacing the entire file to add one record risks overwriting unrelated changes
and metadata. Blind append cannot distinguish a stale confirmation from a new
trust decision.

## Consequences
Existing file permissions and unrelated bytes stay intact. The lock serializes
Pebrel writers only. An external OpenSSH writer does not participate in this
lock; the length check is not an atomic cross-tool transaction.

## Validation
See the SSH session confirmation tests and the platform regular-file tests
for competing decisions, denial, link rejection and first-use file creation.

## Supersedes
None.

## Revisit when
The shared SSH library offers a transactional first-use confirmation API.
