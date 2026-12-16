# Publish the host command catalog once

## Status
Accepted.

## Context
The [completion key](../../../../pebrel_app/src/completion.rs) includes the command
count so a previously empty query can be retried after background discovery.
The terminal computes that key during a frame. The worker used to hold the same
mutex across fuzzy scoring, sorting and popup item construction.

## Evidence
On an x86_64 Linux InstaBox VM, a worker borrowed 20,000 names under the old
mutex. A second thread calling the production generation function did not
finish while the guard was held for ranking and a deliberate 100 ms wait.
It returned 20,000 once the guard was dropped. The delay was imposed by the
fixture to expose lock ownership, not measured rendering latency.

## Decision
Separate starting discovery from publishing its result. A process-wide Once
starts the existing background task. The [command source](../../../../pebrel_app/src/display/command_completion.rs)
publishes its complete vector into a OnceLock. Readers use get, never waiting
for a scan or for another reader. Before publication the local list is empty
and its generation is zero.

## Rejected alternatives
Returning zero on a failed try_lock would make an already published catalog
appear to disappear and repeatedly invalidate requests. Cloning the vector
per request would copy each command solely to release the lock earlier.

## Consequences
The host list lives for the process lifetime, as before. The published length
still invalidates previous empty results when commands become available.
Remote suggestions continue to use their guest sources.

## Validation
The VM fixture read the generation 10,000 times while the catalog was borrowed
and compared the first 256 ranked names. The suggestion engine test keeps the
same input and checks both inline and popup results across publication.

## Supersedes
None.

## Revisit when
Command discovery supports refresh or replaces a published snapshot. Updates
that preserve the list length would require an explicit generation.
