# Include the iOS device preview in the verified release set

## Status

Implemented for review. Not App Store or TestFlight distribution.

## Context

The iOS workspace has its own device and simulator builds. Attaching an older
IPA from a successful development run would bypass the pinned-source rule and
leave the package outside the published checksum set. The last historical
release without an IPA is v2.6.81.

## Evidence

The iOS development artifact from run 48907373399 contained a 2.6.7 device
app, even though the current desktop release was 2.6.81. The previous asset
manifest rejected an extra IPA, and a ZIP with a damaged non-executable entry
or missing font, theme or notices could pass the isolated device audit.

## Decision

Call the [iOS workflow](../../../.github/workflows/ios.yml) at the same revision
as the [stable build](../../../.github/workflows/release.yml). Verify the checkout
and Cargo version. Run the native bridge tests and simulator suite, then archive
the arm64 device app. Verify the ad-hoc code signature on macOS and audit the
IPA. Only a release caller supplies a version and produces `stable-package-ios`.

[The manifest](../../../scripts/stable_release.py) decides whether iOS applies.
New releases require a successful iOS job and the exact archive digest before
aggregation. Check the downloaded archive with the same device auditor, include
it in SHA256SUMS and the notes, and verify its published metadata like the other
platforms. Historical manifests and Windows-only recovery builds stay unchanged.

## Rejected alternatives

Publishing a separate unverified attachment breaks complete-set verification.
Accepting a simulator bundle checks CPU architecture but not the device SDK.
Silently treating an unavailable Apple build as optional would let an incomplete
new release pass. Signing with a distribution identity would require a different
publication channel and user authorization.

## Consequences

The preview is for users who sign the IPA themselves. It does not carry a
provisioning profile or a store distribution signature. The build requires a
macOS arm64 runner, not an additional Intel runner. Simulator tests do not
establish physical-device installation, background execution or network behavior.

## Validation

Release contract tests cover history, missing and invalid IPA files, skipped
jobs and failed dependencies. Archive tests cover wrong architecture, SDK,
version, signing form, missing resources, notices and corrupt entries.

## Supersedes

None. Extends [complete main publication](2026-12-01-complete-main-release-source.md).

## Revisit when

Distribution moves to a provisioned channel, the deployment target changes or
the app gains extensions or different bundled assets.
