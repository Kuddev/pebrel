# Literal program arguments in workspace snapshots

## Status
Stable-line adaptation of #1009.

## Context
The CLI already separates `-e` into a program and individual arguments. A
configured Windows shell, in contrast, can include prequoted command fragments.

## Evidence
In [the v2.6.4 Windows child probe](https://github.com/Kuddev/pebrel/actions/runs/46909676154),
`two words` became two arguments and the following empty argument disappeared.
The same child received all four values when launched directly.

## Decision
Persist a distinct `Command` launch kind. Use the existing native argv encoder
only for this kind, including after copy or recovery. A command owns its input;
interactive welcome and agent recovery commands must not be typed into it.

## Rejected alternatives
Escaping every launch would double-quote existing shell fragments. Inferring
the mode from the executable is ambiguous: PowerShell can be either kind.

## Consequences
Old shell snapshots keep their previous meaning. There is no reliable way to
infer which old snapshots originally came from `-e`. Explicit WSL directories
stay a single unquoted value until the final Windows command-line encoder.

## Validation
`explicit_command_kind_and_literal_arguments_survive_copy_and_restore` checks
JSON, old snapshots and duplicate launch conversion. The Windows executable
probe inspects the child's actual argv rather than the stored snapshot.

## Supersedes
None.

## Revisit when
The shell integration and stored profile formats also accept only literal argv.
