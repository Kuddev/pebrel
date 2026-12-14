# Check macOS locale inheritance before login profiles run

## Status
Restored from the 2.6.6 release harness.

## Context
A GUI launch without a configured locale needs a UTF-8 default. A child must
still be able to select its own character set with LANG.

## Evidence
In [the installed-image comparison](https://github.com/Kuddev/pebrel/actions/runs/46603084328)
the 2.6.4 app on both architectures gave a direct child UTF-8 by default
and US-ASCII with LANG=C. The login Bash profile exported LC_ALL and
LC_CTYPE, so the same command in that shell still reported UTF-8. The
2.6.3 app also forced UTF-8 on the direct child with LANG=C.
[The first 2.6.81 build](https://github.com/Kuddev/pebrel/actions/runs/49223529522/job/151430581446)
restored the GUI locale change without its companion check and waited for
an override marker in the login shell.

## Decision
Use the installed app's pane.exec to read the default character map, the
LANG=C result and the LC_ALL=C control in a direct child. Require UTF-8 by
default and a distinct, matching result for both overrides. Keep checking
the interactive terminal's UTF-8 environment, working directory and rendered text.

## Rejected alternatives
Clearing LC_ALL in the probe would hide a real regression in the app.
A longer wait cannot change locale precedence.

## Consequences
A custom login profile can set its own locale. An app that forces LC_ALL
still fails the override check.

## Validation
InstalledLocaleTests runs the real shell and locale commands with both
inherited LANG and overriding LC_ALL. The packaging workflow exercises the
installed app through LaunchServices on Intel and Apple Silicon.

## Supersedes
None.

## Revisit when
The direct child starts reading login profiles or overrides locale variables.
