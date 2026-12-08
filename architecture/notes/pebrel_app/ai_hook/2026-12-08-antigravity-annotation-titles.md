# Antigravity conversation titles

## Status

Implemented for local conversation hooks and pane-owned presence probes.

## Context

Antigravity persists its conversation name independently of the latest user
message. A short follow-up can replace an informative tab name, and on Windows
a ConPTY child can overwrite the OSC title with its executable or MCP name.

## Evidence

The report includes the CLI's annotation format and the console titles observed
in five live Windows panes. [Issue #1176](https://github.com/Kuddev/pebrel/issues/1176)

## Decision

Read the top-level title from the bounded local annotation file for the active
conversation UUID. Local hook handling uses the existing probe worker. A unique
foreground presence lock can refresh the title after a rename. SSH and WSL
presence probes use guest identities and skip host annotations. The tab still
prefers an explicit provider title and respects the user's static or manual name.

## Rejected alternatives

Editing the CLI's title command would replace user configuration. Looking up
the most recently modified annotation would mix independent panes. Reading a
file in the tab renderer would put filesystem latency on the UI thread.

## Consequences

A missing or unreadable annotation leaves the hook's latest user text available
as a fallback. An ambiguous set of locks cannot select an annotation.

## Validation

The hook regression uses a temporary home to rename a conversation, then sends
the same payload over the remote transport. The presence and tab tests cover
ambiguous locks, conversation switches, static tabs and ConPTY child titles.

## Supersedes

None.

## Revisit when

Antigravity supplies an authoritative conversation title in its hook payload.
