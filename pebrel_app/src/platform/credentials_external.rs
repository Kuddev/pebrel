use std::io::{self, Read as _, Write as _};
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

use base64::Engine as _;
use pebrel_settings::CredentialBackend;
use serde_json::{Value, json};

const CLI_TIMEOUT: Duration = Duration::from_secs(15);

#[derive(Default)]
struct Cache {
    bw_folder: Option<(String, String)>,
}

fn cache() -> &'static Mutex<Cache> {
    static CACHE: OnceLock<Mutex<Cache>> = OnceLock::new();
    CACHE.get_or_init(|| Mutex::new(Cache::default()))
}

pub(super) fn invalidate_cache() {
    if let Ok(mut guard) = cache().lock() {
        guard.bw_folder = None;
    }
}

pub(super) fn can_store(backend: CredentialBackend) -> bool {
    find_binary(backend).is_some()
}

pub(super) fn load(
    backend: CredentialBackend,
    namespace: &str,
    target: &str,
) -> io::Result<Option<Vec<u8>>> {
    match backend {
        CredentialBackend::Bitwarden => bw_load(namespace, target),
        CredentialBackend::OnePassword => op_load(namespace, target),
        CredentialBackend::System => unreachable!(),
    }
}

pub(super) fn store(
    backend: CredentialBackend,
    namespace: &str,
    target: &str,
    username: &str,
    secret: &[u8],
) -> io::Result<()> {
    let secret = std::str::from_utf8(secret)
        .map_err(|_| io::Error::new(io::ErrorKind::InvalidInput, "Credential must be UTF-8"))?;
    match backend {
        CredentialBackend::Bitwarden => bw_store(namespace, target, username, secret),
        CredentialBackend::OnePassword => op_store(namespace, target, username, secret),
        CredentialBackend::System => unreachable!(),
    }
}

pub(super) fn delete(backend: CredentialBackend, namespace: &str, target: &str) -> io::Result<()> {
    match backend {
        CredentialBackend::Bitwarden => bw_delete(namespace, target),
        CredentialBackend::OnePassword => op_delete(namespace, target),
        CredentialBackend::System => unreachable!(),
    }
}

fn binary_name(backend: CredentialBackend) -> &'static str {
    match backend {
        CredentialBackend::Bitwarden => "bw",
        CredentialBackend::OnePassword => "op",
        CredentialBackend::System => unreachable!(),
    }
}

fn find_binary(backend: CredentialBackend) -> Option<PathBuf> {
    let name = binary_name(backend);
    let paths = std::env::var_os("PATH")?;
    for dir in std::env::split_paths(&paths) {
        #[cfg(windows)]
        for ext in [".exe", ".cmd", ".bat"] {
            let candidate = dir.join(format!("{name}{ext}"));
            if candidate.is_file() {
                return Some(candidate);
            }
        }
        #[cfg(not(windows))]
        {
            let candidate = dir.join(name);
            if candidate.is_file() {
                return Some(candidate);
            }
        }
    }
    None
}

struct CliOutput {
    success: bool,
    stdout: Vec<u8>,
    stderr: Vec<u8>,
}

fn run_cli(
    backend: CredentialBackend,
    args: &[&str],
    stdin_data: Option<&[u8]>,
) -> io::Result<CliOutput> {
    let program = find_binary(backend).ok_or_else(|| {
        io::Error::new(
            io::ErrorKind::NotFound,
            format!("{} CLI not found in PATH", binary_name(backend)),
        )
    })?;
    let mut command = Command::new(program);
    command
        .args(args)
        .stdin(if stdin_data.is_some() { Stdio::piped() } else { Stdio::null() })
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    super::process::hidden_command(&mut command);

    let mut child = command.spawn()?;
    if let Some(bytes) = stdin_data {
        if let Some(mut stdin) = child.stdin.take() {
            if let Err(error) = stdin.write_all(bytes) {
                let _ = child.kill();
                let _ = child.wait();
                return Err(error);
            }
        }
    }

    let mut stdout_pipe = child.stdout.take().unwrap();
    let mut stderr_pipe = child.stderr.take().unwrap();
    let out_reader = std::thread::spawn(move || {
        let mut buf = Vec::new();
        let _ = stdout_pipe.read_to_end(&mut buf);
        buf
    });
    let err_reader = std::thread::spawn(move || {
        let mut buf = Vec::new();
        let _ = stderr_pipe.read_to_end(&mut buf);
        buf
    });

    let deadline = Instant::now() + CLI_TIMEOUT;
    let status = loop {
        if let Some(status) = child.try_wait()? {
            break status;
        }
        if Instant::now() >= deadline {
            let _ = child.kill();
            let _ = child.wait();
            return Err(io::Error::new(
                io::ErrorKind::TimedOut,
                format!("{} CLI timed out", binary_name(backend)),
            ));
        }
        std::thread::sleep(Duration::from_millis(15));
    };

    Ok(CliOutput {
        success: status.success(),
        stdout: out_reader.join().unwrap_or_default(),
        stderr: err_reader.join().unwrap_or_default(),
    })
}

