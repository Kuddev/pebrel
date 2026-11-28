//! 编辑器只持久化非密文 TOML；auth.json 草稿的密钥交给系统凭据存储。

use super::*;
use toml_edit::{DocumentMut, value};

pub fn config_text(provider: &AiProvider) -> String {
    let mut doc = provider.config_toml.parse::<DocumentMut>().unwrap_or_default();
    if let Some(providers) = doc.get("model_providers")
        && (providers.as_table_like().is_none()
            || providers.as_table_like().is_some_and(|table| {
                table.iter().any(|(_, entry)| entry.as_table_like().is_none())
            }))
    {
        return provider.config_toml.clone();
    }
    let key = doc.get("model_provider").and_then(|v| v.as_str()).unwrap_or(&provider.id).to_owned();
    doc["model_provider"] = value(key.as_str());
    doc["model"] = value(provider.model.as_str());
    if provider.reasoning_effort.is_empty() {
        doc.remove("model_reasoning_effort");
    } else {
        doc["model_reasoning_effort"] = value(provider.reasoning_effort.as_str());
    }
    doc["model_providers"][key.as_str()]["base_url"] = value(provider.base_url.as_str());
    doc.to_string()
}

pub fn apply_config_draft(provider: &mut AiProvider, text: &str) -> Result<(), String> {
    let doc = text.parse::<DocumentMut>().map_err(|e| e.to_string())?;
    if doc.get("model_provider").is_some_and(|v| !v.is_str()) {
        return Err("model_provider must be a string".into());
    }
    if let Some(providers) = doc.get("model_providers") {
        let providers = providers.as_table_like().ok_or("model_providers must be a table")?;
        for (_, provider) in providers.iter() {
            if provider.as_table_like().is_none() {
                return Err("Each model provider must be a table".into());
            }
        }
    }
    // 凭据有独立编辑区，不能随着普通供应商元数据落盘。
    for forbidden in ["api_key", "experimental_bearer_token", "OPENAI_API_KEY", "ANTHROPIC_API_KEY"]
    {
        if has_key(doc.as_table(), forbidden) {
            return Err(format!("{forbidden}: enter credentials in auth.json"));
        }
    }
    if let Some(model) = doc.get("model") {
        provider.models = configured_models(provider);
        provider.model = model.as_str().ok_or("model must be a string")?.to_owned();
    }
    provider.reasoning_effort = doc
        .get("model_reasoning_effort")
        .map(|v| v.as_str().ok_or("model_reasoning_effort must be a string"))
        .transpose()?
        .unwrap_or("")
        .to_owned();
    let key = doc.get("model_provider").and_then(|v| v.as_str()).unwrap_or(&provider.id);
    if let Some(base) = doc
        .get("model_providers")
        .and_then(|v| v.get(key))
        .and_then(|v| v.get("base_url"))
        .or_else(|| doc.get("base_url"))
    {
        provider.base_url = base.as_str().ok_or("base_url must be a string")?.to_owned();
    }
    provider.config_toml = text.to_owned();
    Ok(())
}

fn has_key(table: &dyn toml_edit::TableLike, key: &str) -> bool {
    table.iter().any(|(name, value)| name.eq_ignore_ascii_case(key) || item_has_key(value, key))
}

fn item_has_key(item: &toml_edit::Item, key: &str) -> bool {
    match item {
        toml_edit::Item::Table(table) => has_key(table, key),
        toml_edit::Item::ArrayOfTables(tables) => tables.iter().any(|table| has_key(table, key)),
        toml_edit::Item::Value(value) => value_has_key(value, key),
        _ => false,
    }
}
fn value_has_key(value: &toml_edit::Value, key: &str) -> bool {
    match value {
        toml_edit::Value::InlineTable(table) => has_key(table, key),
        toml_edit::Value::Array(values) => values.iter().any(|value| value_has_key(value, key)),
        _ => false,
    }
}

pub fn parse_auth_draft(text: &str, hint: &str) -> Result<Option<Zeroizing<String>>, String> {
    let object: serde_json::Value = serde_json::from_str(text).map_err(|e| e.to_string())?;
    let object = object.as_object().ok_or("auth.json must contain a JSON object")?;
    let value = object.get("OPENAI_API_KEY").or_else(|| object.get("ANTHROPIC_API_KEY"));
    let Some(value) = value else {
        return Ok(None);
    };
    let value = value.as_str().ok_or("API key must be a string")?.trim();
    if value.is_empty() || value == hint {
        return Ok(None);
    }
    Ok(Some(Zeroizing::new(value.to_owned())))
}

