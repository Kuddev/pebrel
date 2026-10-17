//! 独立的一次性执行进程；模块不进入 GUI 地址空间，也不取得 Runtime 传输或凭证。

use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::time::Duration;

use base64::Engine as _;
use nebula_plugin_host::{
    MAX_ARGUMENT_BYTES, MAX_REQUEST_BYTES, MAX_RESPONSE_BYTES, ModuleFormat, Outcome,
    PROTOCOL_VERSION, Request, Response,
};
use serde_json::Value;
use tokio::io::{AsyncReadExt as _, AsyncWriteExt as _};
use tokio::process::{Child, Command};

use super::{Error, Execution, Package, Result, json};

pub(super) fn execute(
    package: &Package,
    handler: &str,
    params: Value,
    timeout: Duration,
) -> Result<Execution> {
    let module = package.wasm_source()?;
    let encoded_params =
        serde_json::to_vec(&params).map_err(|error| Error::new("invalid_arguments", error))?;
    if encoded_params.len() > MAX_ARGUMENT_BYTES {
        return Err(Error::new("arguments_too_large", "Wasm arguments exceed 64 KiB"));
    }
    let request = Request {
        protocol: PROTOCOL_VERSION,
        format: if package.manifest.entry.as_deref().is_some_and(|entry| entry.ends_with(".wat")) {
            ModuleFormat::Wat
        } else {
            ModuleFormat::Wasm
        },
        module_base64: base64::prelude::BASE64_STANDARD.encode(module),
        handler: handler.to_owned(),
        params,
        timeout_ms: timeout.as_millis() as u64,
    };
    let input =
        serde_json::to_vec(&request).map_err(|error| Error::new("invalid_host_request", error))?;
    if input.len() > MAX_REQUEST_BYTES {
        return Err(Error::new("host_request_too_large", "Wasm host request exceeds wire limit"));
    }
    let executable = host_executable()?;
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_io()
        .enable_time()
        .build()
        .map_err(|error| Error::new("plugin_host_io", error))?;
    let result = runtime.block_on(invoke(&executable, input, timeout))?;
    json::validate(&result)?;
    Ok(Execution { result, engine: "wasm", lua_memory_bytes: 0, instruction_ticks: 0 })
}

fn host_executable() -> Result<PathBuf> {
    let current =
        std::env::current_exe().map_err(|error| Error::new("plugin_host_unavailable", error))?;
    // 只信任与产品一同安装的执行器，不使用 PATH 或插件清单提供的可执行路径。
    Ok(current.with_file_name(format!("pebrel-plugin-host{}", std::env::consts::EXE_SUFFIX)))
}

async fn invoke(executable: &Path, input: Vec<u8>, timeout: Duration) -> Result<Value> {
    let mut command = Command::new(executable);
    command
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .kill_on_drop(true)
        .env_clear();
    // 保留系统运行库定位所需变量，不继承账号、代理、密钥等应用环境。
    for name in ["SystemRoot", "WINDIR", "PATH"] {
        if let Some(value) = std::env::var_os(name) {
            command.env(name, value);
        }
    }
    if let Some(directory) = executable.parent() {
        command.current_dir(directory);
    }
    #[cfg(windows)]
    command.creation_flags(0x0800_0000); // CREATE_NO_WINDOW：协议进程不是用户终端。
    let mut child =
        command.spawn().map_err(|error| Error::new("plugin_host_unavailable", error))?;
    let result = match tokio::time::timeout(timeout, exchange(&mut child, input)).await {
        Ok(result) => result,
        Err(_) => Err(Error::new("plugin_timeout", "Wasm command deadline reached")),
    };
    if result.is_err() {
        // 只终止本次插件进程，不向终端发送输入，也不操作用户会话。
        let _ = child.kill().await;
    }
    result
}

async fn exchange(child: &mut Child, input: Vec<u8>) -> Result<Value> {
    let mut stdin =
        child.stdin.take().ok_or_else(|| Error::new("plugin_host_io", "missing worker stdin"))?;
    let stdout =
        child.stdout.take().ok_or_else(|| Error::new("plugin_host_io", "missing worker stdout"))?;
    stdin.write_all(&input).await.map_err(|error| Error::new("plugin_host_io", error))?;
    stdin.shutdown().await.map_err(|error| Error::new("plugin_host_io", error))?;
    drop(stdin);
    let mut output = Vec::new();
    stdout
        .take((MAX_RESPONSE_BYTES + 1) as u64)
        .read_to_end(&mut output)
        .await
        .map_err(|error| Error::new("plugin_host_io", error))?;
    if output.len() > MAX_RESPONSE_BYTES {
        return Err(Error::new("host_response_too_large", "Wasm host response exceeds wire limit"));
    }
    let status = child.wait().await.map_err(|error| Error::new("plugin_host_io", error))?;
    if !status.success() {
        return Err(Error::new("plugin_host_failed", format!("Wasm host exited with {status}")));
    }
    decode_response(&output)
}

fn decode_response(output: &[u8]) -> Result<Value> {
    let response: Response = serde_json::from_slice(output)
        .map_err(|error| Error::new("invalid_host_response", error))?;
    if response.protocol != PROTOCOL_VERSION {
        return Err(Error::new("plugin_host_protocol", "worker protocol version mismatch"));
    }
    match response.outcome {
        Outcome::Ok { result } => Ok(result),
        Outcome::Error { error } => Err(Error::new(error.code, error.message)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn worker_replies_preserve_null_and_reject_invalid_envelopes() {
        let result = serde_json::to_vec(&Response::new(Ok(Value::Null))).unwrap();
        assert_eq!(decode_response(&result).unwrap(), Value::Null);
        for value in [
            json!({"protocol":2,"outcome":{"status":"ok","result":null}}),
            json!({"protocol":1,"outcome":{"status":"ok"}}),
            json!({"protocol":1,"outcome":{"status":"ok","result":null,"error":{}}}),
        ] {
            assert!(decode_response(&serde_json::to_vec(&value).unwrap()).is_err());
        }
    }

    #[test]
    fn absent_worker_fails_without_starting_a_replacement() {
        let directory = tempfile::tempdir().unwrap();
        let runtime = tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap();
        let error = runtime
            .block_on(invoke(
                &directory.path().join("absent-worker"),
                Vec::new(),
                Duration::from_secs(1),
            ))
            .unwrap_err();
        assert_eq!(error.code, "plugin_host_unavailable");
    }
}
