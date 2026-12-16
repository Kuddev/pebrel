# Preserve chroma in non-interleaved JPEG wallpapers

## Status

Upstream defect reproduced locally; fixed revision pinned for validation.

## Context

Issue #993 reports green stripes in wallpaper photographs that display correctly
in Windows Photos. The image decoder reported success, so the UI showed no error.

## Evidence

The locked image 0.25.10 uses zune-jpeg 0.5.15. With the upstream 640 × 640
multi-scan sample, the production dependency decoded pixel (320, 400) as
RGB (1, 255, 0); libjpeg decoded it as (180, 180, 180). Upstream
[issue 419](https://github.com/etemesi254/zune-image/issues/419) identifies incorrect
component scan dimensions and a doubled vertical offset. Its merged
[PR 421](https://github.com/etemesi254/zune-image/pull/421) fixes these calculations.

## Decision

Pin zune-jpeg and its shared zune-core to upstream commit
`0346b875169ed528e206441c97899d99002e17ca`. Keep the existing image loader, resource
budgets, cancellation and BGRA output. The small neutral-color regression sample
exercises both wallpaper and preview through the existing loader.

## Rejected alternatives

- Changing GPU pitch does not repair already corrupted CPU pixels.
- A second JPEG decoder duplicates image-format and allocation policy.
- Taking a development release with unrelated progressive-decoding work expands
  the dependency change beyond the merged baseline scan fix.

## Consequences

Cargo uses a fixed upstream source for the existing decoder. No product setting
or new runtime dependency is introduced. The sample identifies this decoder
failure; the original reporter's exact photograph has not been supplied.

## Validation

The original locked decoder was compared directly with libjpeg and produced the
documented green pixels. The loader regression checks all three RGB channels and
alpha, then verifies neutral chroma in the downscaled preview.

## Supersedes

None.

## Revisit when

A stable zune-jpeg release includes PR 421; replace the Git patch after the same
fixture passes with that release.
