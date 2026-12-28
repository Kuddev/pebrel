//! Shared installation policy. Platform adapters supply files and commands;
//! ownership, provider events and feature compatibility have one authority here.

use serde_json::{Value, json};

use super::CodexHookMode;

mod notify;
pub(crate) use notify::{desired_codex_notify, has_codex_notify, stripped_codex_notify};

pub(crate) const CODEX_TURN_EVENTS: &[&str] = &["SessionStart", "UserPromptSubmit", "Stop"];
pub(crate) const CODEX_FULL_EVENTS: &[&str] = &[
    "SessionStart",
    "UserPromptSubmit",
    "PermissionRequest",
    "PreToolUse",
    "PostToolUse",
    "Stop",
    "Interrupt",
    "SessionEnd",
];

pub(crate) fn codex_notify_arguments(doc: &toml_edit::DocumentMut) -> Result<Vec<String>, String> {
    let Some(item) = doc.get("notify") else { return Ok(Vec::new()) };
    let array = item.as_array().ok_or("notify must be an array of strings")?;
    array
        .iter()
        .map(|item| {
            item.as_str()
                .map(str::to_owned)
                .ok_or_else(|| "notify arguments must be strings".to_owned())
        })
        .collect()
}

/// 0.154.0 is the locally verified full contract, not a guessed historical
/// introduction version. Older clients advertising hooks use the three-event
/// contract; clients without that feature retain notify only.
pub(crate) fn codex_mode(version: &str, features: &str) -> Option<CodexHookMode> {
    if !features.lines().any(|line| line.split_whitespace().next() == Some("hooks")) {
        return None;
    }
    let version = version.trim().strip_prefix("codex-cli ")?;
    let mut parts = version.split('.');
    let major: u32 = parts.next()?.parse().ok()?;
    let minor: u32 = parts.next()?.parse().ok()?;
    let patch: u32 = parts.next()?.split('-').next()?.parse().ok()?;
    Some(if (major, minor, patch) >= (0, 154, 0) {
        CodexHookMode::Full
    } else {
        CodexHookMode::Turns
    })
}

impl CodexHookMode {
    pub(crate) fn argument(self) -> &'static str {
        match self {
            Self::Turns => "--hooks=turns",
            Self::Full => "--hooks=full",
        }
    }

    pub(crate) fn events(self) -> &'static [&'static str] {
        match self {
            Self::Turns => CODEX_TURN_EVENTS,
            Self::Full => CODEX_FULL_EVENTS,
        }
    }
}

/// Use the provider's normal command shell. No hook may emit a permission
/// decision, stdout context or a nonzero status on delivery failure.
pub(crate) fn codex_groups(
    command: &str,
    windows_command: Option<&str>,
    mode: CodexHookMode,
) -> Value {
    let mut groups = serde_json::Map::new();
    for &event in mode.events() {
        let mut handler = json!({"type":"command", "command":command, "timeout":3});
        if let Some(windows) = windows_command {
            handler["commandWindows"] = json!(windows);
        }
        let mut group = json!({"hooks":[handler]});
        if event == "PreToolUse" {
            // User questions are a separate structured tool, not permission
            // requests. Ordinary tools must never become attention events.
            group["matcher"] = json!("^request_user_input(_async)?$");
        }
        groups.insert(event.to_owned(), json!([group]));
    }
    Value::Object(groups)
}

