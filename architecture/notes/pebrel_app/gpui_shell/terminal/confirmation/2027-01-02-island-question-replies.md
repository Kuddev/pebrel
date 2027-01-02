# Question replies from the status island

## Status

Implemented for the Windows preview. Native CLI input contracts were verified
with Codex 0.179.0 and Claude Code 2.1.322 using an isolated local model transport.
Island control acceptance is required before merging.

## Context

Minimized AI tasks can wait for choices or free text. Opening the main terminal
for every ordinary question interrupts the foreground workflow. The island may
present and submit a reply, but must not become another owner of terminal input
state or interpret old question buttons as answers to a replacement request.

## Evidence

- [ConfirmationState](../../../../../../pebrel_app/src/gpui_shell/terminal/confirmation.rs)
  already binds buttons to the current screen, CLI, session and keyboard mode,
  consumes each request once and invalidates it after ordinary input.
- Codex's pinned
  [question handler](https://github.com/openai/codex/blob/def35dcf1e9d26e96d542cbe87d9db15d088cb6b/codex-rs/tui/src/bottom_pane/request_user_input/mod.rs)
  advances an ordinary option immediately on a digit. An added Enter would answer
  the next question. Selecting Other by arrows before bracketed paste preserves
  the intended free-text answer.
- The installed Claude native TUI treats ordinary digits, Other text and the
  final review as separate stages. Its `AskUserQuestion` hook
  [documentation](https://code.claude.com/docs/en/hooks#askuserquestion) also
  distinguishes option labels and final answer submission.
- Native fixtures confirmed two sequential questions, Codex Other notes, Claude
  Other entry and Claude's final Submit/Cancel screen. The fixture exercised the
  actual CLI binaries; it was not a successful external model request. The live
  Codex provider attempt returned HTTP 429.

## Decision

- Reuse terminal confirmation capture and submission. The island snapshot
  carries immutable question data and delivery status; it parses terminal screens
  only during task synchronization, never on each animation frame.
- Ordinary option buttons send exactly the advertised key using the negotiated
  terminal keyboard protocol. They do not restore or activate the main window.
- Allocate `InputState` only after the user requests a text answer. Explicit text
  entry activates the island and focuses that input; hover and option clicks
  remain nonactivating.
- Codex Other uses the live selection's Down count, bracketed paste and the
  existing program-aware submission sequence in one write.
- Claude first selects Other, then waits for its empty editor before pasting,
  then waits for text echo before submitting. Each stage checks input epoch,
  confirmation generation, waiting state, program, keyboard mode and session.
  Manual input cancels the remaining stages; timeout reports expiry.
- Keep the staged task weakly owned and bounded to 30 checks at 40 ms intervals.
  Final review is a new single-use request, not an implicit extra Enter.
- Clear drafts when their request disappears. Display sending, accepted and
  expired states according to the terminal authority's delivery result.

## Rejected alternatives

- Routing through the existing notification action restores the main window.
- Raw digit plus Enter can submit two questions or bypass Claude's review.
- Fixed sleep followed by unconditional Enter can affect a changed question or
  user-edited terminal. Delay alone does not prove that the editor received text.
- A blocking hook broker or separate app-server session would duplicate the
  existing terminal authority and require a new lifecycle/protocol subsystem.

## Consequences

Ordinary single-select questions and Other text are available from the island.
Claude multi-select/preview forms and unrecognized screens retain the existing
task-click route to the terminal. Parsers use the verified default CLI controls;
custom keybindings and pure no-option/secret forms are not inferred.
Successful delivery means accepted terminal input, not a claim that the model
has already completed its next turn.

## Validation

The focused product `confirmation` test selection passed all 56 tests on Windows.
The i18n contract suite passed 24 tests with one existing ignored test.

Existing confirmation tests cover stale questions, duplicate replies, lifecycle
changes and keyboard modes. Additional tests exercise Codex Other with exactly
one paste/submission, Claude's editor/echo ordering and cancellation after manual
input. Native island checks must cover option clicks, sequential questions,
text entry, final review and keyboard focus independently of parser tests.

## Supersedes

The no-replies boundary in
[the original island note](../../workspace/2027-01-02-minimized-cli-status-island.md).
Its process/window ownership and task-click restore behavior remain current.

## Revisit when

The supported CLI changes its displayed controls, or native multi-select/preview
forms require a separately verified input contract. Prefer an upstream typed
question transport when it can bind to the same existing CLI session.
