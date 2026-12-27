# Interpret OpenSSH expansion as values, not configuration syntax

## Status
Proposed while investigating #185.

## Context
The local config reader understands quoting and comments. The preferred `ssh -G`
path receives the values **after** that parsing. It is not another copy of the
original file. A Windows adapter alias may have consecutive spaces, a literal
apostrophe or a number sign after a space. Identity paths can have the same
characters.

## Evidence
With an isolated `-F` file, the system client prints `bindinterface Lab #3` for
`BindInterface "Lab #3"`. Applying the source-file tokenizer again selected
`Lab`. For `Team's VPN` the tokenizer detected an unmatched quote and discarded
the whole directive. A similar loss of an explicit agent selector can incorrectly
make a custom endpoint look absent. Neither observation establishes the actual
configuration of the reported virtual network.

## Decision
[Expanded configuration](../../../../pebrel_app/src/ssh_session/config.rs) splits
the key from the value once. The conservative file fallback retains its own
quote and comment grammar. The home path adapter receives a literal in either
case. Only a structured directive such as [RemoteForward](../../../../pebrel_app/src/ssh_session/remote_forward.rs)
splits further into fields. Keep the existing command-template and forwarding
policies, first-match precedence and route selection.

## Rejected alternatives
Changing the shared file tokenizer would treat real source comments as data.
Stripping quotes heuristically cannot distinguish a literal apostrophe from
syntax already consumed by OpenSSH. Ignoring failed interface selection could
send traffic through a different route.

## Consequences
No writes to user settings or SSH configuration. No new protocol, fallback
route, dependency or cache. Only parsing changes; actual interfaces must still
be available to the platform's socket adapter.

## Validation
[Regression tests](../../../../pebrel_app/src/ssh_session/tests.rs) cover expanded
and original lines, CRLF, path punctuation, whitespace, explicit agent selection
and a Windows system-client probe. Local tests compare real config-only OpenSSH
output for six aliases and five synthetic paths without making a network connection.

## Supersedes
None. Extends [source binding](2026-12-27-bind-address.md).

## Revisit when
OpenSSH adds a structured configuration output mode or changes its scalar encoding.
