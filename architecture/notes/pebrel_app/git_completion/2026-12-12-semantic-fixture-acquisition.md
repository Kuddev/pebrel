# Separate Git completion semantics from acquisition latency

## Status
Accepted.

## Context
Remote-guess tests execute accepted Git commands against a temporary repository.
The product stops interactive discovery after three seconds on every platform.

## Evidence
The [Windows job in #484](https://github.com/Kuddev/pebrel/actions/runs/39272806311/job/118129540418)
reported a deadline interruption before the first remote-guess assertion.
Reserving nextest slots cannot bound the host's process startup latency.

## Decision
Share snapshot acquisition, parsing, caching and candidate selection. In the
remote-guess and interrupted-filter fixtures only, run the metadata commands
through the existing synchronous Git test helper. Keep time and output limits
on the production transport.

## Rejected alternatives
Neither raising the interactive deadline nor retrying failed assertions tests
the distinction between an unavailable source and a valid empty repository.

## Consequences
The semantic fixtures still exercise real configuration, refspecs and refs.
Other integration tests continue to cover the production transport. No change
to runner scheduling, cancellation, cache lifetime or process cleanup.

## Validation
See `pebrel_app/src/git_completion.rs` for failed reads, cache reuse, independent
invalidation, cancellation and real remote-guess assertions.

## Supersedes
Only the acquisition timing requirement for remote guesses in the
[bounded fixture scheduling decision](../../scripts/ci/2026-10-04-bounded-git-semantic-fixtures.md).

## Revisit when
The native tests identify a failure in production transport itself.
