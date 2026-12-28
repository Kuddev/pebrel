# Bounded retry of an explicit text paste

## Status
Candidate. No claim of a native speech-input reproduction.

## Context
In #610 long dictated text can be pasted manually after the first automatic paste
fails. A later paste working does not by itself establish the injection method.

## Evidence
The pinned Windows GPUI reader tries OpenClipboard once. A concurrent clipboard
listener can own the clipboard temporarily. The original terminal paste path
returned immediately on None, even if the same text was still available later.

## Decision
Sample the platform text generation only during a requested paste. A failed read
with a known generation may retry on the foreground executor after short timers.
Check the generation on both sides of each read. Use the existing text path,
including editor detection and multiline confirmation. Cancel on focus loss,
a replacement paste, pane release or command/input changes. Never start an image
or file transfer from a delayed result.

## Rejected alternatives
Sleeping in OpenClipboard blocks input across the app. Clipboard change listeners
or reading whatever happens to be available later could paste unrelated content.
Retrying a successful read could duplicate text.

## Consequences
Windows only, at most four additional reads with a 150 ms age limit. The last
retry at a nominal 135 ms covers a listener that still held the clipboard at
90 ms. Recheck the deadline after the OS read. Other hosts and unknown
generations keep the one-shot behavior. A pending read and an open multiline
confirmation share the terminal identity, input epoch, command start and
bracketed/alternate-screen checks. The confirmation cannot downgrade an
approved bracketed block into ordinary input after the program exits or a
replacement session is installed. No persistent state is added.

## Validation
[GPUI regression](../../../../../../pebrel_app/src/gpui_shell/terminal/view/native_clipboard_tests.rs)
uses a controlled clock, synthetic generation and clipboard reader with a real
terminal input receiver. The specific third-party Windows IME still needs a
native retest.

## Supersedes
None.

## Revisit when
GPUI exposes a typed busy-clipboard result or a native trace identifies an earlier
lost event before Pebrel receives the paste action.
