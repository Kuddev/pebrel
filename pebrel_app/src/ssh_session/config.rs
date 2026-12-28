//! Conservative fallback for simple ssh_config files when OpenSSH cannot expand them.
//! OpenSSH remains authoritative for Include, Match, tokens and other advanced options.

use super::{SshDestination, default_identity_files, expand_home, parse_host_port_optional};
use crate::platform::tcp::{AddressFamily, SourceBinding};
use std::io;

mod proxy_command;
pub(super) use proxy_command::ProxyCommand;
mod probe;
pub(super) use probe::read as read_probe;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum SshConfigAuthKind {
    PublicKey,
    KeyboardInteractive,
    Password,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct SshAuthConfig {
    pub(super) identities_only: bool,
    pub(super) pubkey_authentication: bool,
    pub(super) preferred_authentications: Option<Vec<SshConfigAuthKind>>,
}

impl Default for SshAuthConfig {
    fn default() -> Self {
        Self {
            identities_only: false,
            pubkey_authentication: true,
            preferred_authentications: None,
        }
    }
}

fn parse_address_family(value: &str) -> Option<AddressFamily> {
    match value.to_ascii_lowercase().as_str() {
        "any" => Some(AddressFamily::Any),
        "inet" => Some(AddressFamily::Ipv4),
        "inet6" => Some(AddressFamily::Ipv6),
        _ => None,
    }
}

fn parse_ssh_yes_no(value: &str) -> Option<bool> {
    if value.eq_ignore_ascii_case("yes") {
        Some(true)
    } else if value.eq_ignore_ascii_case("no") {
        Some(false)
    } else {
        None
    }
}

fn parse_pubkey_authentication(value: &str) -> Option<bool> {
    if value.eq_ignore_ascii_case("no") {
        Some(false)
    } else if value.eq_ignore_ascii_case("yes")
        || value.eq_ignore_ascii_case("unbound")
        || value.eq_ignore_ascii_case("host-bound")
    {
        Some(true)
    } else {
        None
    }
}

fn parse_preferred_authentications(value: &str) -> Vec<SshConfigAuthKind> {
    let mut parsed = Vec::new();
    for item in value.split(',') {
        let kind = match item.trim().to_ascii_lowercase().as_str() {
            "publickey" => Some(SshConfigAuthKind::PublicKey),
            "keyboard-interactive" => Some(SshConfigAuthKind::KeyboardInteractive),
            "password" => Some(SshConfigAuthKind::Password),
            _ => None,
        };
        if let Some(kind) = kind
            && !parsed.contains(&kind)
        {
            parsed.push(kind);
        }
    }
    parsed
}

/// For CSV matching only. Probe the alias *without* the CSV's explicit port,
/// using the existing fail-closed parser. No subprocesses or DNS lookups.
pub(crate) fn implicit_port_is_default(host: &str, text: &str) -> bool {
    match resolve_from_ssh_config_text(host, text) {
        Ok(None) => true,
        Ok(Some(resolved)) => resolved.port == 22,
        Err(_) => false,
    }
}

pub(super) fn resolve_from_ssh_config(original: &str) -> io::Result<Option<SshDestination>> {
    match crate::ssh::read_ssh_config() {
        Ok(text) => resolve_from_ssh_config_text(original, &text),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(error),
    }
}

fn invalid(detail: impl std::fmt::Display) -> io::Error {
    io::Error::new(
        io::ErrorKind::InvalidData,
        format!("Cannot safely expand SSH config without OpenSSH: {detail}"),
    )
}

pub(super) fn resolve_from_ssh_config_text(
    original: &str,
    text: &str,
) -> io::Result<Option<SshDestination>> {
    let address = original.strip_prefix("ssh://").unwrap_or(original);
    let (explicit_user, host_port) =
        address.rsplit_once('@').map_or((None, address), |(user, target)| (Some(user), target));
    let (alias, explicit_port) = parse_host_port_optional(host_port)?;
    let (mut user, mut hostname, mut port, mut proxy_jump) = (None, None, None, None);
    let (mut identities_only, mut pubkey_authentication, mut preferred_authentications) =
        (None, None, None);
    let mut address_family = None;
    let mut source_binding = None;
    let mut forward_agent = None;
    let mut identities = Vec::new();
    let mut identities_specified = false;
    let mut remote_forwards = Vec::new();
    let mut active = true;
    let mut matched = false;
    for line in text.lines() {
        let tokens = crate::ssh::ssh_config_tokens_checked(line)?;
        let Some(keyword) = tokens.first() else { continue };
        let keyword = keyword.to_ascii_lowercase();
        let values = &tokens[1..];
        if matches!(keyword.as_str(), "include" | "match") {
            return Err(invalid(format!("{keyword} requires the system SSH client")));
        }
        if keyword == "host" {
            if values.is_empty() {
                return Err(invalid("Host has no patterns"));
            }
            active = matches_host_patterns(values, &alias);
            matched |= active;
            continue;
        }
        if !active {
            continue;
        }
        if keyword == "remoteforward" {
            let [bind_spec, target_spec] = values else {
                return Err(invalid("invalid RemoteForward value"));
            };
            if bind_spec.contains('%')
                || bind_spec.contains("${")
                || target_spec.contains('%')
                || target_spec.contains("${")
            {
                return Err(invalid("RemoteForward expansion requires the system SSH client"));
            }
            matched = true;
            if let Some(spec) =
                super::remote_forward::parse_remote_forward_tokens(bind_spec, target_spec)
                && !remote_forwards.contains(&spec)
            {
                remote_forwards.push(spec);
            }
            continue;
        }
        let [value] = values else { return Err(invalid(format!("invalid {keyword} value"))) };
        if value.contains('%') || value.contains("${") {
            return Err(invalid(format!("{keyword} expansion requires the system SSH client")));
        }
        matched = true;
        match keyword.as_str() {
            "user" => {
                user.get_or_insert_with(|| value.clone());
            },
            "hostname" => {
                hostname.get_or_insert_with(|| value.clone());
            },
            "identityagent" if crate::platform::ssh_agent::default_agent_selector(value) => {},
            "forwardagent" => {
                let parsed = parse_ssh_yes_no(value)
                    .ok_or_else(|| invalid("unsupported ForwardAgent value"))?;
                forward_agent.get_or_insert(parsed);
            },
            "bindaddress" | "bindinterface" => {
                select_binding(&mut source_binding, &keyword, value);
            },
            "addressfamily" => {
                let parsed =
                    parse_address_family(value).ok_or_else(|| invalid("invalid AddressFamily"))?;
                address_family.get_or_insert(parsed);
            },
            "port" => {
                let parsed = value
                    .parse::<u16>()
                    .ok()
                    .filter(|port| *port != 0)
                    .ok_or_else(|| invalid("invalid Port"))?;
                port.get_or_insert(parsed);
            },
            "identityfile" => {
                identities_specified = true;
                if !value.eq_ignore_ascii_case("none") {
                    let path = expand_home(value);
                    if !identities.contains(&path) {
                        identities.push(path);
                    }
                }
            },
            // Keep `none` as a set value so later wildcard blocks cannot override it.
            "proxyjump" => {
                proxy_jump.get_or_insert_with(|| value.clone());
            },
            "proxycommand" if value.eq_ignore_ascii_case("none") => {
                // ProxyCommand and ProxyJump share the same first-match slot.
                proxy_jump.get_or_insert_with(|| value.clone());
            },
            "identitiesonly" => {
                let parsed =
                    parse_ssh_yes_no(value).ok_or_else(|| invalid("invalid IdentitiesOnly"))?;
                identities_only.get_or_insert(parsed);
            },
            "pubkeyauthentication" => {
                let parsed = parse_pubkey_authentication(value)
                    .ok_or_else(|| invalid("invalid PubkeyAuthentication"))?;
                pubkey_authentication.get_or_insert(parsed);
            },
            "preferredauthentications" => {
                preferred_authentications
                    .get_or_insert_with(|| parse_preferred_authentications(value));
            },
            _ => return Err(invalid(format!("{keyword} requires the system SSH client"))),
        }
    }
    if !matched {
        return Ok(None);
    }
    let user = explicit_user
        .map(str::to_owned)
        .or(user)
        .or_else(|| std::env::var("USERNAME").ok())
        .or_else(|| std::env::var("USER").ok())
        .ok_or_else(|| invalid("no SSH username available"))?;
    let host = hostname.unwrap_or(alias);
    if user.is_empty()
        || host.is_empty()
        || host.chars().any(|ch| ch.is_whitespace() || ch.is_control())
    {
        return Err(invalid("invalid User or HostName"));
    }
    Ok(Some(SshDestination {
        original: original.to_owned(),
        user,
        host,
        port: explicit_port.or(port).unwrap_or(22),
        address_family: address_family.unwrap_or(AddressFamily::Any),
        source_binding,
        forward_agent: forward_agent.unwrap_or(false),
        identity_files: if identities_specified { identities } else { default_identity_files() },
        proxy_jump: proxy_jump.filter(|jump| !jump.eq_ignore_ascii_case("none")),
        proxy_command: None,
        auth_config: SshAuthConfig {
            identities_only: identities_only.unwrap_or(false),
            pubkey_authentication: pubkey_authentication.unwrap_or(true),
            preferred_authentications,
        },
        remote_forwards,
    }))
}

pub(super) fn matches_host_patterns(patterns: &[String], alias: &str) -> bool {
    let mut positive = false;
    for pattern in patterns {
        if let Some(negative) = pattern.strip_prefix('!') {
            if glob_matches(negative, alias) {
                return false;
            }
        } else if glob_matches(pattern, alias) {
            positive = true;
        }
    }
    positive
}

fn glob_matches(pattern: &str, value: &str) -> bool {
    if !pattern.contains(['*', '?']) {
        return pattern.eq_ignore_ascii_case(value);
    }
    let pattern = pattern.to_ascii_lowercase().chars().collect::<Vec<_>>();
    let value = value.to_ascii_lowercase().chars().collect::<Vec<_>>();
    let (mut pattern_index, mut value_index) = (0, 0);
    let mut star = None;
    let mut star_value_index = 0;
    while value_index < value.len() {
        if pattern_index < pattern.len()
            && (pattern[pattern_index] == '?' || pattern[pattern_index] == value[value_index])
        {
            pattern_index += 1;
            value_index += 1;
        } else if pattern_index < pattern.len() && pattern[pattern_index] == '*' {
            star = Some(pattern_index);
            star_value_index = value_index;
            pattern_index += 1;
        } else if let Some(star_index) = star {
            pattern_index = star_index + 1;
            star_value_index += 1;
            value_index = star_value_index;
        } else {
            return false;
        }
    }
    while pattern_index < pattern.len() && pattern[pattern_index] == '*' {
        pattern_index += 1;
    }
    pattern_index == pattern.len()
}

// OpenSSH keeps the first setting of each kind. A specific source address
// takes precedence over an interface, regardless of the order of the two.
fn select_binding(binding: &mut Option<SourceBinding>, key: &str, value: &str) {
    match key {
        "bindaddress" if !matches!(binding, Some(SourceBinding::Address(_))) => {
            *binding = Some(SourceBinding::Address(value.to_owned()));
        },
        "bindinterface" if binding.is_none() => {
            *binding = Some(SourceBinding::Interface(value.to_owned()));
        },
        _ => {},
    }
}

pub(crate) fn parse_resolved_config(original: &str, text: &str) -> Option<SshDestination> {
    let mut user = None;
    let mut host = None;
    let mut port = None;
    let mut address_family = None;
    let mut source_binding = None;
    let mut forward_agent = None;
    let mut custom_agent = false;
    let mut identity_files = Vec::new();
    let mut proxy_jump = None;
    let mut proxy_command = None;
    let mut auth_config = SshAuthConfig::default();
    let mut remote_forwards = Vec::new();
    for line in text.lines() {
        // `ssh -G` emits an already parsed scalar after one delimiter. The
        // file tokenizer would reinterpret apostrophes and ` #` as syntax
        // and collapse spaces in interface aliases and identity paths.
        let Some((key, value)) = line.trim_start().split_once(char::is_whitespace) else {
            continue;
        };
        if value.is_empty() {
            continue;
        }
        match key.to_ascii_lowercase().as_str() {
            "proxycommand" => {
                let command = value.trim();
                if !command.is_empty() && !command.eq_ignore_ascii_case("none") {
                    let address = original.strip_prefix("ssh://").unwrap_or(original);
                    let host = address.rsplit_once('@').map_or(address, |(_, host)| host);
                    let (original_host, _) = parse_host_port_optional(host).ok()?;
                    proxy_command = Some(ProxyCommand::new(command, &original_host));
                }
            },
            "user" if user.is_none() => user = Some(value.to_owned()),
            "hostname" if host.is_none() => host = Some(value.to_owned()),
            "port" if port.is_none() => port = value.parse().ok(),
            // Only the system endpoint is supported. An explicit socket path or
            // IdentityAgent override must never silently select a different agent.
            "forwardagent" => {
                forward_agent.get_or_insert(parse_ssh_yes_no(value).unwrap_or(false));
            },
            "identityagent" => {
                custom_agent |= !crate::platform::ssh_agent::default_agent_selector(value)
            },
            key @ ("bindaddress" | "bindinterface") => {
                select_binding(&mut source_binding, key, value)
            },
            "addressfamily" if address_family.is_none() => {
                address_family = Some(parse_address_family(value)?);
            },
            "identityfile" => {
                if !value.eq_ignore_ascii_case("none") {
                    identity_files.push(expand_home(value));
                }
            },
            "proxyjump" if !value.eq_ignore_ascii_case("none") => {
                proxy_jump = Some(value.to_owned());
            },
            "remoteforward" => {
                super::remote_forward::push_resolved(&mut remote_forwards, value);
            },
            "identitiesonly" => {
                if let Some(parsed) = parse_ssh_yes_no(value) {
                    auth_config.identities_only = parsed;
                }
            },
            "pubkeyauthentication" => {
                if let Some(parsed) = parse_pubkey_authentication(value) {
                    auth_config.pubkey_authentication = parsed;
                }
            },
            "preferredauthentications" => {
                auth_config.preferred_authentications =
                    Some(parse_preferred_authentications(value));
            },
            _ => {},
        }
    }
    Some(SshDestination {
        original: original.to_owned(),
        user: user?,
        host: host?,
        port: port.unwrap_or(22),
        address_family: address_family.unwrap_or(AddressFamily::Any),
        source_binding,
        forward_agent: forward_agent.unwrap_or(false) && !custom_agent,
        identity_files,
        proxy_jump,
        proxy_command,
        auth_config,
        remote_forwards,
    })
}
