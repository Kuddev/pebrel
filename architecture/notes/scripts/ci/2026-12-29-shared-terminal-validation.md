# Run shared terminal changes on all desktop development hosts

## Status

Proposed. Maintainer review pending.

## Context

The desktop clients share protocol negotiation, input encoding and GPUI rendering.
A change can affect how each host handles the same terminal stream even when
the changed file contains no platform condition. The PR template previously
asked for general test results, so an omitted client could go unmentioned.

## Evidence

At `aa0a9d18f`, call `plan_matrices("pull_request", {"pull_request": {"draft": False}}, paths)`
with either pair below. Both path-only plans select Linux alone.

- `pebrel_terminal/src/kitty_graphics.rs` and
  `pebrel_app/src/gpui_shell/terminal/inline_image.rs` share the graphics protocol.
- `pebrel_app/src/input/touch.rs` and
  `pebrel_app/src/gpui_shell/terminal/view/runtime.rs` handle terminal input.

The same omission affects `pebrel_app/src/runtime_api/mobile_bridge.rs` alone.
Adding `pebrel_app/src/input/terminal_input.rs` to the input change lets the
source scan pick up Windows through its conditional code. macOS still drops
out even though the encoder also handles shared runtime submission.

## Decision

The [planner](../../../../scripts/ci_plan.py) selects the existing development
matrix for shared terminal graphics, negotiated input, GPUI terminal and desktop
mobile bridge paths. Match module boundaries and specific contract files.
Explicit platform adapters keep their host policy. A shared change in the same
diff still selects all development hosts. The source scan remains additive.

The [PR template](../../../../.github/PULL_REQUEST_TEMPLATE.md) asks for impact,
status and evidence per desktop client, plus Android and iOS for remote
contracts. A skipped check, pending device validation and an inapplicable
client with a reason are separate review outcomes.

## Rejected alternatives

- Relying on platform conditions misses shared protocol behavior.
- Matching words such as `input` anywhere in a path also selects unrelated
  modules. Expanding every shared PR incurs that cost across the repository.

## Consequences

Affected PRs wait for Linux, both Windows architectures and Apple Silicon.
[Intel macOS stays release-only](2026-12-21-release-only-intel-macos.md).
Desktop jobs cannot establish mobile device behavior. Reviewers assess the
client rows manually. No server-side merge setting changes.

## Validation

[Planner fixtures](../../../../scripts/tests/test_ci_plan.py) check each shared
path independently in draft and ready PRs, mixed changes, similarly named
neighbors, documentation, tests and platform-only adapters. Run
`python3 -m unittest scripts.tests.test_ci_plan scripts.tests.test_ci_native_tests`.

## Supersedes

Only the Linux default for these paths in
[path-based native validation](2026-09-29-path-based-native-validation.md).

## Revisit when

Protocol ownership moves, another shared path misses a host, or measured
runner cost justifies a narrower boundary with equivalent regression coverage.
