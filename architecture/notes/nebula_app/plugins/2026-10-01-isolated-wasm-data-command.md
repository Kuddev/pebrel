# Isolated Wasm data command slice

## Status

Implementation in progress; public entry and process tests require validation. This does not ship
a market, a resident UI host, SSH monitoring or a new distribution bundle.

## Context

The user selected a public plugin ecosystem with broad optional UI/appearance functionality and
explicit core ownership. Wasm/Extism was selected to reuse a maintained execution substrate while
keeping plugin code out of the GUI process. SSH resource monitoring is also a plugin capability,
but SSH authentication, credentials and connection ownership remain in the host.

The command foundation already has a public check/run entry, bounded structured data and an exact
host-method boundary. Opening general Runtime or SSH execution before scoped authorization exists
would reintroduce the core-control problem that boundary fixed.

## Evidence

- `plugins/boundary.rs` deliberately exports only the metadata query to the existing command driver.
- Extism 1.30.0's published manifest loader accepts bytes or SDK manifests, including URL/file
  registrations. Its default features include HTTP and file registration.
- Extism's Rust builder exposes `with_wasi(false)` and `with_cache_disabled`; `Wasm::Data` avoids
  treating untrusted module content as an SDK manifest. `Manifest::disallow_all_hosts` makes the
  network choice explicit rather than relying on optional-field defaults.
- The application already depends on Tokio process, time and I/O features and on base64/serde.
- The GUI and terminal do not consume the current synchronous plugin command driver.
- The new locked dependency graph requires bumpalo >=3.20 through Cranelift, indexmap >=2.13
  through wasmparser, and tracing >=0.1.43 through tracing-subscriber. The three shared-version
  updates are transitive requirements, not a general workspace dependency refresh.

## Decision

Add an independent executable with a data-only protocol library. The application depends on that
library with default features disabled; Extism is optional and used only by the executable's
runtime feature. No terminal/core crate depends on the new package.

One explicit command owns one child process. The child receives bounded module bytes and JSON
arguments through stdin and returns one versioned result through stdout. The parent locates the
executable beside itself, closes stdin, bounds the response, requires process exit, verifies the
protocol and applies the existing JSON data contract. Failure/timeout terminates this child only;
it does not issue terminal commands or close a user session.

The first Wasm slice is pure data transformation, with no product callbacks. HTTP/file registration
features, WASI and inherited application credentials are absent. The worker constructs its own
SDK manifest from memory, allows no hosts or paths, and does not deserialize downloaded native
compiled-cache entries. WAT is accepted as a source-visible development form of Wasm, not another
execution engine. It uses the same compiler and process boundary as binary modules.

Native and existing Lua commands keep their public entry and lifetimes. A native command in a
mixed package returns before any Wasm source read, compilation or worker startup. Engine metadata
does not authorize host access. Runtime queries are not implicitly injected into Wasm.

Use the command deadline already selected by the caller. Module/wire/output bounds and the SDK's
128-page memory setting describe this one-shot slice, not a decision to auto-disable expensive
GUI plugins. Process RSS, compiler allocations and guest linear memory are distinct measurements.

## Rejected alternatives

- Link and execute plugins in the GUI: weakens the intended fault boundary.
- Introduce a permanently running worker pool: adds idle state before a measured need exists.
- Automatically download a missing worker or module dependency: adds an unaudited executable path.
- Pass the framework manifest through from a plugin: lets source selection and authority escape
  the application's package and capability contract.
- Give the worker the general Runtime token or an SSH connection: bypasses host-owned grants.
- Remove the legacy Lua entry immediately: breaks an existing public slice without migration.
- Treat an echo fixture as a monitoring implementation: verifies data transport, not a product feature.

## Consequences

The worker must be built beside the application for local Wasm commands. Missing workers fail
explicitly; packaging is not changed in this slice. Compiling the optional worker adds runtime
dependencies, but ordinary product-only builds do not enable the execution feature.

Pure transformation plugins can exercise a real isolated entry. Host callbacks, persistent grants,
streaming, UI contributions and monitoring integration remain absent. Their future implementation
must retain the capability and ownership boundaries rather than bypassing them for convenience.

## Validation

Dependency resolution completed with Extism 1.30.0 and Wasmtime 43.0.2. The protocol-only crate
passed compilation and both unit tests with default features disabled. The normal product
dependency graph contains the protocol package but neither execution-engine package.
Runtime tests, public-CLI process checks and product validation remain pending. No runtime,
UI latency, process memory or package-size result is claimed from the protocol checks.

The product `cargo check` attempt stopped with OS error 112 while writing its incremental query
cache; it is not a passing compilation result. The history-relative architecture check reports
the pre-existing `gpui_shell/workspace.rs` overrun (3482 versus 3481 lines); the new member and
dependency direction introduce no additional reported violation. Neither condition was waived.

## Supersedes

The no-additional-runtime choice for the initial local Lua command slice, following the user's
explicit later choice of an isolated Wasm execution substrate. Core ownership and the public method
boundary in [the preceding decision](2026-10-01-core-experience-boundary.md) remain unchanged.

## Revisit when

A real consumer needs scoped host callbacks, monitoring events or resident execution, or measured
startup/compilation costs justify a different cache or worker lifetime. These changes require
their own concrete authority and cleanup contracts.
