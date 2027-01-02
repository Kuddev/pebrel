# Session previews and temporary island hiding

## Status

Implemented on the Windows preview branch; native interaction acceptance is
required before merging.

## Context

Minimized sessions need a short content preview and deliberate intervention
without restoring the workspace. New questions should present their existing
choices automatically. The topmost island must also let the user click an
application directly behind it.

## Evidence

- `TerminalView::runtime_read` already provides a bounded terminal-tail projection
  without reading session files or starting another process.
- Hidden terminal views deliberately suppress rendering notifications. A view
  observer alone does not provide current output for a minimized pane.
- `runtime_conversation_identity/check` bind input to kind, native session and
  epoch. `runtime_chat_message` preserves the existing live terminal submission
  path; `runtime_conversation_apply` already handles a named Ctrl+C key.
- `Confirmation.id` increases for new requests and remains stable across repeated
  captures of the same pending screen. Activity or input generation alone is
  insufficient to identify a new question.
- The native island already uses a rounded `SetWindowRgn` and a compact HWND.
  Transparent pixels alone cannot forward clicks to an unrelated process.
- The first preview artifact omitted the repository's pinned Console runtime.
  With Windows build 22631's in-box ConPTY, Codex 0.179.0 used console mode 152
  without VT input; native capture received a Return instead of a framed paste.
  Installing the unchanged, hash-checked runtime through
  `scripts/prepare-windows-runtime.ps1` changed the native Codex console mode to
  664 with VT input. The same two-line paste then reached the fixture provider as
  `user_note: 自定义范围\n仅当前目录`.
- Codex's version-pinned [Windows input negotiation](https://github.com/openai/codex/blob/def35dcf1e9d26e96d542cbe87d9db15d088cb6b/codex-rs/tui/src/tui/windows_console.rs)
  requires successful framed-paste capability negotiation. Changing newline
  normalization would not repair the omitted preview runtime.

## Decision

- Keep one selected preview, read 24 terminal tail lines, retain at most 8 KiB
  of UTF-8, and refresh at most four times per second while the preview is being
  used. A short hover delay and a cancellable, weakly owned task prevent incidental
  pointer crossings from scanning terminals. Collapse releases the preview.
- Read no terminal content from the animation callback. Preserve the existing
  display-paced frame requests, native geometry cache and deferred placement.
- Offer input only for a live identified Agent. Bind each write to its captured
  session and epoch, and let the terminal validate its input mode. A current
  question continues through the question-specific controls. Recheck Running
  before Ctrl+C so a completed task cannot turn a stale Stop click into an exit.
- Keep idle live Agents eligible, so the same card can accept the next instruction;
  idle shells remain excluded. The preview shows actual terminal content, not a
  second transcript parser or inferred model answer.
- Remember the newest announced question id in one scalar and expand once for
  each new request without activating the window. Repeated task synchronization
  does not reopen a question that the user collapsed.
- Right-click the island or use its Hide for 10s button to hide the real HWND.
  Preserve drafts, stop preview/frame work, and use one deadline timer. Native
  show/hide executes outside GPUI borrows and restores without activation.
- Keep the deadline in the process-owned island state, so an intervening task or
  window update cannot recreate an island early after its HWND closes.

## Rejected alternatives

- Copying every pane's history into every task snapshot increases allocations and
  work even when no content is visible.
- Polling from the animation callback couples terminal locks and text allocation
  to display refresh frequency.
- Running a transcript reader on hover adds file I/O and a second content model
  when the live terminal already owns the needed text.
- Synthesizing a click into a background application would choose another
  application's input target on the user's behalf. Hiding the HWND lets Windows
  route the user's real click normally.
- Removing and recreating the island on Hide discards focused draft state and
  may reopen it on the next periodic task synchronization.

## Consequences

Hover previews have bounded retained text and a short-lived four-Hz read task,
not a permanent worker. A terminal read can transiently allocate more than the
retained 8 KiB before truncation; the limit is not a process-wide memory claim.
Sending acknowledges terminal input acceptance; it does not promise that a busy
CLI has already acted on a queued instruction. Unsupported question forms still
use the existing task click to open the terminal.

## Validation

Native acceptance must cover hover selection and switching, foreground keyboard
ownership, sending to the bound Agent, Stop while Running, automatic question
expansion, hide duration and click-through, retained drafts, and leave collapse.
The existing confirmation selection passed 56 tests. The i18n contract passed
24 tests with one existing ignored test; architecture and platform boundaries
passed. Final preview artifacts must contain both pinned Console binaries.

## Supersedes

The no-content-preview and idle-Agent exclusion boundaries in
[the original island note](../../2027-01-02-minimized-cli-status-island.md).
The [frame lifecycle](2027-01-02-display-paced-hover-animation.md) and
[question authority](../../../terminal/confirmation/2027-01-02-island-question-replies.md)
remain unchanged.

## Revisit when

Hidden terminal output exposes a cheap pane-scoped notification, or upstream
offers a question transport bound to the same live native session. Replace the
short-lived content timer when such a notification is available.
