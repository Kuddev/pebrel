//! 供应商模型目录。子 Agent 只引用当前供应商的模型，不隐式改变凭据或线路。

use super::*;

pub fn parse_model_list(text: &str) -> Vec<String> {
    let mut models = Vec::new();
    for id in text.split(|c: char| c == ',' || c == '，' || c.is_whitespace()) {
        let id = clean_provider_field(id, false);
        if !id.is_empty() && !models.contains(&id) {
            models.push(id);
        }
    }
    models
}

pub fn configured_models(provider: &AiProvider) -> Vec<String> {
    let mut models = parse_model_list(&provider.models.join("\n"));
    if !provider.model.is_empty() && !models.contains(&provider.model) {
        models.insert(0, provider.model.clone());
    }
    models
}

pub fn fetch_models(provider: &AiProvider) -> Result<Vec<String>, String> {
    if provider.full_url {
        return Err("Model discovery needs an API base URL, not a full request URL".into());
    }
    let url = test_url(provider).map_err(|_| "Invalid API endpoint")?;
    let secret = load_api_key(&provider.id).map_err(|_| "Credential read failed")?;
    let key = Zeroizing::new(
        String::from_utf8(secret.unwrap_or_default()).map_err(|_| "Invalid credential encoding")?,
    );
    if provider.kind.requires_api_key() && key.is_empty() {
        return Err("Save an API key before fetching models".into());
    }
    let agent: ureq::Agent = ureq::config::Config::builder()
        .timeout_global(Some(Duration::from_secs(12)))
        .max_redirects(0)
        .http_status_as_error(false)
        .build()
        .new_agent();
    let mut request = agent.get(&url);
    request = match provider.kind {
        ProviderKind::Anthropic => {
            request.header("x-api-key", key.as_str()).header("anthropic-version", "2023-06-01")
        },
        ProviderKind::Google => request.header("x-goog-api-key", key.as_str()),
        ProviderKind::AzureOpenAi => request.header("api-key", key.as_str()),
        _ if key.is_empty() => request,
        _ => request.header("Authorization", &format!("Bearer {}", key.as_str())),
    };
    let mut response = request.call().map_err(|_| "Model request failed")?;
    if !response.status().is_success() {
        return Err(format!("Model request: HTTP {}", response.status().as_u16()));
    }
    let text = response
        .body_mut()
        .with_config()
        .limit(2 * 1024 * 1024)
        .read_to_string()
        .map_err(|_| "Invalid model response")?;
    parse_models_response(&text, provider.kind)
}

fn parse_models_response(text: &str, kind: ProviderKind) -> Result<Vec<String>, String> {
    let value: serde_json::Value = serde_json::from_str(text).map_err(|_| "Invalid model JSON")?;
    let field = if kind == ProviderKind::Google { "models" } else { "data" };
    let rows = value.get(field).and_then(|v| v.as_array()).ok_or("Missing model list")?;
    let mut models = Vec::new();
    for row in rows {
        let id = if kind == ProviderKind::Google {
            row.get("name").and_then(|v| v.as_str()).map(|v| v.strip_prefix("models/").unwrap_or(v))
        } else {
            row.get("id").and_then(|v| v.as_str())
        };
        if let Some(id) = id.filter(|id| !id.is_empty() && id.len() <= 512)
            && !models.iter().any(|model| model == id)
        {
            models.push(id.to_owned());
        }
    }
    models.sort();
    if models.is_empty() {
        return Err("The provider returned no models; enter model IDs manually".into());
    }
    Ok(models)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn model_lists_preserve_identity_and_only_include_this_provider() {
        let mut provider = AiProvider::preset(ProviderKind::Custom, "one");
        provider.model = "vendor/model".into();
        provider.models = parse_model_list("other-model, vendor/model\nother-model，last");
        assert_eq!(configured_models(&provider), ["other-model", "vendor/model", "last"]);
        let other = AiProvider::preset(ProviderKind::OpenAi, "two");
        assert!(!configured_models(&provider).contains(&other.model));
    }

    #[test]
    fn model_responses_use_protocol_fields_without_rewriting_ids() {
        assert_eq!(
            parse_models_response(
                r#"{"data":[{"id":"a/b"},{"id":"a/b"},{"id":"c"}]}"#,
                ProviderKind::OpenAi
            )
            .unwrap(),
            ["a/b", "c"]
        );
        assert_eq!(
            parse_models_response(
                r#"{"models":[{"name":"models/gemini-test"}]}"#,
                ProviderKind::Google
            )
            .unwrap(),
            ["gemini-test"]
        );
        assert!(parse_models_response(r#"{"error":"bad"}"#, ProviderKind::Custom).is_err());
    }
}
