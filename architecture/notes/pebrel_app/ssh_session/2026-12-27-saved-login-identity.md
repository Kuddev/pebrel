# SSH login identity across host import and PAM

## Status
Implemented in the working tree.

## Context
Importing a CSV after previously connecting could prompt for the same password
again (#1285). Some servers use keyboard-interactive for the login password.

## Evidence
The editor omits port 22; CSV preserves it. Credential lookup uses the exact
saved identity. A recent host may have a credential but no managed profile.
The 20-entry recent list can evict a still-configured alias. Previously the
import then stopped considering that alias, even though the host picker still
showed it. A separate port column also rejected bare IPv6 addresses.
PAM prompts never offered storage, and cancellation of a second factor could
remove an existing login password. If the server advertised the interactive
factor only after a manually entered password, the earlier plan had already
skipped that method. A partial success also discarded the user's save choice.

## Decision
[Import](../../../../pebrel_app/src/ssh_profiles/exchange.rs) matches exact keys first,
then an unambiguous existing direct identity using the profile address comparison.
Preview, commit and visibility restoration share the rule. Both workers include
the host picker's bounded literal alias discovery, including hidden aliases, not
only recent destinations. CSV copies cannot redirect existing identities. A
separate port brackets the entire bare IPv6 host. Usernames are case
sensitive. Compare ports numerically and parse IPv6 at the same boundary as
validation, so a final `:22` in a bare literal remains part of the host. Only
permit an implicit/explicit port-22 match when the local profile check does
not find a different or unresolved configured port. Both the preview and
commit workers check this policy without running `ssh -G` or `Match exec`.
No secrets pass through CSV. A copied host remains independent.

[Authentication](../../../../pebrel_app/src/ssh_session/auth.rs) keeps the existing
server method negotiation. Only a recognized, hidden initial login question may
use a saved password or offer opt-in storage. Store an answer only on successful
authentication, carrying an opted-in first factor in a zeroizing buffer until
all remaining challenges succeed. Revisit an interactive step only if policy
allowed it and the server did not offer it on the first pass. An accepted login
is never reused for a second challenge. Do not forget a password just because
it was loaded, a second factor failed or a prompt was cancelled. Interactive-only
mode does not offer storage.

## Rejected alternatives
Global credential rewriting or matching by resolved hostname could mix accounts,
aliases or copies. Matching every occurrence of “password” includes one-time
passwords. Sending text to the terminal bypasses the authentication boundary.

## Consequences
No persistence migration. Ambiguous identities are not guessed. The bounded
config check conservatively disables the implicit-port shortcut for advanced
or unreadable user configs and when its parsing budget is exhausted. Exact
identities and comparisons with identical written ports remain available.
Unknown prompts still need manual input. Previously deleted passwords must be
entered again.

## Validation
[Import tests](../../../../pebrel_app/src/ssh_profiles/exchange.rs) cover recent,
managed, copied and ambiguous identities. [Loopback cases](../../../../pebrel_app/src/ssh_session/agent/tests.rs)
exercise PAM-only challenges. Native credential store acceptance is separate.

## Supersedes
None.

## Revisit when
The host model assigns opaque identities to all profiles or the client supports
explicit per-host PAM policies.
