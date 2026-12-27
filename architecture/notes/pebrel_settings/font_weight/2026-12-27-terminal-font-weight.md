# Terminal weight, theme inheritance and ANSI bold

## Status

Proposed for the GPUI terminal.

## Context

[Issue #862](https://github.com/Kuddev/pebrel/issues/862) describes faint text on
light backgrounds. The maintainer also wants ANSI bold to remain distinguishable.
Themes can already specify a weight, and a user may want to keep a different
weight across themes.

## Evidence

The [terminal element](../../../../pebrel_app/src/gpui_shell/terminal/element.rs)
chooses from prepared faces. It measures the regular face before painting.
Measuring a different face at startup can give the shell a different column
count. An explicit CJK family also has its own set of faces.

## Decision

Keep the optional `font_weight` preference and the bold calculation in
[settings](../../../../pebrel_settings/src/lib.rs). Preserve intermediate values
such as 550. A saved empty value explicitly follows the theme even if a script
sets a default. A full reset removes the key, revealing any script default.
[The app](../../../../pebrel_app/src/gpui_shell/config.rs) resolves the runtime
preference, then theme weight, then 400.

Use the [relative bold rule proposed in #873](https://github.com/Kuddev/pebrel/pull/873).
Add 300 to the effective weight and cap the result at 900 for both upright and
italic faces. The existing wide-character regular-for-bold option still applies.
[Startup and reload](../../../../pebrel_app/src/gpui_shell/terminal/view/typography.rs)
use the same faces and measure the regular face for the grid.

## Rejected alternatives

- Fixed bold at 700 can make emphasized text lighter than ordinary text.
- Capping regular text at 800 excludes existing theme values and still cannot
  guarantee distinct faces in the installed family.
- Saving 400 for Follow theme would mask future theme changes.

## Consequences

The default pair stays 400/700. At 900 there is no heavier request available,
so the settings row shows a warning, including for an inherited 900. A font
with fewer faces may already render two requested weights identically.

## Validation

Settings tests cover parsing, saving and reset. GPUI tests cover the menu,
theme inheritance, CJK faces and changing weights without replacing the session.
Native Windows checks compare the same text on light and dark backgrounds.

## Supersedes

None.

## Revisit when

Revisit the warning if the renderer can reliably report the actual faces used
for regular and bold text, including fallback fonts.