fn cli_error(backend: CredentialBackend, output: &CliOutput) -> io::Error {
    let raw = String::from_utf8_lossy(&output.stderr);
    let msg = raw.trim();
    let fallback = String::from_utf8_lossy(&output.stdout);
    let detail = if msg.is_empty() { fallback.trim() } else { msg };
    let lower = detail.to_ascii_lowercase();
    if lower.contains("locked")
        || lower.contains("not logged in")
        || lower.contains("not signed in")
        || lower.contains("unauthenticated")
    {
        return io::Error::new(
            io::ErrorKind::PermissionDenied,
            format!("{}: {detail}", binary_name(backend)),
        );
    }
    io::Error::other(format!("{}: {detail}", binary_name(backend)))
}

fn bw_folder_id(namespace: &str, create_if_missing: bool) -> io::Result<Option<String>> {
    if let Ok(guard) = cache().lock() {
        if let Some((cached_ns, id)) = &guard.bw_folder {
            if cached_ns == namespace {
                return Ok(Some(id.clone()));
            }
        }
    }

    let output = run_cli(CredentialBackend::Bitwarden, &["list", "folders"], None)?;
    if !output.success {
        return Err(cli_error(CredentialBackend::Bitwarden, &output));
    }
    let folders: Value = serde_json::from_slice(&output.stdout)
        .map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e))?;
    if let Some(id) = folders.as_array().and_then(|arr| {
        arr.iter()
            .find(|f| f.get("name").and_then(Value::as_str) == Some(namespace))
            .and_then(|f| f.get("id").and_then(Value::as_str))
            .map(str::to_owned)
    }) {
        if let Ok(mut guard) = cache().lock() {
            guard.bw_folder = Some((namespace.to_owned(), id.clone()));
        }
        return Ok(Some(id));
    }

    if !create_if_missing {
        return Ok(None);
    }

    let encoded = base64::engine::general_purpose::STANDARD
        .encode(serde_json::to_vec(&json!({ "name": namespace })).unwrap());
    let created =
        run_cli(CredentialBackend::Bitwarden, &["create", "folder"], Some(encoded.as_bytes()))?;
    if !created.success {
        return Err(cli_error(CredentialBackend::Bitwarden, &created));
    }
    let folder: Value = serde_json::from_slice(&created.stdout)
        .map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e))?;
    let id = folder
        .get("id")
        .and_then(Value::as_str)
        .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidData, "bw folder missing id"))?
        .to_owned();
    if let Ok(mut guard) = cache().lock() {
        guard.bw_folder = Some((namespace.to_owned(), id.clone()));
    }
    Ok(Some(id))
}

fn bw_find_item(folder_id: &str, target: &str) -> io::Result<Option<Value>> {
    let output = run_cli(
        CredentialBackend::Bitwarden,
        &["list", "items", "--folderid", folder_id, "--search", target],
        None,
    )?;
    if !output.success {
        return Err(cli_error(CredentialBackend::Bitwarden, &output));
    }
    let items: Value = serde_json::from_slice(&output.stdout)
        .map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e))?;
    Ok(items.as_array().and_then(|arr| {
        arr.iter().find(|item| item.get("name").and_then(Value::as_str) == Some(target)).cloned()
    }))
}

