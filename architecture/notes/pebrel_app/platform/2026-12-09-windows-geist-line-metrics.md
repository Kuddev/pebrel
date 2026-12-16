# Geist line metrics on Windows 1809

## Status

Implemented compatibility font; native component comparisons passed.

## Context

Issue #1180 reports lowered interface text on Windows LTSC and Windows Server
2019 (1809), while ordinary Windows 10/11 installations did not reproduce it.
The UI uses bundled Geist variable text and installed CJK fallback fonts.

## Evidence

The same font was registered through the production DirectWrite sequence:
in-memory loader, font set, font collection, weight match, text format and layout.
The native probe ran on Windows Server 2022 (20348) and 2025 (26100), once with
host DirectWrite and once with Microsoft's 1809 DirectWrite 10.0.17763.6780.
The latter is a component comparison, not a full Server 2019 installation.

At 14 px, the original font yields ascent 1005, descent 295 and line gap 0 on
both host runtimes. The 1809 runtime instead returns line gap 1005; line height
increases from 18.2 to 32.27 and baseline from 14.07 to 28.14. GPUI centers this
box in the requested line height, resulting in a 7.035 px downward shift.
The glyph raster bounds remain the same. Pure CJK fallback is unaffected;
Latin labels and mixed Latin/CJK labels are shifted. This matches the report's
Latin navigation labels and mixed “GitHub 仓库” label.

The font's original MVAR records vary only strikeout position and x-height.
Removing that table restores the old runtime's metrics. Both host runtimes
then return the same layout and glyph bounds as the original font. Comparisons
covered all nine weights at 10, 14, 24 and 36 px, with Latin and mixed CJK
samples. The shipped compatibility asset matched 576 Geist layout cases across
the two host platforms and the old/current runtimes. Native evidence: runs
48220264472, 48221047658 and 48222834496 in Kuddev/pebrel.

## Decision

Keep the original font for macOS and Linux. Register the Windows compatibility
copy through `platform::fonts::UI_FONT_BYTES`. Its only table change is MVAR
removal, with the required SFNT directory and checksum updates.
`scripts/build_windows_ui_font.py` pins the original SHA256 and builds the copy
offline with Python's standard library. This adds no runtime parser or dependency.

## Rejected alternatives

- A global vertical offset would move text on unaffected Windows versions and
  pure CJK labels. The error also scales with font size.
- Explicit zero MVAR entries for line gap/ascent/descent did not fix 1809.
- Disabling typographic metrics changes line positions on current Windows too.
- A single static font loses distinct font weights. Keeping the variable
  outlines preserves the existing weight selection and appearance.
- Removing the table on all platforms would change unaffected font backends.

## Consequences

Windows retains base x-height and strikeout position across weights instead of
varying those two metrics. UI glyph geometry, advances, weight interpolation,
family name and font fallback remain unchanged. There is one additional 169 KB
source asset; each platform registers only its selected face.

## Validation

The asset tests check table preservation, valid SFNT checksums, deterministic
regeneration and rejection of an unreviewed source. Substituting the original
font produces two failing regressions. Native comparisons above demonstrate the
runtime defect and the compatibility result.

## Supersedes

None.

## Revisit when

Windows 1809 support ends, or a reviewed Geist update passes old/current
DirectWrite comparisons with its original MVAR table intact.
