# Prepare guest hooks when PowerShell enters WSL

## Status

Implemented for review.

## Context

In [#550](https://github.com/Kuddev/pebrel/issues/550), Codex completion notifications arrived in Windows PowerShell and disappeared when Codex ran in WSL from the same pane.

## Evidence

On v2.6.2 a PowerShell launch returned from `wsl_hooks::prepare` before creating the pane's OSC token. An already configured guest therefore had no authenticated path back to that pane. PowerShell's WSL wrapper also started the requested command immediately. A first `wsl --exec codex` could read its configuration before any guest hooks existed.

## Decision

Create the receive token when a Windows local PTY starts with hooks enabled. The direct WSL launcher continues to queue its guest setup worker. The PowerShell wrapper uses the expanded WSL arguments to invoke the current host executable before entering a guest shell or starting Codex or Claude. The child helper resolves the selected distribution and user through the existing WSL parser and waits for the bounded automatic installer. The guest snapshot recognizes an installed Codex before its first configuration directory exists.

## Rejected alternatives

Starting guest I/O on each PowerShell pane creation would boot WSL for people working in Windows. Queuing guest setup after receiving the shell's connection report still lets an immediately invoked agent read the old configuration.

## Consequences

The nested launch waits for guest preparation for up to the installer's eight-second I/O budget. A setup failure leaves the original WSL invocation available. The guest opt-out receipt and Codex hook trust stay under the existing installer's and Codex's control. Distribution management commands and ordinary guest executables do not start an installation.

## Validation

The [PowerShell fixture](../../../../../nebula_terminal/tests/nested_wsl_hooks.ps1) invokes the production wrapper and checks the order, argument boundaries, exit status, disabled integration, failure recovery and custom function ownership. The [host tests](../../../../../nebula_app/src/platform/wsl_hooks/windows.rs) check the receiving token and distribution selection. The [guest tests](../../../../../scripts/tests/test_remote_hooks.py) exercise first-launch discovery and authenticated delivery through a real POSIX PTY.

## Supersedes

Extends the [direct WSL transport](2026-09-20-wsl-hook-transport.md) to WSL launched inside PowerShell.

## Revisit when

WSL exposes a host notification before launching an interactive command with a confirmed guest identity.
