# Recognize the iOS native VT build interfaces in the naming check

## Status

Proposed for maintainer review. This changes the naming contract; it does not
approve the application, a PR-size exception, or a release.

## Context

The same pinned native dependency supplies Android and iOS. Its public C
header and generated framework names are fixed build interfaces. The naming
check already permits the header in the Android adapter, but not the identical
include in the shared C adapter. The iOS target and cache must also agree on
the exact upstream framework location. Legal notices travel inside the IPA.

## Evidence

On base `29b8e504b`, `python3 scripts/check_prohibited_names.py range --base
29b8e504b --head 6f5519004` rejects the shared header and the upstream framework
argument in #1317. The same range also reports prose and a local cache filename;
neither is a required interface. Eight positive examples fail against this base.

The initial proposal also accepted a framework path followed by `;backup` or
` copy`, a cache hash inside a step name and an attribution path in a print
statement. The revised fixtures reject all four forms. Only a complete path,
the cache-key expression or the expected license tuple can match there.

## Decision

Propose matching the existing header include in the shared bridge and a small
set of exact, path-specific syntax in the SDK verifier, project specification,
cache keys and license packaging checks. Strip only the matched reference from
the scanned line. Leave UI text, notes, download filenames, commit messages,
unrelated paths and any adjacent comparisons subject to the original rules.

## Rejected alternatives

Exempting a directory or workflow would hide unrelated additions. Removing the
notice bundle or changing the upstream project's exported header and framework
would alter the product to satisfy a text scanner. Local filenames and prose
do not need an exception and must be addressed in the importing change.

## Consequences

No new exempt files or relaxed size or platform checks. An upstream interface
rename requires a reviewed fixture update. The original import containing
ordinary prose remains rejected, even after this proposal.

## Validation

The [naming tests](../../../../scripts/tests/test_prohibited_names.py) check
all eight references, same-line extra mentions, unrelated documents, wrong
headers, arbitrary UI text and lookalike paths. The unmodified #1317 commit
continues to fail for the non-interface additions.

## Supersedes

None.

## Revisit when

The mobile clients no longer consume these artifacts or the naming policy is
replaced by a syntax-aware implementation.
