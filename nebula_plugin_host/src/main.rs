//! A single invocation on stdin/stdout. No network, package discovery or resident daemon.

mod runtime;

use std::io::{Read, Write};

use nebula_plugin_host::{Failure, MAX_REQUEST_BYTES, MAX_RESPONSE_BYTES, Request, Response};

fn run() -> Result<serde_json::Value, Failure> {
    let mut bytes = Vec::new();
    std::io::stdin()
        .lock()
        .take((MAX_REQUEST_BYTES + 1) as u64)
        .read_to_end(&mut bytes)
        .map_err(|error| Failure::new("plugin_host_io", error))?;
    if bytes.len() > MAX_REQUEST_BYTES {
        return Err(Failure::new("host_request_too_large", "host request exceeds its wire limit"));
    }
    let request: Request = serde_json::from_slice(&bytes)
        .map_err(|error| Failure::new("invalid_host_request", error))?;
    runtime::execute(request)
}

fn main() -> std::process::ExitCode {
    let response = Response::new(run());
    let bytes = match serde_json::to_vec(&response) {
        Ok(bytes) if bytes.len() <= MAX_RESPONSE_BYTES => bytes,
        _ => return std::process::ExitCode::FAILURE,
    };
    let mut output = std::io::stdout().lock();
    match output.write_all(&bytes).and_then(|()| output.flush()) {
        Ok(()) => std::process::ExitCode::SUCCESS,
        Err(_) => std::process::ExitCode::FAILURE,
    }
}
