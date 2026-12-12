# Preserve the effective scalar value across preference edits

## Status

Implemented.

## Context

The [shared settings reader](../../../pebrel_settings/src/lib.rs) folds ASCII
case and takes the last value. The [Windows shell reader](../../../pebrel_terminal/src/tty/windows/mod.rs)
can take the first. Multiple shortcut bindings are intentional records in
the same file.

## Evidence

Given two entries each for tab sleep and command-history persistence, the
old update changed the first entry but reloading still disabled sleep and
enabled history writes. A separate shortcut save returned success for a
file containing invalid UTF-8 and replaced the unrelated preferences.

## Decision

Update an addressed scalar once at its first occurrence and suppress its
later duplicates. For repeated requests in one batch use the last value.
Leave other keys and ordered shortcut records alone. Share the file read
policy with [shortcut persistence](../../../pebrel_settings/src/keybinds.rs):
only a missing file starts empty.

## Rejected alternatives

Replacing only the last entry leaves first-match readers stale. Rebuilding
the file from a map loses comments, repeated bindings and unknown values.
Caching parsed preferences across loads could hide edits by other processes.

## Consequences

The text format and defaults are unchanged. Lowercase reads borrow the key;
boolean aliases compare directly. Mixed-case queries still fold ASCII case.
Unreadable files must be repaired before saving.

## Validation

The owning modules test mixed-case duplicates, missing keys, repeated saves,
empty values, ordered bindings, fresh files and byte preservation on error.

## Supersedes

None.

## Revisit when

Settings move to a different format or gain additional multi-value keys.
