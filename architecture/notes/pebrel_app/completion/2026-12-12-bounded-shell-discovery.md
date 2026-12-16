# Bound the optional shell command source

## Status
Accepted.

## Context
The host catalog publishes once, after discovery. On Windows, PATH names
already exist when PowerShell is queried for cmdlets, functions and aliases.
Waiting indefinitely for that optional source also withholds every PATH name.

## Evidence
The previous call to Command::output collected both streams in memory and
waited for EOF. In a Linux process fixture the shell printed two names and
exited while a two-second descendant held the descriptors. The old call took
2.001 s. The shared probe returned the same bytes in 10.3 ms. This exercises
descriptor inheritance, not Windows startup latency.

## Decision
Use the existing [owned probe](../../../../pebrel_app/src/platform/process_output.rs)
for the [shell source](../../../../pebrel_app/src/display/command_completion.rs).
Allow ten seconds after attachment for cold module discovery and accept up
to 2 MiB of names (roughly 65,000 lines of 32 bytes each). Discard the entire
optional source on failure. Keep the hidden, non-interactive shell and
profile policy. The process adapter owns the child tree.

## Rejected alternatives
A timer around Command::output would leave the reader and process alive.
Publishing PATH first and updating it later would require a second catalog
generation and invalidation for every consumer.

## Consequences
A slow probe can still delay publication until its deadline. If discovery
fails, that process keeps PATH entries alone. The deadline applies to the
shell probe, not filesystem enumeration or process creation. The output
budget limits accepted bytes, not the size of a transient write between polls.

## Validation
A native shell fixture exercises complete output, deduplication with PATH,
nonzero exit after partial output, oversized output and timeout. The existing
process adapter tests cover child cleanup and cancellation.

## Supersedes
None.

## Revisit when
A supported installation exceeds the budget or the catalog supports refresh.
