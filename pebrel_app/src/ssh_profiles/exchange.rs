//! Bounded, credential-free CSV exchange with validation before any mutation.

use super::*;

const MAX_IMPORT_BYTES: usize = 8 * 1024 * 1024;
const MAX_IMPORT_HOSTS: usize = 10_000;

#[derive(Clone, Debug)]
pub(crate) struct HostRecord {
    pub destination: String,
    pub connect_to: Option<String>,
    pub label: String,
    pub organization: HostOrganization,
    // False if the implicit port may differ from the literal :22 in the CSV.
    implicit_port_is_default: bool,
}

pub(crate) fn parse_csv(text: &str) -> Result<Vec<HostRecord>, String> {
    if text.len() > MAX_IMPORT_BYTES {
        return Err("Host import exceeds 8 MiB".into());
    }
    let rows = csv_rows(text.trim_start_matches('\u{feff}'))?;
    let Some(header) = rows.first() else {
        return Err("The host file is empty".into());
    };
    let header: Vec<_> = header.iter().map(|name| name.trim().to_ascii_lowercase()).collect();
    let column = |aliases: &[&str]| header.iter().position(|name| aliases.contains(&name.as_str()));
    let destination = column(&["destination", "host", "hostname", "address"])
        .ok_or("The CSV needs a destination or host column")?;
    let label = column(&["label", "name"]);
    let group = column(&["group", "folder"]);
    let tags = column(&["tags"]);
    let notes = column(&["notes", "description"]);
    let username = column(&["username", "user"]);
    let port = column(&["port"]);
    let connect_to = column(&["connect_to"]);
    let secrets: Vec<_> = header
        .iter()
        .enumerate()
        .filter_map(|(index, name)| {
            matches!(name.as_str(), "password" | "privatekey" | "private_key" | "passphrase")
                .then_some(index)
        })
        .collect();
    let mut records = Vec::new();
    let mut seen = std::collections::HashSet::new();
    for (index, row) in rows.iter().enumerate().skip(1) {
        if row.iter().all(|field| field.trim().is_empty()) {
            continue;
        }
        let field = |index: Option<usize>| {
            index.and_then(|index| row.get(index)).map(|s| s.trim()).unwrap_or_default()
        };
        if secrets.iter().any(|column| !field(Some(*column)).is_empty()) {
            return Err(format!(
                "Row {} contains credentials; import host metadata only",
                index + 1
            ));
        }
        let mut target = field(Some(destination)).to_owned();
        let uri = target.starts_with("ssh://");
        if uri {
            target = target[6..].to_owned();
        }
        if !field(username).is_empty() && !target.contains('@') {
            target = format!("{}@{target}", field(username));
        }
        if !field(port).is_empty() {
            let value = field(port)
                .parse::<u16>()
                .ok()
                .filter(|p| *p != 0)
                .ok_or_else(|| format!("Invalid port on row {}", index + 1))?;
            // A bare IPv6 literal has no port, even if its last segment is
            // numeric. Bracket it intact before adding a separate CSV port.
            let address = target.rsplit('@').next().unwrap_or(&target);
            if address.parse::<std::net::Ipv6Addr>().is_ok() {
                target.insert(target.len() - address.len(), '[');
                target.push(']');
            } else if address.contains(':') && !(address.starts_with('[') && address.ends_with(']'))
            {
                return Err(format!("Ambiguous destination and port on row {}", index + 1));
            }
            target.push_str(&format!(":{value}"));
        }
        if uri {
            target.insert_str(0, "ssh://");
        }
        validate_ssh_destination(&target).map_err(|e| format!("Row {}: {e}", index + 1))?;
        if !seen.insert(target.clone()) {
            return Err(format!("Duplicate destination on row {}: {target}", index + 1));
        }
        let label = field(label).to_owned();
        if label.chars().count() > 256 || label.chars().any(char::is_control) {
            return Err(format!("Invalid host label on row {}", index + 1));
        }
        let organization = HostOrganization::from_inputs(field(group), field(tags), field(notes))
            .map_err(|e| format!("Row {}: {e}", index + 1))?;
        let connect_to = (!field(connect_to).is_empty()).then(|| field(connect_to).to_owned());
        if let Some(address) = &connect_to {
            validate_ssh_destination(address).map_err(|e| format!("Row {}: {e}", index + 1))?;
        }
        records.push(HostRecord {
            destination: target,
            connect_to,
            label,
            organization,
            implicit_port_is_default: true,
        });
        if records.len() > MAX_IMPORT_HOSTS {
            return Err("Host import exceeds 10000 entries".into());
        }
    }
    if records.is_empty() {
        return Err("The CSV has no host records".into());
    }
    Ok(records)
}

