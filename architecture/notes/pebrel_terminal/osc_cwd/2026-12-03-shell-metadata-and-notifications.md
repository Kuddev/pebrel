# Standard shell metadata and guest notifications

## Status

Implemented; local Windows and WSL validation completed. Native macOS validation
is pending the platform CI run.

## Context

WSL programs can send iTerm2-compatible directory and notification reports through
ConPTY, but Pebrel accepted only SetUserVar and inline images in OSC 1337.
The WSL Bash prompt bootstrap also reported completion without installing an
execution-start marker, leaving command duration and running state incomplete.

## Evidence

- The [iTerm2 escape-code specification](https://iterm2.com/documentation-escape-codes.html)
  defines CurrentDir as a raw path and Notification text fields as Base64 UTF-8.
  The authoritative website repository was checked on 2026-12-03.
- A Debian process through Windows ConPTY preserved OSC 1337, OSC 133, and
  the authenticated OSC 777 hook envelope without changing their payloads.
- The WSL prompt bootstrap installed the accepted-command PS0 report, whose
  contract expects an existing OSC 133 C after it; that start marker was absent.

## Decision

Parse CurrentDir into the existing directory event without URI percent decoding.
Parse Notification title, subtitle and message into the existing text notification
event in that order. Do not resolve remote attachment paths on the local machine.
Keep text metadata bounded separately from image payloads, and discard oversized
frames completely instead of parsing their buffered prefix.

Install the WSL Bash execution-start PS0 once before the existing command-text
report is composed. Preserve the user's PS0, actual exit status, login shell and
existing configuration. Report WSL paths with CurrentDir so literal percent signs,
spaces and UTF-8 names retain their identity.

All platforms use the existing terminal event, pane lifecycle and notification
delivery paths. Shell markers describe command execution; authenticated hooks
describe Agent activity. Notification prose does not establish running, waiting
or completion state. Hook ordering and pane ownership are unchanged.

## Rejected alternatives

- Interpret notification text as a task state: ordinary output can contain the
  same words without reporting an execution boundary.
- Add another WSL transport: the actual ConPTY stream preserves these frames.
- Reuse image-sized metadata buffers: directory and notification reports do not
  need multi-megabyte allocations.
- Decode CurrentDir as a URL: a literal percent-encoded-looking filename would
  silently become a different path.

## Consequences

No new setting, persisted state, dependency or notification service is introduced.
OSC 1337 notifications retain the existing visibility, preference and activation
policy. Bash command-start integration uses PS0 on Bash 4.4 or later; the native
Bash/zsh paths retain their existing shell integration.

## Validation

- Eight OSC 1337 parser tests passed, including all byte split positions,
  BEL/ST terminators, UTF-8, invalid input and metadata budgets.
- Ten application tests passed for directory/state/notification delivery,
  authenticated guest hook edges, duplicate completion, policy and pane activation.
- Debian ran 16 remote-hook tests and 37 shell integration tests successfully;
  three platform-dependent shell tests were skipped.
- The real WSL Bash/ConPTY path reported one start and one completion for each
  of exit codes 0, 1 and 7, preserving the user's PS0.
- Architecture validation passed. These results do not represent a native
  macOS notification-center screenshot or a Linux desktop D-Bus delivery capture.

## Supersedes

None. OSC 7501's separate status and notification-ownership contract is unchanged.

## Revisit when

A released shell emits another documented metadata form, or a transport capture
shows frame loss before the shared parser.
