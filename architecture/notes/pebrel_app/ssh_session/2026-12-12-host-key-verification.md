# SSH host key verification before first use

## Status
Accepted.

## Context
Only an unknown host key is eligible for a first-use confirmation.
Matching protected records and changed keys must not enter that path.

## Evidence
The previous lookup split each line on literal spaces and expected the host
in the first field. Indentation, tabs and OpenSSH markers can move these
fields. A normal matching entry can also precede a revocation.

## Decision
Select the endpoint before parsing key material. Reuse the SSH configuration
pattern matcher, ssh-key host pattern decoding and russh public key decoding.
Compare key data without comments. Scan through the last matching record so a
conflicting pin or revocation cannot be hidden by an earlier match.

## Rejected alternatives
Trusting the first key skips later revocations. Parsing every public key
before checking the endpoint would reject unrelated malformed records.
Bare server keys cannot be verified with a certificate authority record.

## Consequences
New connections still require explicit trust. Changed keys are never replaced.
Unreadable trust files are not treated as empty. Matching CA records require
external management until certificate verification is available.

## Validation
See pebrel_app/src/ssh_session/host_key.rs for port-specific hashes, whitespace,
shared lines, negative patterns, conflicting keys and revocation precedence.

## Supersedes
None.

## Revisit when
The transport library provides these OpenSSH matching and marker semantics.