/// The marker records exact groups we installed. Never claim a group merely
/// because a command contains our product name. Edited groups remain untouched.
pub(crate) fn merge_groups(
    raw: Option<&str>,
    previous: Option<&str>,
    desired: &Value,
) -> Result<(String, String), String> {
    let mut root: Value = match raw {
        Some(raw) => serde_json::from_str(raw).map_err(|error| error.to_string())?,
        None => json!({}),
    };
    let previous: Value = match previous {
        Some(raw) => serde_json::from_str(raw).map_err(|error| error.to_string())?,
        None => json!({}),
    };
    let object = root.as_object_mut().ok_or("hook config must be an object")?;
    let hooks = object.entry("hooks").or_insert_with(|| json!({}));
    let hooks = hooks.as_object_mut().ok_or("hooks must be an object")?;
    let previous = previous.as_object().ok_or("hook ownership marker must be an object")?;
    let desired = desired.as_object().ok_or("desired hooks must be an object")?;
    // The receipt may be missing after an interrupted install. Track edits to
    // the provider file independently from changes to that receipt.
    let mut changed = false;
    for (event, owned) in previous {
        let owned = owned.as_array().ok_or("owned hook groups must be arrays")?;
        let Some(current) = hooks.get_mut(event) else { continue };
        let current = current.as_array_mut().ok_or("hook groups must be arrays")?;
        let wanted = desired.get(event).and_then(Value::as_array);
        let original_len = current.len();
        for group in owned {
            if !current.contains(group) && !current.is_empty() {
                return Err(format!("edited {event} hook preserved"));
            }
            if wanted.is_some_and(|groups| groups.contains(group)) {
                continue;
            }
            // Codex keys a handler by event and group/handler indices.
            // A one-for-one update must not renumber unrelated commands.
            // Leave an already present replacement at its existing slot.
            if owned.len() == 1
                && let Some([replacement]) = wanted.map(Vec::as_slice)
                && !current.contains(replacement)
                && let Some(slot) = current.iter_mut().find(|item| *item == group)
            {
                *slot = replacement.clone();
                changed = true;
            }
            current.retain(|item| item != group);
        }
        if original_len != current.len() {
            changed = true;
            if current.is_empty() {
                hooks.remove(event);
            }
        }
    }
    for (event, groups) in desired {
        let groups = groups.as_array().ok_or("desired hook groups must be arrays")?;
        let current = hooks.entry(event).or_insert_with(|| json!([]));
        let current = current.as_array_mut().ok_or("hook groups must be arrays")?;
        for group in groups {
            // Keep the first exact match in place, even when only a different
            // event needs repair. Never identify a group by command substring.
            let mut found = false;
            let original_len = current.len();
            current.retain(|item| item != group || !std::mem::replace(&mut found, true));
            if !found {
                current.push(group.clone());
            }
            changed |= current.len() != original_len;
        }
    }
    let content = match raw {
        Some(raw) if !changed => raw.to_owned(),
        _ => serde_json::to_string_pretty(&root).map_err(|error| error.to_string())? + "\n",
    };
    Ok((
        content,
        serde_json::to_string_pretty(&Value::Object(desired.clone()))
            .map_err(|error| error.to_string())?
            + "\n",
    ))
}