/// Called off the UI thread, both before preview and after confirmation. An
/// unresolved alias must not silently turn an explicit port into a different
/// configured one. Never spawn an SSH client or run Match exec during import.
pub(crate) fn check_implicit_ports(records: &mut [HostRecord], config: Option<&str>) {
    use super::connection::destination_parts;
    let mut budget = MAX_IMPORT_BYTES;
    let mut checked = std::collections::HashMap::new();
    for record in records {
        let Ok((_, host, port)) = destination_parts(&record.destination) else { continue };
        if record.connect_to.is_some() || !matches!(port, Some(22) | None) {
            continue;
        }
        record.implicit_port_is_default = *checked.entry(host).or_insert_with(|| {
            let Some(text) = config else { return false };
            if text.is_empty() {
                return true;
            }
            if text.len() > budget {
                return false;
            }
            budget -= text.len();
            crate::ssh_session::implicit_port_is_default(host, text)
        });
    }
}

fn same_written_port(a: &str, b: &str) -> bool {
    use super::connection::destination_parts;
    matches!((destination_parts(a), destination_parts(b)),
        (Ok((_, _, left)), Ok((_, _, right))) if left == right)
}

pub(crate) struct ImportPlan {
    pub added: usize,
    pub destinations: Vec<String>,
}

impl SshProfiles {
    /// Match against the library before import, never against a credential store. Recent
    /// destinations and configured aliases can have passwords without a managed profile.
    pub(crate) fn plan_import(&self, records: &[HostRecord], sources: &[String]) -> ImportPlan {
        use super::connection::normalized_destination;
        use std::collections::{HashMap, HashSet};

        let mut managed: HashSet<_> = self.destinations().collect();
        let mut known = managed.clone();
        known.extend(sources.iter().map(String::as_str));
        let mut equivalents = HashMap::new();
        for &identity in &known {
            if !self.targets.contains_key(identity)
                && let Some(key) = normalized_destination(identity)
            {
                equivalents
                    .entry(key)
                    .and_modify(|unique| *unique = None)
                    .or_insert(Some(identity));
            }
        }
        let mut added = 0;
        let mut destinations = Vec::with_capacity(records.len());
        for record in records {
            let mut identity = record.destination.as_str();
            // Exact identities win. Copies are independent even when the endpoint is identical.
            if record.connect_to.is_none()
                && !known.contains(identity)
                && let Some(key) = normalized_destination(identity)
                && let Some(Some(existing)) = equivalents.get(&key)
                && (record.implicit_port_is_default || same_written_port(identity, existing))
            {
                identity = existing;
            }
            if managed.insert(identity) {
                added += 1;
            }
            destinations.push(identity.to_owned());
        }
        ImportPlan { added, destinations }
    }

    pub(crate) fn import_missing(
        &mut self,
        records: &[HostRecord],
        sources: &[String],
    ) -> Result<ImportPlan, String> {
        let plan = self.plan_import(records, sources);
        let reserved: std::collections::HashSet<_> = sources.iter().collect();
        let mut updated = self.clone();
        for (record, identity) in records.iter().zip(&plan.destinations) {
            validate_ssh_destination(&record.destination)?;
            record.organization.validate()?;
            if updated.contains(identity) {
                continue;
            }
            if record.connect_to.is_some() && reserved.contains(identity) {
                return Err("A copied host cannot redirect an existing SSH destination".into());
            }
            updated.upsert(SshProfileAuth {
                destination: identity.clone(),
                auth: SshAuthMode::Auto,
                private_keys: vec![],
                label: (!record.label.is_empty()).then(|| record.label.clone()),
                icon: None,
                connection: Default::default(),
            });
            updated.set_organization(identity, record.organization.clone())?;
            if let Some(target) = &record.connect_to {
                updated.set_connection_destination(identity, target)?;
            }
        }
        updated.validate_targets()?;
        *self = updated;
        Ok(plan)
    }

