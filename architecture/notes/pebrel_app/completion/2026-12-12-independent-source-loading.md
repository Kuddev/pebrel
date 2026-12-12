# Load command history independently of directory reports

## Status
Accepted.

## Context
The terminal processes local directory reports on the event thread.
Accessing the directory service through the shared completion state also
loaded local, SSH and WSL command logs and built their prefix indexes.
Conversely, reading just the history initialized directory persistence
and command discovery. On Windows discovery also starts PowerShell.

## Evidence
On InstaBox x86_64 Linux with Rust 1.97.1 release, two isolated processes
each created 5,000 distinct commands per log. The directory service and
empty PATH catalog were initialized first. A counting allocator measured
one call to the previous or current directory recorder using the production
history readers, directory worker and command discovery.

The previous call requested 12,478,845 bytes in 130,025 allocations; the
new call requested 444 bytes in 6 allocations. These are process-wide
requests during that call, not retained bytes. The cost of loading command
history moves to first use. Both processes then resolved all 15,000
prefixes with the expected suffix.

## Decision
Keep the [history mutex](../../../../pebrel_app/src/completion.rs) in its
own once cell. Use the existing global directory service and retain local
prompt command warm-up. For foreign queries, the application adapter
passes no local catalog to the [engine](../../../../pebrel_app/src/display/suggest_engine.rs);
the cache key no longer depends on unrelated host discovery.

## Rejected alternatives
Moving all sources to a new background task would still read the logs
unconditionally and would require ordering its result with recording and
clearing history. Delaying command discovery until typing could leave
the first local suggestion without its command catalog.

## Consequences
A first query or command record may still pay for command history.
The directory service can still seed its database from the local log
when the database is absent. Its lifecycle and the command history
revision and locking rules do not change.

## Validation
An offline fixture ran the directory regression and eight command
lookups through the inline and popup calculations for local, WSL, SSH
and nested shells, with filesystem candidates disabled. The full
application tests exercise requests and the shared history integration.

## Supersedes
None.

## Revisit when
First-command history initialization causes a measured input stall.
