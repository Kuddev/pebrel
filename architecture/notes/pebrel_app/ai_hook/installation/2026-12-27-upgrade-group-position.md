# Keep unrelated hook indices stable across command upgrades

## Status
Proposed for the upgrade path investigated in #454.

## Context
The provider groups handlers under each event. A user can insert commands before
or after the group installed by Pebrel. Even when no-op reconciliation is stable,
a real command upgrade can change the positions of unrelated handlers.

## Evidence
In the reported CLI version, [handler discovery](https://github.com/openai/codex/blob/36650394c5b38c2990ccf2a3457165ca3e9d9726/codex-rs/hooks/src/engine/discovery.rs#L664-L679)
looks up state using the source, event and both indices. It separately compares
the [normalized handler identity](https://github.com/openai/codex/blob/36650394c5b38c2990ccf2a3457165ca3e9d9726/codex-rs/hooks/src/engine/discovery.rs#L766-L792).
Moving an unchanged handler therefore matters even if its JSON is identical.
Replacing the middle group of `[user A, old, user B]` by removing and appending
produced `[user A, user B, new]`, changing B's lookup key.

## Decision
The [shared merge policy](../../../../../pebrel_app/src/ai_hook/installation.rs)
replaces one exact recorded group with its single successor at the existing index.
An existing exact successor is not reinserted. Duplicates, removals, absent events,
and ambiguous multi-group changes retain the existing reconciliation rules.

## Rejected alternatives
Sorting commands or always appending a replacement changes user order. Copying
approval records would make decisions that belong to the provider and user.

## Consequences
No new metadata or provider-specific state edits. A changed command can still
require review. Removing a duplicate or an entire group can still shift indices.
This does not establish the cause of every prompt in the desktop client.

## Validation
The shared regression exercises the three common events when upgrading the
helper and event contract, then repeats installation and removes it. The
[local adapter](../../../../../pebrel_app/src/ai_hook/local/codex_hooks.rs)
checks both a legacy command and a relocated helper between two user groups.
Edited commands are still rejected; a pre-existing replacement is not duplicated.

## Supersedes
None. Extends [no-op stability](2026-10-06-hook-noop-stability.md) to actual replacements.

## Revisit when
Providers change how they identify handlers or Pebrel starts installing multiple
groups per event.
