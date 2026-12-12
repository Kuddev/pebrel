# Invalidate captured completion work at a command boundary

## Status
Accepted.

## Context
Background completion requests can be queued before a command runs but
start reading Git or manifest metadata after the source caches are reset.

## Evidence
A cache generation checked only at insertion cannot reject a request that
has not looked up its first snapshot yet. Some cached Git sources also
returned a partial vector as success after filtering was cancelled.

## Decision
Capture the pane session revision with the input and combine it with the
existing cancellation predicate for source reads and result selection.
Keep cache write ordering under the existing mutex. Reject cancellation
after filtering for all Git sources, including remotes and push refspecs.

## Rejected alternatives
Checking only the cache write still returns stale candidates. Cancelling a
shared caller token would also cancel unrelated requests using that token.

## Consequences
One atomic counter is shared per session. A queued request can stop before
starting a process, reading a manifest or falling back to command history.
Provider caches retain their two-second lifetime and execution scope.

## Validation
See pebrel_app/src/completion.rs for queued and independent requests and
pebrel_app/src/git_completion.rs for interrupted cached queries.

## Supersedes
None.

## Revisit when
The completion executor guarantees cancellation before every invalidation.
