# Isolated Wasm command host

`pebrel-plugin-host` is a one-invocation child process, not a resident service.
Its library contains only the parent/child JSON contract; its binary owns Extism/Wasmtime.
The application depends on the protocol with `default-features = false`.

The parent sends a versioned request containing in-memory module bytes, a named export and a
JSON object. The child returns exactly one versioned JSON result or error, then exits.
Module bytes are base64-encoded for the UTF-8 wire. Both binary Wasm and source-visible WAT are
accepted; WAT is useful for local examples without installing a plugin development toolchain.

The first slice supports **pure data commands**. It provides no product Runtime, SSH, file,
network or process callbacks. The framework's HTTP and file registration features are disabled;
WASI is off, host/path access is empty, and module input is explicitly `Wasm::Data` rather than
an interpreted framework manifest. A package cannot select the child executable or its environment.

The host applies the existing one-shot command deadline, a maximum of 8 MiB of module input,
64 KiB of serialized arguments/result and the SDK's `max_pages = 128` setting (64 KiB per page).
This setting is not process RSS; compiler/runtime allocations are separate. These command bounds are not a
new GUI resource policy or a decision about future user-adjustable plugin budgets.
Compilation caching is disabled for this initial slice, so downloaded/native cached code is not
deserialized. No idle worker or background scanner is created.

Build both executables into the same Cargo profile directory:

```text
cargo build --locked -p nebula-plugin-host
cargo build --locked -p nebula --bin pebrel --features gpui-shell
pebrel plugin check nebula_app/examples/plugins/wasm-echo --pretty
pebrel plugin run nebula_app/examples/plugins/wasm-echo echo --args '{"label":"监控插件"}' --pretty
```

The application locates the host next to its own executable, not via PATH or a plugin-provided
location. Distribution packaging is not yet updated to ship this executable. This command slice
does not claim market installation, persisted authorization, continuous monitoring, UI hosting
or shader execution. Runtime queries in existing native/Lua packages keep their separate contract.
