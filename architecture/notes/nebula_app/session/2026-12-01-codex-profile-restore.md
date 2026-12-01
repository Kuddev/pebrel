# Preserve the selected Codex profile across cold restore

**Status:** Implemented in the stable candidate for #1146.

**Context:** A thread ID identifies the conversation, but does not select the
configuration profile used to launch the CLI. Profiles may use different servers.

**Evidence:** For a named launch, the v2.6.4 snapshot command builder produced
`codex resume thread-1`. The profile was absent even when the thread ID survived.

**Decision:** Store the literal name from a direct `-p` or `--profile` launch as
an optional pane attribute of the saved agent. Clear the live name at command end.
Validate the name again when building the shell command. Keep the profile for
both exact restore and the missing-thread chooser.

**Rejected alternatives:** Storing a whole command would also retain prompt text
and unrelated options. Looking up a provider name cannot distinguish two profiles
with the same provider; loading its settings is unnecessary.

**Consequences:** Old snapshots omit the field and retain their previous behavior.
Wrappers and profiles expressed through shell expansions are not inferred.

**Validation:** The profile parser tests cover direct options and ambiguous input.
The GPUI regression exercises shell submission, hook identity, JSON persistence,
PTY restore and a subsequent unprofiled command.

**Supersedes:** None.

**Revisit when:** The CLI reports the active profile through a trusted pane-scoped
event, or additional shell invocation forms need to be supported.
