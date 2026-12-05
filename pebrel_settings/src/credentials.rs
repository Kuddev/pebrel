use crate::RawSettings;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum CredentialBackend {
    #[default]
    System,
    Bitwarden,
    OnePassword,
}

impl CredentialBackend {
    pub const VALUES: &'static [&'static str] = &["system", "bitwarden", "1password"];

    pub fn from_settings(value: &str) -> Option<Self> {
        match value.trim() {
            "system" => Some(Self::System),
            "bitwarden" => Some(Self::Bitwarden),
            "1password" => Some(Self::OnePassword),
            _ => None,
        }
    }

    pub const fn settings_value(self) -> &'static str {
        Self::VALUES[self as usize]
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CredentialSettings {
    pub backend: CredentialBackend,
    pub namespace: String,
}

impl Default for CredentialSettings {
    fn default() -> Self {
        Self { backend: CredentialBackend::System, namespace: Self::DEFAULT_NAMESPACE.to_owned() }
    }
}

impl CredentialSettings {
    pub const BACKEND_KEY: &'static str = "credential_backend";
    pub const NAMESPACE_KEY: &'static str = "credential_namespace";
    pub const DEFAULT_NAMESPACE: &'static str = "Pebrel";

    pub(crate) fn from_raw(raw: &RawSettings) -> Self {
        let backend = raw
            .value(Self::BACKEND_KEY)
            .and_then(CredentialBackend::from_settings)
            .unwrap_or_default();
        let namespace = raw
            .value(Self::NAMESPACE_KEY)
            .map(str::trim)
            .filter(|v| !v.is_empty())
            .unwrap_or(Self::DEFAULT_NAMESPACE)
            .to_owned();
        Self { backend, namespace }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{RuntimeSettings, apply_updates};

    #[test]
    fn credential_settings_round_trip() {
        let default = RuntimeSettings::from_raw(&RawSettings::from_text("")).credentials;
        assert_eq!(default, CredentialSettings::default());

        let text = apply_updates(
            "",
            &[
                (CredentialSettings::BACKEND_KEY, "1password".into()),
                (CredentialSettings::NAMESPACE_KEY, "DevVault".into()),
            ],
        );
        let parsed = RuntimeSettings::from_raw(&RawSettings::from_text(&text)).credentials;
        assert_eq!(parsed.backend, CredentialBackend::OnePassword);
        assert_eq!(parsed.namespace, "DevVault");
    }
}