pub fn load_auth_document(id: &str) -> io::Result<Option<Zeroizing<String>>> {
    #[cfg(windows)]
    {
        let bytes = crate::ssh_credentials::load_generic_secret(&format!(
            "{}/auth",
            credential_target(id)
        ))?;
        bytes
            .map(|bytes| String::from_utf8(bytes).map(Zeroizing::new).map_err(io::Error::other))
            .transpose()
    }
    #[cfg(not(windows))]
    {
        let _ = id;
        Ok(None)
    }
}

pub fn save_auth_document(provider: &AiProvider, text: &str) -> io::Result<()> {
    let mut document: serde_json::Value = serde_json::from_str(text).map_err(io::Error::other)?;
    let object =
        document.as_object_mut().ok_or_else(|| io::Error::other("auth.json must be an object"))?;
    // 提示值只表示旧密钥；密文存储需要还原它，避免把提示值当成凭据。
    for name in ["OPENAI_API_KEY", "ANTHROPIC_API_KEY"] {
        if object
            .get(name)
            .and_then(|v| v.as_str())
            .is_some_and(|value| !value.is_empty() && value == provider.api_key_hint)
            && let Some(bytes) = load_api_key(&provider.id)?
        {
            let key = Zeroizing::new(String::from_utf8(bytes).map_err(io::Error::other)?);
            object.insert(name.into(), serde_json::Value::String(key.to_string()));
        }
    }
    let text = Zeroizing::new(serde_json::to_string_pretty(&document).map_err(io::Error::other)?);
    #[cfg(windows)]
    return crate::ssh_credentials::store_generic_secret(
        &format!("{}/auth", credential_target(&provider.id)),
        text.as_bytes(),
    );
    #[cfg(not(windows))]
    Err(io::Error::new(
        io::ErrorKind::Unsupported,
        "system credential storage is not available on this build",
    ))
}

pub(super) fn delete_auth_document(id: &str) -> io::Result<()> {
    #[cfg(windows)]
    return crate::ssh_credentials::delete_generic_secret(&format!(
        "{}/auth",
        credential_target(id)
    ));
    #[cfg(not(windows))]
    {
        let _ = id;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn editable_config_preserves_unknown_fields_and_updates_model_route() {
        let mut provider = AiProvider::preset(ProviderKind::Custom, "one");
        let text = "model = 'new-model'\nmodel_provider = 'custom'\nmodel_reasoning_effort = 'xhigh'\ncustom_flag = true\n[model_providers.custom]\nbase_url = 'https://example.test/v1'\n";
        apply_config_draft(&mut provider, text).unwrap();
        assert_eq!(provider.model, "new-model");
        assert_eq!(provider.base_url, "https://example.test/v1");
        assert_eq!(provider.reasoning_effort, "xhigh");
        assert!(config_text(&provider).contains("custom_flag = true"));
        assert!(apply_config_draft(&mut provider, "model = [").is_err());
        assert!(apply_config_draft(&mut provider, "model_providers='invalid'").is_err());
        assert!(apply_config_draft(&mut provider, "model_provider=42").is_err());
        assert!(apply_config_draft(&mut provider, "secrets=[{OPENAI_API_KEY='hidden'}]").is_err());
        assert!(apply_config_draft(&mut provider, "[[secrets]]\napi_key='hidden'").is_err());
        assert!(
            apply_config_draft(
                &mut provider,
                "[model_providers.custom]\nexperimental_bearer_token='secret'"
            )
            .is_err()
        );
    }
    #[test]
    fn auth_draft_keeps_stored_keys_and_accepts_direct_input() {
        assert!(
            parse_auth_draft(r#"{"OPENAI_API_KEY":"••••1234"}"#, "••••1234").unwrap().is_none()
        );
        assert_eq!(
            parse_auth_draft(r#"{"ANTHROPIC_API_KEY":"test-key"}"#, " ").unwrap().unwrap().as_str(),
            "test-key"
        );
        assert!(parse_auth_draft("{broken", "").is_err());
        assert!(parse_auth_draft(r#"{"OPENAI_API_KEY":3}"#, "").is_err());
    }
}