/// Preserve comments and all unrelated TOML. An explicit opt-out wins over
/// auto-installation. Return whether we introduced the feature key so removal
/// can restore it without disabling other integrations.
pub(crate) fn enable_codex_feature(raw: &str) -> Result<Option<(String, bool)>, String> {
    let mut doc = raw.parse::<toml_edit::DocumentMut>().map_err(|error| error.to_string())?;
    for key in ["hooks", "codex_hooks"] {
        if doc.get("features").and_then(|item| item.get(key)).and_then(|item| item.as_bool())
            == Some(false)
        {
            return Ok(None);
        }
    }
    let current = doc.get("features").and_then(|item| item.get("hooks"));
    if current.is_some_and(|item| item.as_bool().is_none()) {
        return Err("features.hooks must be a boolean".into());
    }
    if current.is_some() {
        // toml_edit normalizes CRLF and can add a final newline. No feature
        // change means no file replacement, including after an external edit.
        return Ok(Some((raw.to_owned(), false)));
    }
    if doc.get("features").is_none() {
        doc["features"] = toml_edit::Item::Table(toml_edit::Table::new());
    }
    if !doc["features"].is_table_like() {
        return Err("features must be a table".into());
    }
    doc["features"]["hooks"] = toml_edit::value(true);
    Ok(Some((doc.to_string(), true)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn malformed_notifier_arguments_are_not_silently_discarded() {
        for raw in
            ["notify = 'user-tool'", "notify = ['user-tool', 3]", "notify = {command='tool'}"]
        {
            let doc = raw.parse::<toml_edit::DocumentMut>().unwrap();
            assert!(codex_notify_arguments(&doc).is_err(), "{raw}");
        }
        let doc = "notify = ['user-tool', '--label', '中文']".parse().unwrap();
        assert_eq!(codex_notify_arguments(&doc).unwrap(), ["user-tool", "--label", "中文"]);
        assert!(codex_notify_arguments(&toml_edit::DocumentMut::new()).unwrap().is_empty());
    }

    #[test]
    fn version_and_advertised_feature_select_the_installed_contract() {
        assert_eq!(codex_mode("codex-cli 0.154.0", "hooks stable true"), Some(CodexHookMode::Full));
        assert_eq!(
            codex_mode("codex-cli 0.120.0", "hooks experimental false"),
            Some(CodexHookMode::Turns)
        );
        assert_eq!(codex_mode("codex-cli 0.154.0", "other stable true"), None);
        assert_eq!(codex_mode("invalid", "hooks stable true"), None);
    }

    #[test]
    fn merge_upgrade_and_remove_preserve_foreign_hooks_and_metadata() {
        let foreign =
            json!({"hooks":[{"type":"command","command":"user-tool"}],"matcher":"custom"});
        let original = json!({"description":"user","hooks":{"Stop":[foreign]}}).to_string();
        let desired = codex_groups("old-helper", None, CodexHookMode::Turns);
        let (first, marker) = merge_groups(Some(&original), None, &desired).unwrap();
        assert_eq!(
            merge_groups(Some(&first), Some(&marker), &desired).unwrap(),
            (first.clone(), marker.clone())
        );
        let mut duplicated: Value = serde_json::from_str(&first).unwrap();
        duplicated["hooks"]["Stop"].as_array_mut().unwrap().push(desired["Stop"][0].clone());
        assert_eq!(
            merge_groups(Some(&duplicated.to_string()), Some(&marker), &desired).unwrap().0,
            first,
        );
        let full = codex_groups("new-helper", Some("windows-helper"), CodexHookMode::Full);
        let (upgraded, marker) = merge_groups(Some(&first), Some(&marker), &full).unwrap();
        let root: Value = serde_json::from_str(&upgraded).unwrap();
        assert_eq!(root["hooks"]["Stop"].as_array().unwrap().len(), 2);
        let (removed, _) = merge_groups(Some(&upgraded), Some(&marker), &json!({})).unwrap();
        assert_eq!(
            serde_json::from_str::<Value>(&removed).unwrap(),
            serde_json::from_str::<Value>(&original).unwrap()
        );
    }

    #[test]
    fn upgrading_the_managed_command_preserves_other_group_indices() {
        let old = codex_groups("original", None, CodexHookMode::Turns);
        let new = codex_groups("relocated", Some("new-win"), CodexHookMode::Full);
        let first = json!({"hooks":[{"type":"command","command":"first"}]});
        let last = json!({"hooks":[{"type":"command","command":"last"}]});
        let mut root = json!({"hooks":old});
        for event in CODEX_TURN_EVENTS {
            root["hooks"][*event] = json!([first, old[*event][0], last]);
        }
        let (updated, receipt) =
            merge_groups(Some(&root.to_string()), Some(&old.to_string()), &new).unwrap();
        let installed: Value = serde_json::from_str(&updated).unwrap();
        for event in CODEX_TURN_EVENTS {
            assert_eq!(installed["hooks"][*event], json!([first, new[*event][0], last]));
        }
        assert_eq!(merge_groups(Some(&updated), Some(&receipt), &new).unwrap().0, updated);
        let (removed, _) = merge_groups(Some(&updated), Some(&receipt), &json!({})).unwrap();
        let clean: Value = serde_json::from_str(&removed).unwrap();
        for event in CODEX_TURN_EVENTS {
            assert_eq!(clean["hooks"][*event], json!([first, last]));
        }
    }

    #[test]
    fn replacement_does_not_claim_edited_hooks_or_duplicate_a_partial_upgrade() {
        let old = codex_groups("old", None, CodexHookMode::Turns);
        let new = codex_groups("new", None, CodexHookMode::Turns);
        let user = json!({"hooks":[{"type":"command","command":"custom"}]});
        let mut root = json!({"hooks":old});
        root["hooks"]["Stop"] = json!([user]);
        let merge =
            |root: &Value| merge_groups(Some(&root.to_string()), Some(&old.to_string()), &new);
        assert!(merge(&root).is_err());
        for entries in [
            json!([new["Stop"][0], user, old["Stop"][0]]),
            json!([old["Stop"][0], user, old["Stop"][0]]),
        ] {
            root["hooks"]["Stop"] = entries;
            let (updated, _) = merge(&root).unwrap();
            let result: Value = serde_json::from_str(&updated).unwrap();
            assert_eq!(result["hooks"]["Stop"], json!([new["Stop"][0], user]));
        }
    }

    #[test]
    fn repairing_one_event_does_not_move_or_reinstall_other_handlers() {
        let desired = codex_groups("helper", None, CodexHookMode::Full);
        let (first, marker) = merge_groups(None, None, &desired).unwrap();
        let mut edited: Value = serde_json::from_str(&first).unwrap();
        let user = json!({"hooks":[{"type":"command", "command":"user-tool"}]});
        edited["hooks"]["Stop"].as_array_mut().unwrap().push(user.clone());
        edited["hooks"].as_object_mut().unwrap().remove("SessionStart");
        let (updated, receipt) =
            merge_groups(Some(&edited.to_string()), Some(&marker), &desired).unwrap();
        let repaired: Value = serde_json::from_str(&updated).unwrap();
        assert_eq!(repaired["hooks"]["SessionStart"], desired["SessionStart"]);
        assert_eq!(repaired["hooks"]["Stop"], edited["hooks"]["Stop"]);
        assert_eq!(receipt, marker);
        assert_eq!(merge_groups(Some(&updated), Some(&receipt), &desired).unwrap().0, updated);

        let mut duplicates = repaired;
        duplicates["hooks"]["Stop"].as_array_mut().unwrap().push(desired["Stop"][0].clone());
        let (deduped, _) =
            merge_groups(Some(&duplicates.to_string()), Some(&marker), &desired).unwrap();
        assert_eq!(
            serde_json::from_str::<Value>(&deduped).unwrap()["hooks"]["Stop"],
            edited["hooks"]["Stop"]
        );
        let (removed, _) = merge_groups(Some(&deduped), Some(&marker), &json!({})).unwrap();
        assert_eq!(
            serde_json::from_str::<Value>(&removed).unwrap()["hooks"]["Stop"],
            json!([user])
        );
    }

    #[test]
    fn recovering_a_receipt_does_not_reformat_correct_or_unrelated_config() {
        let desired = codex_groups("helper", None, CodexHookMode::Full);
        let mut root = json!({"hooks":desired, "metadata":"keep"});
        root["hooks"]["Unrelated"] = json!([]);
        root["hooks"]["Stop"].as_array_mut().unwrap().push(json!({"hooks":[]}));
        let raw = format!("{root}\r\n");
        let (after, receipt) = merge_groups(Some(&raw), None, &desired).unwrap();
        assert_eq!(after, raw);
        assert_eq!(merge_groups(Some(&after), Some(&receipt), &desired).unwrap().0, raw);
        let (removed, _) = merge_groups(Some(&raw), Some(&receipt), &json!({})).unwrap();
        let cleaned: Value = serde_json::from_str(&removed).unwrap();
        assert_eq!(cleaned["hooks"], json!({"Unrelated":[], "Stop":[{"hooks":[]}]}));
        for raw in ["{\"metadata\": 2}", "{\"hooks\":{\"Unrelated\":[]}}\r\n"] {
            assert_eq!(merge_groups(Some(raw), Some(&receipt), &json!({})).unwrap().0, raw);
        }
    }

    #[test]
    fn missing_receipt_still_repairs_exact_duplicates_in_place() {
        let desired = codex_groups("helper", None, CodexHookMode::Turns);
        let owned = &desired["Stop"][0];
        let user = json!({"hooks":[{"command":"keep"}]});
        let raw = json!({"hooks":{"Stop":[owned,user,owned],"Other":[]}});
        let (after, _) = merge_groups(Some(&raw.to_string()), None, &desired).unwrap();
        let repaired: Value = serde_json::from_str(&after).unwrap();
        assert_eq!(repaired["hooks"]["Stop"], json!([owned, user]));
        assert_eq!(repaired["hooks"]["Other"], json!([]));
    }

    #[test]
    fn edited_and_malformed_hook_configs_are_not_overwritten() {
        let desired = codex_groups("helper", None, CodexHookMode::Full);
        let (raw, marker) = merge_groups(None, None, &desired).unwrap();
        let mut edited: Value = serde_json::from_str(&raw).unwrap();
        edited["hooks"]["Stop"][0]["hooks"][0]["timeout"] = json!(9);
        assert!(merge_groups(Some(&edited.to_string()), Some(&marker), &desired).is_err());
        for bad in ["[]", "{broken", r#"{"hooks":[]}"#, r#"{"hooks":{"Stop":true}}"#] {
            assert!(merge_groups(Some(bad), None, &desired).is_err());
        }
    }

    #[test]
    fn enabled_codex_feature_keeps_the_original_toml_bytes() {
        for raw in [
            "# user\r\n[features]\r\nhooks = true\r\n",
            "features = { hooks = true } # no final newline",
        ] {
            let (config, introduced) = enable_codex_feature(raw).unwrap().unwrap();
            assert!(!introduced);
            assert_eq!(config, raw);
        }
    }

    #[test]
    fn feature_installation_respects_user_opt_out_and_comments() {
        assert!(enable_codex_feature("[features]\nhooks = false\n").unwrap().is_none());
        assert!(enable_codex_feature("[features]\ncodex_hooks = false\n").unwrap().is_none());
        let (result, introduced) =
            enable_codex_feature("# keep\nmodel = 'user-model'\n").unwrap().unwrap();
        assert!(introduced && result.contains("# keep") && result.contains("'user-model'"));
        assert!(!enable_codex_feature(&result).unwrap().unwrap().1);
        assert!(enable_codex_feature("features = 3\n").is_err());
    }
}
