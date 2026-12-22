# Shell-owned Tab is an explicit Inline preference

## Status

Implemented. Native desktop and shell acceptance are separate from isolated tests.

## Context

In #1300 a whole-command history hint takes precedence over the shell's filename
cycle. The user wants the same prediction on Right, without a Pebrel list on Tab.

## Evidence

The [GPUI handler](../../../../pebrel_app/src/gpui_shell/terminal/view/completion.rs)
can accept a visible suggestion or query an advertised editor when none is visible.
Both happen before normal key encoding. Legacy completion precedes user bindings;
its built-in VT BackTab binding also precedes Win32 key encoding.

## Decision

Keep all three modes and default interactions. `inline_shell_tab` is a boolean,
off by default. Check the configured mode, not its effective presentation (Hybrid
also starts inline). Both adapters use the settings model's decision. Yield before
editor queries and acceptance, retaining IME, context guards and normal keyboard
protocol selection. In opted-in legacy Win32 sessions exclude only the built-in VT
BackTab binding so key-down and key-up use the same protocol.

## Rejected alternatives

- Reactivating `accept=right` would change existing profiles without consent.
- `ReceiveChar` does not bypass completion. `SendString` emits literal bytes, not
  a protocol-specific key, and would also affect other modes.
- Changing source order or adding a picker would change unrelated interactions.

## Consequences

No new UI or candidate source. The legacy whole-file writer preserves absence
separately from an explicit false so an unrelated save cannot mask a Luau default.
The [configuration guide](../../../../docs/lua-configuration.md#inline-predictions-with-shell-tab-completion)
describes startup and override precedence. Applying settings to live GPUI panes
uses the existing completion invalidation path.

## Validation

`completion_mode_tests` and reset tests cover values and mode isolation. GPUI
`startup_tests/inline_shell_tab.rs` exercises history, IME, repeated Tab, BackTab,
editor readiness and Right through the terminal handlers. Legacy adapter and
binding tests cover persistence and VT fallback exclusion.

## Supersedes

None. Extends [mode ownership](2026-09-30-completion-modes.md) only by opt-in.

## Revisit when

A mode-aware configurable action can route native keys before completion in both
adapters without changing existing profiles.
