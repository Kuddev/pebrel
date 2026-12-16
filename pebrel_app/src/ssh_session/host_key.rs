//! Verification shared by the handshake and the post-confirmation trust check.
use std::fs::File;
use std::io::{self, BufRead, BufReader, Read as _, Seek as _, SeekFrom, Write as _};
use std::path::Path;

use hmac::{Hmac, KeyInit as _, Mac as _};
use russh::keys::ssh_key::{PublicKey, known_hosts::HostPatterns};
use russh::keys::{Error, parse_public_key_base64};

fn matches_host(field: &str, endpoint: &str, lowercase: Option<&str>) -> bool {
    if !field.contains([',', '*', '?', '!', '|']) {
        return field.eq_ignore_ascii_case(endpoint);
    }
    match field.parse::<HostPatterns>() {
        Ok(HostPatterns::HashedName { salt, hash }) => {
            let matches = |name: &str| {
                let Ok(mut mac) = Hmac::<sha1::Sha1>::new_from_slice(&salt) else { return false };
                mac.update(name.as_bytes());
                mac.verify_slice(&hash).is_ok()
            };
            matches(endpoint) || lowercase.is_some_and(matches)
        },
        Ok(HostPatterns::Patterns(patterns)) => {
            super::config::matches_host_patterns(&patterns, endpoint)
        },
        Err(_) => false,
    }
}

fn record_field(bytes: Option<&[u8]>) -> io::Result<&str> {
    bytes
        .and_then(|field| std::str::from_utf8(field).ok())
        .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidData, "invalid SSH host key record"))
}

fn inspect(mut reader: impl BufRead, endpoint: &str, key: &PublicKey) -> Result<bool, Error> {
    // OpenSSH lowercases hostnames, but native config expansion can preserve
    // their spelling. Match either hash without changing the port or pool key.
    let lowercase =
        endpoint.bytes().any(|b| b.is_ascii_uppercase()).then(|| endpoint.to_ascii_lowercase());
    let mut trusted = false;
    let mut line = Vec::new();
    for number in 1.. {
        line.clear();
        if reader.read_until(b'\n', &mut line)? == 0 {
            break;
        }
        // Comments can use the locale of the machine that wrote the file.
        // Decode only the fields used for the trust decision.
        let mut fields = line.split(u8::is_ascii_whitespace).filter(|field| !field.is_empty());
        let Some(first) = fields.next() else { continue };
        if first.starts_with(b"#") {
            continue;
        }
        let marked = first.starts_with(b"@");
        let hosts = record_field(if marked { fields.next() } else { Some(first) })?;
        if !matches_host(hosts, endpoint, lowercase.as_deref()) {
            continue;
        }
        // A CA entry cannot authorize a bare key. Never reduce a protected
        // record to a first-use confirmation or treat it as a normal pin.
        if marked && first != b"@revoked" {
            return Err(
                io::Error::new(io::ErrorKind::PermissionDenied, "marked SSH host record").into()
            );
        }
        let algorithm = record_field(fields.next())?;
        if algorithm != key.algorithm().as_str() {
            continue;
        }
        let recorded = parse_public_key_base64(record_field(fields.next())?)?;
        let same_key = recorded.key_data() == key.key_data();
        if marked {
            if same_key {
                return Err(io::Error::new(
                    io::ErrorKind::PermissionDenied,
                    "revoked SSH host key",
                )
                .into());
            }
        } else if !same_key {
            return Err(Error::KeyChanged { line: number });
        } else {
            // A later revocation or conflicting pin must still win.
            trusted = true;
        }
    }
    Ok(trusted)
}

fn endpoint(host: &str, port: u16) -> String {
    if port == 22 { host.to_owned() } else { format!("[{host}]:{port}") }
}

