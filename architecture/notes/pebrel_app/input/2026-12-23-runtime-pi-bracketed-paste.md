# Pi runtime prompts use negotiated bracketed paste

## Status

Implemented locally; pending maintainer review.

## Context

`runtime_prompt` (used by `pane send`, `agent send` / `agent.prompt`, and `agent delegate`)
previously encoded all non-Codex text as raw native bytes via `build_runtime_text_sequence`,
followed by an echo-gated `Enter` through `RuntimeSubmitBarrier`.

In Pi 1.11.0 (`@earendil-works/pi-tui`), raw character bursts go through interactive typing
(`insertCharacter`), where `#` and `@` schedule a 20 ms debounced autocomplete query. When the
prompt ends with whitespace or CJK punctuation (such as `。`), that timer reads the completed
input line and opens a directory completion popup (for example `.crush/`). Whenever screen
echo and barrier flush take longer than 20 ms, the deferred `Enter` is intercepted by
`confirmAutocomplete()`, inserting the highlighted path and leaving the delegated prompt
unsubmitted in the editor while Pebrel already marked the turn running.

## Evidence

- Live A/B reproduction against Pi 1.11.0 on Windows (`pane send --no-submit` vs
  `pane paste --no-submit` with `"测试：PR #96 然后只回复OK。"`): raw text opens the `.crush/`
  completion popup after the 20 ms debounce; bracketed paste inserts the exact text via
  `handlePaste()` with zero popup.
- [`terminal_input.rs`](../../../../pebrel_app/src/input/terminal_input.rs) already owns the
  shared runtime text and Codex/Claude submission encoders.
- Both [`gpui_shell/terminal/view/runtime.rs`](../../../../pebrel_app/src/gpui_shell/terminal/view/runtime.rs)
  and [`window_context/runtime.rs`](../../../../pebrel_app/src/window_context/runtime.rs)
  route `runtime_prompt` through that encoder.

## Decision

Add `build_runtime_prompt_sequence(agent_kind, text, mode)` in `terminal_input.rs` as the
single authority shared by both the GPUI and legacy runtime adapters. Both adapters derive
`agent_kind` from current foreground evidence rather than saved `ai_session` or retained
OSC 7501 `Done`/`Error` results (matching the Pi wheel-paging precedent in
`2026-10-31-pi-wheel-paging.md`). When `agent_kind` is `Some("pi")`, `text` is non-empty,
and `TermMode::BRACKETED_PASTE` is active, wrap the normalized text (with any embedded
`ESC[201~` stripped) in `ESC[200~` … `ESC[201~` for both `submit = true` and `submit = false`.
When `BRACKETED_PASTE` is not active or `text` is empty, fall back to the native text path
without emitting unnegotiated escape sequences.

Keep the existing `RuntimeSubmitBarrier` and `build_runtime_deferred_submission` single `Enter`
for Pi without inserting `Right`. Ordinary shells and other agents remain untouched.

## Rejected alternatives

- Wrapping all agents unconditionally: other TUI clients have distinct paste behaviors
  (for example, collapsing short pasted prompts or re-opening reactive pickers) and were not
  verified for this change.
- Sending `Right` before `Enter` for Pi: Pi's `handlePaste()` inserts synchronously; `Right`
  is a Codex/Claude paste-buffer flush workaround and is unnecessary for Pi.
- Adding a delay before `Enter` or retrying submission: timing cannot prevent a popup that is
  already open, and retries risk double submission.

## Consequences

No new timers, threads, or state transitions. Pi prompts with `#`, `@`, `/`, or CJK
punctuation no longer race with Pi's autocomplete popup when bracketed paste is negotiated.
Before Pi enables `?2004h` during cold startup, the fallback remains plain text and cannot
prevent interactive autocomplete until bracketed paste is negotiated.

## Validation

- Unit tests in `pebrel_app/src/input/terminal_input.rs` cover Pi with `BRACKETED_PASTE` on/off,
  empty text, newline normalization, embedded `ESC[201~` stripping, and non-Pi isolation.
- GPUI view tests in `pebrel_app/src/gpui_shell/terminal/view/output_tests.rs` verify Pi
  `submit = true` (paste + barrier + single `Enter`), `submit = false`, unnegotiated fallback,
  and foreground isolation (saved `ai_session`, retained OSC 7501 `Done` result, disproved
  command state, and live non-Agent OSC 7501 app overrides).
- Isolated `--new-instance` acceptance on Windows against real Pi 1.11.0 confirmed
  `pane send --no-submit` (with `PR #96` + `。` and trailing `#`), `pane send` (`submit = true`)
  producing a single clean turn and `OK` reply, and exiting back to `cmd.exe` with normal raw
  shell execution and zero leaked paste escape sequences.

## Supersedes

None. Complements `2026-09-21-runtime-codex-submission-boundary.md` and
`2026-11-08-submit-keyboard-negotiation.md`.

## Revisit when

Pi exposes a structured non-PTY prompt transport or changes how `handlePaste()` interacts with
bracketed paste.
