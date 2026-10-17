//! Keep execution and its dependencies out of the protocol library and GUI process.

use extism::{Manifest, PluginBuilder, Wasm};
use nebula_plugin_host::{Failure, MAX_ARGUMENT_BYTES, MAX_RESULT_BYTES, Request};
use serde_json::Value;

pub(crate) fn execute(request: Request) -> Result<Value, Failure> {
    let module = request.module()?;
    let input = serde_json::to_vec(&request.params)
        .map_err(|error| Failure::new("invalid_arguments", error))?;
    if input.len() > MAX_ARGUMENT_BYTES {
        return Err(Failure::new("arguments_too_large", "arguments exceed 64 KiB"));
    }
    // 显式构造 Data，防止 SDK 将伪装成模块的 JSON/TOML 解析为远程或文件注册清单。
    let mut manifest =
        Manifest::new([Wasm::data(module)]).disallow_all_hosts().with_memory_max(128);
    manifest.allowed_paths = Some(Default::default());
    manifest.timeout_ms = Some(request.timeout_ms);
    manifest.memory.max_var_bytes = Some(0);
    let mut plugin = PluginBuilder::new(manifest)
        .with_wasi(false)
        .with_cache_disabled()
        .build()
        .map_err(|error| Failure::new("wasm_compile_failed", error))?;
    let output = plugin
        .call::<&[u8], &[u8]>(&request.handler, &input)
        .map_err(|error| Failure::new("wasm_execution_failed", error))?;
    if output.len() > MAX_RESULT_BYTES {
        return Err(Failure::new("result_too_large", "result exceeds 64 KiB"));
    }
    serde_json::from_slice(output).map_err(|error| Failure::new("invalid_wasm_result", error))
}

#[cfg(test)]
mod tests {
    use super::*;
    use base64::Engine as _;
    use nebula_plugin_host::{ModuleFormat, PROTOCOL_VERSION};
    use serde_json::json;

    fn request(module: &str) -> Request {
        Request {
            protocol: PROTOCOL_VERSION,
            format: ModuleFormat::Wat,
            module_base64: base64::prelude::BASE64_STANDARD.encode(module),
            handler: "echo".to_owned(),
            params: json!({"label":"SSH 监控", "metrics":[1,2], "empty":null}),
            timeout_ms: 1000,
        }
    }

    #[test]
    fn wasm_returns_the_actual_utf8_input() {
        let request = request(include_str!("../../nebula_app/examples/plugins/wasm-echo/echo.wat"));
        let expected = request.params.clone();
        assert_eq!(execute(request).unwrap(), expected);
    }

    #[test]
    fn foreign_manifests_are_not_interpreted_as_code_locations() {
        let error = execute(request(r#"{"wasm":[{"url":"https://example.invalid/module.wasm"}]}"#))
            .unwrap_err();
        assert_eq!(error.code, "wasm_compile_failed");
    }

    #[test]
    fn wasi_and_product_runtime_imports_are_not_provided() {
        for module in [
            "(module (import \"wasi_snapshot_preview1\" \"fd_write\" (func (param i32 i32 i32 i32) (result i32))) (func (export \"echo\") (result i32) i32.const 0))",
            "(module (import \"pebrel\" \"runtime_call\" (func)) (func (export \"echo\") (result i32) i32.const 0))",
        ] {
            assert_eq!(execute(request(module)).unwrap_err().code, "wasm_compile_failed");
        }
    }

    #[test]
    fn traps_are_errors_and_a_later_invocation_is_independent() {
        assert_eq!(
            execute(request("(module (func (export \"echo\") (result i32) unreachable))"))
                .unwrap_err()
                .code,
            "wasm_execution_failed"
        );
        let good = request(include_str!("../../nebula_app/examples/plugins/wasm-echo/echo.wat"));
        assert!(execute(good).is_ok());
    }

    #[test]
    fn invalid_output_and_protocol_fail_explicitly() {
        assert_eq!(
            execute(request("(module (func (export \"echo\") (result i32) i32.const 0))"))
                .unwrap_err()
                .code,
            "invalid_wasm_result"
        );
        let mut invalid = request("(module)");
        invalid.protocol += 1;
        assert_eq!(execute(invalid).unwrap_err().code, "plugin_host_protocol");
    }
}