pub(super) fn verify(path: &Path, host: &str, port: u16, key: &PublicKey) -> Result<bool, Error> {
    match std::fs::metadata(path) {
        Ok(metadata) if metadata.is_file() => {},
        Ok(_) => {
            return Err(
                io::Error::new(io::ErrorKind::InvalidData, "invalid known_hosts file").into()
            );
        },
        Err(err) if err.kind() == io::ErrorKind::NotFound => return Ok(false),
        Err(err) => return Err(err.into()),
    }
    inspect(BufReader::new(File::open(path)?), &endpoint(host, port), key)
}

pub(super) fn remember(path: &Path, host: &str, port: u16, key: &PublicKey) -> Result<(), Error> {
    if host.is_empty()
        || host.chars().any(|c| c.is_whitespace() || c.is_control())
        || host.contains([',', '*', '?', '!', '#', '@', '|'])
    {
        return Err(io::Error::new(io::ErrorKind::InvalidInput, "invalid SSH hostname").into());
    }
    let endpoint = endpoint(host, port);
    let _lock = crate::atomic_file::try_lock(path)?
        .ok_or_else(|| io::Error::new(io::ErrorKind::WouldBlock, "known_hosts is busy"))?;
    let mut file = crate::platform::regular_file::open_regular_append(path)?;
    // Another connection may have filled in the pin while the user was deciding.
    let length = file.metadata()?.len();
    if inspect(BufReader::new(&file), &endpoint, key)? {
        return Ok(());
    }
    let mut separator = "";
    if length != 0 {
        let mut last = [0];
        file.seek(SeekFrom::End(-1))?;
        file.read_exact(&mut last)?;
        if last[0] != b'\n' {
            separator = "\n";
        }
    }
    let record = format!("{separator}{endpoint} {}\n", key.to_openssh()?);
    if file.metadata()?.len() != length {
        return Err(io::Error::other("known_hosts changed during verification").into());
    }
    file.write_all(record.as_bytes())?;
    file.sync_data()?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use base64::Engine as _;
    use russh::keys::ssh_key::{Algorithm, PrivateKey};

    #[test]
    fn remembering_is_idempotent_preserves_unrelated_bytes_and_refuses_contention() {
        let root = tempfile::tempdir().unwrap();
        let path = root.path().join("known_hosts");
        let key = PrivateKey::random(&mut rand::rng(), Algorithm::Ed25519).unwrap();
        let key = key.public_key();
        for invalid in ["", "*", "host,new", "host\nother", "host other"] {
            assert!(remember(&path, invalid, 22, key).is_err());
        }
        assert!(!path.exists());
        let guard = crate::atomic_file::try_lock(&path).unwrap().unwrap();
        assert!(remember(&path, "fixture", 22, key).is_err());
        drop(guard);
        let original = "# first\r\n# no trailing newline";
        std::fs::write(&path, original).unwrap();
        remember(&path, "fixture", 2222, key).unwrap();
        remember(&path, "fixture", 2222, key).unwrap();
        assert_eq!(
            std::fs::read_to_string(&path).unwrap(),
            format!("{original}\n[fixture]:2222 {}\n", key.to_openssh().unwrap())
        );
        assert!(
            russh::keys::known_hosts::check_known_hosts_path("fixture", 2222, key, &path).unwrap()
        );
    }

    #[test]
    fn shared_tab_separated_pins_ignore_unrelated_invalid_records_and_key_comments() {
        let key = PrivateKey::random(&mut rand::rng(), Algorithm::Ed25519).unwrap();
        let other = PrivateKey::random(&mut rand::rng(), Algorithm::Ed25519).unwrap();
        let entry = key.public_key().to_openssh().unwrap().replace(' ', "\t");
        let file =
            format!("# test\nother ssh-ed25519 broken\n  a,[Fixture]:2222\t{entry} comment\r\n");
        assert!(inspect(file.as_bytes(), "[fixture]:2222", key.public_key()).unwrap());
        assert!(!inspect(file.as_bytes(), "fixture", key.public_key()).unwrap());
        assert!(matches!(
            inspect(file.as_bytes(), "[fixture]:2222", other.public_key()),
            Err(Error::KeyChanged { line: 3 })
        ));
        assert!(inspect(file.as_bytes(), "other", key.public_key()).is_err());
    }

    #[test]
    fn protected_records_are_not_first_use_and_revocation_overrides_an_existing_pin() {
        let key = PrivateKey::random(&mut rand::rng(), Algorithm::Ed25519).unwrap();
        let pin = key.public_key().to_openssh().unwrap();
        let revoked = format!("@revoked\t*.test,!safe.test {pin}\n");
        for source in [
            revoked.clone(),
            format!("a.test {pin}\n{revoked}"),
            format!("@cert-authority a.test {pin}\n"),
        ] {
            assert!(inspect(source.as_bytes(), "a.test", key.public_key()).is_err());
        }
        assert!(!inspect(revoked.as_bytes(), "safe.test", key.public_key()).unwrap());
        let other = PrivateKey::random(&mut rand::rng(), Algorithm::Ed25519).unwrap();
        let rotated = format!("{revoked}a.test {}\n", other.public_key().to_openssh().unwrap());
        assert!(inspect(rotated.as_bytes(), "a.test", other.public_key()).unwrap());
    }

    #[test]
    fn non_utf8_comments_do_not_hide_pins_or_revocations_or_get_rewritten() {
        let root = tempfile::tempdir().unwrap();
        let path = root.path().join("known_hosts");
        let key = PrivateKey::random(&mut rand::rng(), Algorithm::Ed25519).unwrap();
        let key = key.public_key();
        let pin = key.to_openssh().unwrap();
        let mut file = b"  # \xff\r\n".to_vec();
        file.extend_from_slice(format!("fixture {pin}\t").as_bytes());
        file.extend_from_slice(b"\x80\xff");
        assert!(inspect(&file[..], "fixture", key).unwrap());
        std::fs::write(&path, &file).unwrap();
        remember(&path, "fixture", 22, key).unwrap();
        assert_eq!(std::fs::read(&path).unwrap(), file);
        remember(&path, "another", 22, key).unwrap();
        file.extend_from_slice(format!("\nanother {pin}\n").as_bytes());
        assert_eq!(std::fs::read(&path).unwrap(), file);

        file.extend_from_slice(format!("@revoked fixture {pin} ").as_bytes());
        file.push(0xff);
        assert!(inspect(&file[..], "fixture", key).is_err());
        for bad in [b"fixture \xff bad".as_slice(), b"fixture ssh-ed25519 \xff"] {
            assert!(inspect(bad, "fixture", key).is_err());
        }
    }

    #[test]
    fn hashed_endpoints_match_only_their_original_port() {
        let key = PrivateKey::random(&mut rand::rng(), Algorithm::Ed25519).unwrap();
        let salt = [7_u8; 20];
        let other = PrivateKey::random(&mut rand::rng(), Algorithm::Ed25519).unwrap();
        for (name, endpoint) in [
            ("[fixture]:2222", "[fixture]:2222"),
            ("[fixture]:2222", "[Fixture]:2222"),
            ("[Fixture]:2222", "[Fixture]:2222"),
        ] {
            let mut mac = Hmac::<sha1::Sha1>::new_from_slice(&salt).unwrap();
            mac.update(name.as_bytes());
            let b64 = base64::engine::general_purpose::STANDARD;
            let hosts =
                format!("|1|{}|{}", b64.encode(salt), b64.encode(mac.finalize().into_bytes()));
            let entry = format!("{hosts} {}", key.public_key().to_openssh().unwrap());
            let revoked = format!("@revoked {entry}");
            assert!(inspect(entry.as_bytes(), endpoint, key.public_key()).unwrap());
            assert!(inspect(entry.as_bytes(), endpoint, other.public_key()).is_err());
            assert!(inspect(revoked.as_bytes(), endpoint, key.public_key()).is_err());
            assert!(!inspect(entry.as_bytes(), "fixture", key.public_key()).unwrap());
            assert!(!inspect(entry.as_bytes(), "[Fixture]:2223", key.public_key()).unwrap());
        }
    }
}
