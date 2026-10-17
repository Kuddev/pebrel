//! Shared data-only protocol. The execution engine is deliberately absent from this library.

use base64::Engine as _;
use serde::{Deserialize, Serialize};
use serde_json::Value;

pub const PROTOCOL_VERSION: u16 = 1;
pub const MAX_MODULE_BYTES: usize = 8 * 1024 * 1024;
pub const MAX_ARGUMENT_BYTES: usize = 64 * 1024;
pub const MAX_REQUEST_BYTES: usize = 12 * 1024 * 1024;
pub const MAX_RESULT_BYTES: usize = 64 * 1024;
pub const MAX_RESPONSE_BYTES: usize = 256 * 1024;

#[derive(Clone, Copy, Debug, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ModuleFormat {
    Wasm,
    Wat,
}

#[derive(Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Request {
    pub protocol: u16,
    pub format: ModuleFormat,
    pub module_base64: String,
    pub handler: String,
    pub params: Value,
    pub timeout_ms: u64,
}

impl Request {
    pub fn module(&self) -> Result<Vec<u8>, Failure> {
        if self.protocol != PROTOCOL_VERSION {
            return Err(Failure::new("plugin_host_protocol", "unsupported host protocol version"));
        }
        if !(1..=30_000).contains(&self.timeout_ms)
            || self.handler.is_empty()
            || self.handler.len() > 96
            || !self
                .handler
                .bytes()
                .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b"._-".contains(&b))
            || !self.params.is_object()
        {
            return Err(Failure::new("invalid_host_request", "invalid command metadata"));
        }
        if self.module_base64.len() > MAX_MODULE_BYTES.div_ceil(3) * 4 {
            return Err(Failure::new("module_too_large", "module exceeds 8 MiB"));
        }
        let mut bytes = base64::prelude::BASE64_STANDARD
            .decode(&self.module_base64)
            .map_err(|error| Failure::new("invalid_module", error))?;
        if bytes.len() > MAX_MODULE_BYTES {
            return Err(Failure::new("module_too_large", "module exceeds 8 MiB"));
        }
        match self.format {
            ModuleFormat::Wasm if !bytes.starts_with(b"\0asm") => {
                return Err(Failure::new("invalid_module", "expected a WebAssembly binary"));
            },
            ModuleFormat::Wat => {
                std::str::from_utf8(&bytes).map_err(|error| Failure::new("invalid_utf8", error))?;
                if bytes.starts_with(b"\xef\xbb\xbf") {
                    drop(bytes.drain(..3));
                }
            },
            ModuleFormat::Wasm => {},
        }
        Ok(bytes)
    }
}

#[derive(Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Failure {
    pub code: String,
    pub message: String,
}

impl Failure {
    pub fn new(code: &str, message: impl std::fmt::Display) -> Self {
        Self { code: code.to_owned(), message: message.to_string().chars().take(2048).collect() }
    }
}

#[derive(Debug, Deserialize, Serialize)]
#[serde(tag = "status", rename_all = "snake_case", deny_unknown_fields)]
pub enum Outcome {
    Ok { result: Value },
    Error { error: Failure },
}

#[derive(Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Response {
    pub protocol: u16,
    pub outcome: Outcome,
}

impl Response {
    pub fn new(result: Result<Value, Failure>) -> Self {
        let outcome = match result {
            Ok(result) => Outcome::Ok { result },
            Err(error) => Outcome::Error { error },
        };
        Self { protocol: PROTOCOL_VERSION, outcome }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn input() -> Value {
        json!({
            "protocol": 1,
            "format": "wat",
            "module_base64": base64::prelude::BASE64_STANDARD.encode("(module)"),
            "handler": "echo",
            "params": {},
            "timeout_ms": 1000,
        })
    }

    #[test]
    fn requests_cannot_supply_host_access_configuration() {
        for field in ["url", "path", "allowed_hosts", "allowed_paths", "wasi", "worker_path"] {
            let mut value = input();
            value[field] = json!(true);
            assert!(serde_json::from_value::<Request>(value).is_err(), "{field}");
        }
    }

    #[test]
    fn protocol_and_module_encoding_are_validated_before_execution() {
        let valid: Request = serde_json::from_value(input()).unwrap();
        assert_eq!(valid.module().unwrap(), b"(module)");
        let mut value = input();
        value["protocol"] = json!(2);
        assert_eq!(
            serde_json::from_value::<Request>(value).unwrap().module().unwrap_err().code,
            "plugin_host_protocol"
        );
        let mut value = input();
        value["format"] = json!("wasm");
        assert_eq!(
            serde_json::from_value::<Request>(value).unwrap().module().unwrap_err().code,
            "invalid_module"
        );
    }
}