    pub(crate) fn export_csv(&self) -> String {
        let mut csv = "destination,label,group,tags,notes,connect_to\r\n".to_owned();
        for profile in &self.profiles {
            let meta = self.organization(&profile.destination);
            let tags = meta.tags.join(";");
            let fields = [
                &profile.destination,
                profile.label.as_deref().unwrap_or_default(),
                &meta.group,
                &tags,
                &meta.notes,
                self.targets.get(&profile.destination).map(String::as_str).unwrap_or_default(),
            ];
            csv.push_str(&fields.into_iter().map(quote_csv).collect::<Vec<_>>().join(","));
            csv.push_str("\r\n");
        }
        csv
    }
}

fn quote_csv(value: &str) -> String {
    format!("\"{}\"", value.replace('"', "\"\""))
}

fn csv_rows(text: &str) -> Result<Vec<Vec<String>>, String> {
    let mut rows = Vec::new();
    let mut row = Vec::new();
    let mut value = String::new();
    let mut quoted = false;
    let mut closed = false;
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        if quoted {
            if c == '"' {
                if chars.peek() == Some(&'"') {
                    chars.next();
                    value.push('"');
                } else {
                    quoted = false;
                    closed = true;
                }
            } else {
                value.push(c);
            }
            continue;
        }
        match c {
            '"' if value.is_empty() && !closed => quoted = true,
            ',' => {
                row.push(std::mem::take(&mut value));
                closed = false;
            },
            '\r' | '\n' => {
                if c == '\r' && chars.peek() == Some(&'\n') {
                    chars.next();
                }
                row.push(std::mem::take(&mut value));
                rows.push(std::mem::take(&mut row));
                closed = false;
                if rows.len() > MAX_IMPORT_HOSTS + 1 {
                    return Err("Too many CSV rows".into());
                }
            },
            _ if closed || c == '"' => return Err("Invalid CSV quoting".into()),
            _ => value.push(c),
        }
    }
    if quoted {
        return Err("Unclosed CSV quote".into());
    }
    if !row.is_empty() || !value.is_empty() || closed {
        row.push(value);
        rows.push(row);
    }
    Ok(rows)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn csv_round_trip_preserves_unicode_quotes_and_multiline_notes_without_secrets() {
        let records = parse_csv("destination,label,group,tags,notes\nroot@a,\"主机,一\",生产,\"db;linux\",\"line 1\nline \"\"2\"\"\"\n").unwrap();
        let mut profiles = SshProfiles::default();
        profiles.import_missing(&records, &[]).unwrap();
        let exported = profiles.export_csv();
        let restored = parse_csv(&exported).unwrap();
        assert_eq!(restored[0].label, "主机,一");
        assert_eq!(restored[0].organization.notes, "line 1\nline \"2\"");
        assert!(!exported.contains("password"));
        assert!(!exported.contains("private_keys"));
    }

    #[test]
    fn invalid_batch_never_partially_mutates_profiles() {
        let mut records = parse_csv("host\na\nb\n").unwrap();
        records[1].destination = "bad;command".into();
        let mut profiles = SshProfiles::default();
        assert!(profiles.import_missing(&records, &[]).is_err());
        let redirect = parse_csv("host,connect_to\nnew,\nbox,other\n").unwrap();
        assert!(profiles.import_missing(&redirect, &["box".into()]).is_err());
        assert_eq!(profiles.destinations().count(), 0);
    }

    #[test]
    fn importing_again_preserves_existing_credentials_and_labels() {
        let records = parse_csv("host,label\na,Original\n").unwrap();
        let mut profiles = SshProfiles::default();
        assert_eq!(profiles.import_missing(&records, &[]).unwrap().added, 1);
        profiles.profiles[0].private_keys.push("private-key".into());
        let incoming = parse_csv("host,label\na,Replacement\nb,New\n").unwrap();
        assert_eq!(profiles.import_missing(&incoming, &[]).unwrap().added, 1);
        assert_eq!(profiles.for_destination("a").label.as_deref(), Some("Original"));
        assert_eq!(profiles.for_destination("a").private_keys, vec![PathBuf::from("private-key")]);
        assert!(!profiles.export_csv().contains("private-key"));
    }

    #[test]
    fn reimport_uses_the_original_login_identity_without_merging_copies_or_accounts() {
        let mut profiles = SshProfiles::default();
        let mut original = profiles.for_destination("Alice@server");
        original.auth = SshAuthMode::Password;
        profiles.upsert(original.clone());
        profiles.duplicate_host("Alice@server", "copy-a").unwrap();
        let records = parse_csv(concat!(
            "host,user,port,connect_to\n",
            "SERVER,Alice,22,\n",
            "server,alice,22,\n",
            "server,Alice,2200,\n",
            "copy-b,,,Alice@server\n",
        ))
        .unwrap();
        let plan = profiles.plan_import(&records, &[]);
        assert_eq!(plan.added, 3);
        assert_eq!(
            plan.destinations,
            ["Alice@server", "alice@server:22", "Alice@server:2200", "copy-b"]
        );
        profiles.import_missing(&records, &[]).unwrap();
        assert_eq!(profiles.for_destination("Alice@server"), original);
        assert!(!profiles.contains("Alice@SERVER:22"));
        assert_eq!(profiles.connection_destination("copy-b"), "Alice@server");
        assert!(profiles.contains("copy-a"));
    }

    #[test]
    fn recently_connected_hosts_keep_their_exact_credential_key_when_becoming_managed() {
        let saved = ["ssh://dev@box:2222".to_owned(), "root@[::1]".to_owned()];
        let mut profiles = SshProfiles::default();
        let records = parse_csv("host,user,port\nbox,dev,2222\n[::1],root,22\n").unwrap();
        let plan = profiles.import_missing(&records, &saved).unwrap();
        assert_eq!(plan.added, 2);
        assert_eq!(plan.destinations, saved);
        assert_eq!(profiles.destinations().collect::<Vec<_>>(), saved);
        let again = profiles.import_missing(&records, &[]).unwrap();
        assert_eq!(again.added, 0);
        assert_eq!(again.destinations, saved);
    }

    #[test]
    fn bracketed_ipv6_and_numeric_ports_keep_the_saved_login_without_splitting_a_literal() {
        let saved =
            ["dev@2001:db8::7".to_owned(), "dev@[::1]:2222".to_owned(), "dev@box:0022".to_owned()];
        let mut profiles = SshProfiles::default();
        let records = parse_csv(
            "host\nssh://dev@[2001:db8::7]:22\ndev@[::1]:02222\ndev@BOX\ndev@2001:db8::7:22\n",
        )
        .unwrap();
        let plan = profiles.import_missing(&records, &saved).unwrap();
        assert_eq!(&plan.destinations[..3], &saved);
        assert_eq!(plan.destinations[3], "dev@2001:db8::7:22");
        assert_eq!(profiles.import_missing(&records, &[]).unwrap().added, 0);
    }

    #[test]
    fn separate_port_brackets_the_entire_ipv6_literal_before_matching_a_saved_host() {
        let records = parse_csv(concat!(
            "host,user,port\n",
            "2001:db8::5,dev,22\n",
            "ssh://2001:db8::7:22,dev,2200\n",
            "root@::1,,2201\n",
        ))
        .unwrap();
        let saved = ["dev@2001:db8::5".to_owned(), "dev@[2001:db8::7:22]:2200".to_owned()];
        let mut profiles = SshProfiles::default();
        let plan = profiles.import_missing(&records, &saved).unwrap();
        assert_eq!(
            plan.destinations,
            ["dev@2001:db8::5", "dev@[2001:db8::7:22]:2200", "root@[::1]:2201"]
        );
        assert_eq!(profiles.import_missing(&records, &[]).unwrap().added, 0);
        for host in ["[::1]:22", "[::1]:", "::z", "example.test:2200", "::1%eth0"] {
            assert!(parse_csv(&format!("host,port\n{host},2222\n")).is_err(), "{host}");
        }
    }

    #[test]
    fn configured_alias_can_outlive_recent_history_but_must_not_redirect_a_login() {
        let aliases = ["Office".to_owned(), "lab".to_owned()];
        let config = "Host Office\n HostName office.test\n Port 22\nHost lab\n Port 2200\n";
        let mut records = parse_csv("host\nssh://office:22\nlab:22\ndev@Office\n").unwrap();
        check_implicit_ports(&mut records, Some(config));
        let mut profiles = SshProfiles::default();
        let redirect = parse_csv("host,connect_to\nOffice,other\n").unwrap();
        assert!(profiles.import_missing(&redirect, &aliases).is_err());
        let plan = profiles.import_missing(&records, &aliases).unwrap();
        assert_eq!(plan.destinations, ["Office", "lab:22", "dev@Office"]);
        assert_eq!(profiles.import_missing(&records, &aliases).unwrap().added, 0);
    }

    #[test]
    fn explicit_22_does_not_adopt_a_nondefault_or_unknown_config_port() {
        let saved = ["dev@office".to_string(), "dev@lab:22".to_string(), "dev@ok".to_string()];
        let mut records = parse_csv("host\ndev@office:22\nssh://dev@lab\ndev@ok:22\n").unwrap();
        let profiles = SshProfiles::default();
        check_implicit_ports(
            &mut records,
            Some("Host office lab\n  Port 2222\nHost *\n  Port 22\n"),
        );
        assert_eq!(
            profiles.plan_import(&records, &saved).destinations,
            ["dev@office:22", "ssh://dev@lab", "dev@ok"]
        );
        for config in [None, Some("Include other\n"), Some("Match exec unknown\n")] {
            check_implicit_ports(&mut records, config);
            assert_eq!(
                profiles.plan_import(&records, &saved).destinations,
                ["dev@office:22", "ssh://dev@lab", "dev@ok:22"]
            );
        }
    }

    #[test]
    fn import_prefers_exact_matches_and_does_not_guess_between_distinct_identities() {
        let mut profiles = SshProfiles::default();
        for host in ["user@host", "user@host:22", "user@2001:db8::1"] {
            profiles.upsert(profiles.for_destination(host));
        }
        let records =
            parse_csv("destination\nuser@host:22\nssh://user@host\nuser@2001:db8::1:22\n").unwrap();
        let plan = profiles.import_missing(&records, &[]).unwrap();
        assert_eq!(plan.added, 2);
        assert_eq!(plan.destinations, ["user@host:22", "ssh://user@host", "user@2001:db8::1:22"]);
    }

    #[test]
    fn rejects_credentials_duplicate_hosts_bad_ports_and_incomplete_quotes() {
        for csv in
            ["host,password\na,secret", "host\na\na", "host,port\na,0", "host\n\"a", "host\n\"a\"x"]
        {
            assert!(parse_csv(csv).is_err(), "{csv}");
        }
    }

    #[test]
    fn importing_ssh_uris_merges_separate_login_columns_inside_the_uri() {
        let rows = parse_csv("host,username,port\nssh://office,deploy,2222\nssh://[::1],admin,2200\nssh://existing@other,ignored,\n").unwrap();
        assert_eq!(
            rows.iter().map(|row| row.destination.as_str()).collect::<Vec<_>>(),
            ["ssh://deploy@office:2222", "ssh://admin@[::1]:2200", "ssh://existing@other"]
        );
        assert!(parse_csv("host,port\nssh://office:2222,2200\n").is_err());
    }
}