fn bw_load(namespace: &str, target: &str) -> io::Result<Option<Vec<u8>>> {
    let Some(folder_id) = bw_folder_id(namespace, false)? else {
        return Ok(None);
    };
    let Some(item) = bw_find_item(&folder_id, target)? else {
        return Ok(None);
    };
    Ok(item.pointer("/login/password").and_then(Value::as_str).map(|s| s.as_bytes().to_vec()))
}

fn bw_store(namespace: &str, target: &str, username: &str, secret: &str) -> io::Result<()> {
    let folder_id = bw_folder_id(namespace, true)?
        .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidData, "bw folder missing id"))?;
    if let Some(mut item) = bw_find_item(&folder_id, target)? {
        let id = item
            .get("id")
            .and_then(Value::as_str)
            .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidData, "bw item missing id"))?
            .to_owned();
        if !item.get("login").is_some_and(Value::is_object) {
            item["login"] = json!({ "uris": [], "totp": null });
        }
        item["login"]["username"] = Value::String(username.to_owned());
        item["login"]["password"] = Value::String(secret.to_owned());
        let encoded =
            base64::engine::general_purpose::STANDARD.encode(serde_json::to_vec(&item).unwrap());
        let output = run_cli(
            CredentialBackend::Bitwarden,
            &["edit", "item", &id],
            Some(encoded.as_bytes()),
        )?;
        if !output.success {
            return Err(cli_error(CredentialBackend::Bitwarden, &output));
        }
        return Ok(());
    }

    let item = bw_new_item(&folder_id, target, username, secret);
    let encoded =
        base64::engine::general_purpose::STANDARD.encode(serde_json::to_vec(&item).unwrap());
    let output =
        run_cli(CredentialBackend::Bitwarden, &["create", "item"], Some(encoded.as_bytes()))?;
    if !output.success {
        return Err(cli_error(CredentialBackend::Bitwarden, &output));
    }
    Ok(())
}

fn bw_delete(namespace: &str, target: &str) -> io::Result<()> {
    let Some(folder_id) = bw_folder_id(namespace, false)? else {
        return Ok(());
    };
    let Some(item) = bw_find_item(&folder_id, target)? else {
        return Ok(());
    };
    let Some(id) = item.get("id").and_then(Value::as_str) else {
        return Ok(());
    };
    let output = run_cli(CredentialBackend::Bitwarden, &["delete", "item", id], None)?;
    if !output.success {
        return Err(cli_error(CredentialBackend::Bitwarden, &output));
    }
    Ok(())
}

fn bw_new_item(folder_id: &str, target: &str, username: &str, secret: &str) -> Value {
    json!({
        "organizationId": null,
        "collectionIds": null,
        "folderId": folder_id,
        "type": 1,
        "name": target,
        "notes": null,
        "favorite": false,
        "fields": [],
        "login": {
            "uris": [],
            "username": username,
            "password": secret,
            "totp": null
        },
        "reprompt": 0
    })
}

fn op_is_not_found(output: &CliOutput) -> bool {
    let err = String::from_utf8_lossy(&output.stderr).to_ascii_lowercase();
    err.contains("isn't an item") || err.contains("not found")
}

fn op_get_item(vault: &str, target: &str) -> io::Result<Option<Value>> {
    let output = run_cli(
        CredentialBackend::OnePassword,
        &["item", "get", target, "--vault", vault, "--format", "json"],
        None,
    )?;
    if !output.success {
        if op_is_not_found(&output) {
            return Ok(None);
        }
        return Err(cli_error(CredentialBackend::OnePassword, &output));
    }
    let item: Value = serde_json::from_slice(&output.stdout)
        .map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e))?;
    Ok(Some(item))
}

fn op_extract_password(item: &Value) -> Option<Vec<u8>> {
    item.get("fields")?.as_array()?.iter().find_map(|field| {
        let is_password = field.get("id").and_then(Value::as_str) == Some("password")
            || field.get("purpose").and_then(Value::as_str) == Some("PASSWORD")
            || field.get("label").and_then(Value::as_str) == Some("password");
        is_password
            .then(|| field.get("value").and_then(Value::as_str).map(|s| s.as_bytes().to_vec()))
            .flatten()
    })
}

