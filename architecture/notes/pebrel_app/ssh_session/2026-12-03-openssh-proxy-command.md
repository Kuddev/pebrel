# Preserve OpenSSH ProxyCommand routes

## Status

Implemented; token regressions and Linux command-route execution passed.

## Context

Issue #185 reports an SSH alias working in the command-line client while the
built-in host connection times out. The expanded configuration parser retained
ProxyJump but discarded ProxyCommand, so configured tunnel commands became
direct connections. The original reporter's complete route is unavailable.

## Evidence

OpenSSH's [ssh_config manual](https://man.openbsd.org/ssh_config#ProxyCommand)
defines ProxyCommand as shell text through the end of the line. Its supported
tokens are `%%`, `%h`, `%n`, `%p`, and `%r`; host and port placeholders are optional.
Tokenizing and rejoining this text also removes quotes around executable paths.

## Decision

Keep the raw command from the successful OpenSSH configuration probe. Capture the
original host alias before a copied profile replaces the connection identity.
Expand documented tokens once when resolving the route, preserving the command's
own quoting and rejecting shell metacharacters in substituted host/user values.

Explicit per-host network settings override the configuration command. An explicit
jump still uses its own resolved route; a configured command takes precedence over
an inherited global proxy or jump. Include the prepared command in the existing
hashed pool identity so a changed route cannot reuse the previous transport.

Reuse the existing owned child-process byte stream, SSH handshake, host-key check,
authentication and cancellation. The command runs only when opening its route.
The fallback parser still rejects unsupported commands when OpenSSH expansion
fails, rather than silently replacing their route.

## Rejected alternatives

- Reuse the application's global proxy template verbatim: it requires `%h` and
  `%p` and does not implement the OpenSSH token contract.
- Run the command during host discovery: discovery must not execute a tunnel.
- Change global SSH proxy settings to imitate a host alias: this changes unrelated
  hosts and still loses the original command's quoting.

## Consequences

Adds transient route metadata without changing stored SSH profiles or credentials.
Moves expanded-config parsing into its existing configuration module. Quoted
executable paths and fixed-target tunnel commands retain their intended arguments.

## Validation

The production token module passed its two isolated Rust tests: quoted arguments,
original aliases, IPv6, all documented tokens, literal percent signs, fixed targets,
missing port placeholders, invalid tokens and rejected shell metacharacters.
An isolated Linux harness compiled the production configuration, route and proxy
stream modules. Real `ssh -G` output selected and executed the configured command,
returned its expected bytes, respected explicit direct override and produced a
different pool identity. Substituting the previous parser reproduced the lost
route. Full application and Windows command execution remain pending.

## Supersedes

None.

## Revisit when

OpenSSH changes its ProxyCommand token set or the host profile gains an explicit
command transport setting with different precedence.