fn op_update_fields(item: &mut Value, username: &str, secret: &str) {
    if !item.get("fields").is_some_and(Value::is_array) {
        item["fields"] = json!([]);
    }
    let fields = item["fields"].as_array_mut().unwrap();
    let mut set_user = false;
    let mut set_pass = false;
    for field in fields.iter_mut() {
        let id = field.get("id").and_then(Value::as_str);
        let purpose = field.get("purpose").and_then(Value::as_str);
        if id == Some("username") || purpose == Some("USERNAME") {
            field["value"] = Value::String(username.to_owned());
            set_user = true;
        } else if id == Some("password") || purpose == Some("PASSWORD") {
            field["value"] = Value::String(secret.to_owned());
            set_pass = true;
        }
    }
    if !set_user {
        fields.push(json!({
            "id": "username",
            "type": "STRING",
            "purpose": "USERNAME",
            "label": "username",
            "value": username
        }));
    }
    if !set_pass {
        fields.push(json!({
            "id": "password",
            "type": "CONCEALED",
            "purpose": "PASSWORD",
            "label": "password",
            "value": secret
        }));
    }
}

fn op_new_item(target: &str, username: &str, secret: &str) -> Value {
    json!({
        "title": target,
        "category": "LOGIN",
        "tags": ["pebrel"],
        "fields": [
            {
                "id": "username",
                "type": "STRING",
                "purpose": "USERNAME",
                "label": "username",
                "value": username
            },
            {
                "id": "password",
                "type": "CONCEALED",
                "purpose": "PASSWORD",
                "label": "password",
                "value": secret
            }
        ]
    })
}

fn op_load(vault: &str, target: &str) -> io::Result<Option<Vec<u8>>> {
    Ok(op_get_item(vault, target)?.and_then(|item| op_extract_password(&item)))
}

fn op_store(vault: &str, target: &str, username: &str, secret: &str) -> io::Result<()> {
    if let Some(mut item) = op_get_item(vault, target)? {
        let id = item
            .get("id")
            .and_then(Value::as_str)
            .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidData, "op item missing id"))?
            .to_owned();
        op_update_fields(&mut item, username, secret);
        let payload = serde_json::to_vec(&item).unwrap();
        let output = run_cli(
            CredentialBackend::OnePassword,
            &["item", "edit", &id, "--vault", vault, "--format", "json"],
            Some(&payload),
        )?;
        if !output.success {
            return Err(cli_error(CredentialBackend::OnePassword, &output));
        }
        return Ok(());
    }

    let payload = serde_json::to_vec(&op_new_item(target, username, secret)).unwrap();
    let output = run_cli(
        CredentialBackend::OnePassword,
        &["item", "create", "--vault", vault, "--format", "json", "-"],
        Some(&payload),
    )?;
    if !output.success {
        return Err(cli_error(CredentialBackend::OnePassword, &output));
    }
    Ok(())
}

fn op_delete(vault: &str, target: &str) -> io::Result<()> {
    let output = run_cli(
        CredentialBackend::OnePassword,
        &["item", "delete", target, "--vault", vault],
        None,
    )?;
    if !output.success && !op_is_not_found(&output) {
        return Err(cli_error(CredentialBackend::OnePassword, &output));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn op_item_password_extraction_and_update() {
        let mut item = op_new_item("Pebrel/SSH/root@host", "root", "secret-1");
        assert_eq!(op_extract_password(&item), Some(b"secret-1".to_vec()));
        op_update_fields(&mut item, "admin", "secret-2");
        assert_eq!(op_extract_password(&item), Some(b"secret-2".to_vec()));
    }

    #[test]
    fn bw_item_payload_shape() {
        let item = bw_new_item("folder-1", "Pebrel/SSH/root@host", "root", "secret-1");
        assert_eq!(item["folderId"], "folder-1");
        assert_eq!(item["login"]["password"], "secret-1");
    }
}
