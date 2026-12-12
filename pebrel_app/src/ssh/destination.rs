/// Fold `-l user` / `-p port` into a destination string that reconnects when
/// handed back to `nebula ssh` as a single argument.
pub(super) fn format_destination(
    dest: &str,
    login_user: Option<&str>,
    port: Option<&str>,
) -> String {
    // An ssh:// URI typed by the user already carries everything.
    if dest.starts_with("ssh://") {
        return dest.to_owned();
    }
    let mut host = dest.to_owned();
    if let Some(user) = login_user {
        if !host.contains('@') {
            host = format!("{user}@{host}");
        }
    }
    match port {
        Some(p) if p != "22" => {
            let (user, address) =
                host.rsplit_once('@').map_or((None, host.as_str()), |(u, h)| (Some(u), h));
            let address =
                address.strip_prefix('[').and_then(|h| h.strip_suffix(']')).unwrap_or(address);
            let address =
                if address.contains(':') { format!("[{address}]") } else { address.to_owned() };
            let host = user.map_or_else(|| address.clone(), |user| format!("{user}@{address}"));
            format!("ssh://{host}:{p}")
        },
        _ => host,
    }
}

#[cfg(test)]
mod tests {
    use super::super::ssh_destination;
    use super::format_destination;

    #[test]
    fn remembered_ipv6_hosts_keep_the_explicit_port_and_user() {
        for (host, user, expected) in [
            ("2001:db8::1", Some("deploy"), "ssh://deploy@[2001:db8::1]:2222"),
            ("deploy@2001:db8::1", None, "ssh://deploy@[2001:db8::1]:2222"),
            ("[2001:db8::1]", Some("deploy"), "ssh://deploy@[2001:db8::1]:2222"),
            ("[2001:db8::1]", None, "ssh://[2001:db8::1]:2222"),
            ("jump@root@::1", None, "ssh://jump@root@[::1]:2222"),
            ("office", Some("deploy"), "ssh://deploy@office:2222"),
        ] {
            assert_eq!(format_destination(host, user, Some("2222")), expected);
        }
        assert_eq!(format_destination("::1", None, None), "::1");
        assert_eq!(format_destination("deploy@::1", None, Some("22")), "deploy@::1");
        assert_eq!(
            format_destination("ssh://user@[::1]:2200", Some("ignored"), Some("2222")),
            "ssh://user@[::1]:2200"
        );
    }
    #[test]
    fn destination_parsed_from_typed_logins() {
        let d = ssh_destination;
        assert_eq!(d("ssh host"), Some("host".into()));
        assert_eq!(d("ssh user@host"), Some("user@host".into()));
        assert_eq!(d("  ssh.exe   user@host  "), Some("user@host".into()));
        assert_eq!(d("/usr/bin/ssh host"), Some("host".into()));
        assert_eq!(
            d(r#"& 'C:\Program Files\OpenSSH\ssh.exe' -i 'key file' host"#),
            Some("host".into())
        );
        assert_eq!(d(r#"ssh -o 'ProxyCommand=ssh -W %h:%p jump' host"#), Some("host".into()));
        assert_eq!(d("nebula ssh host"), Some("host".into()));
        assert_eq!(d("pebrel ssh host"), Some("host".into()));
        assert_eq!(d("pebrel.exe ssh -- user@host"), Some("user@host".into()));
        assert_eq!(d("ssh -i key -t user@host"), Some("user@host".into()));
        assert_eq!(d("ssh -J jump user@host"), Some("user@host".into()));
        assert_eq!(d("ssh -- host"), Some("host".into()));
        assert_eq!(d("ssh ssh://user@host:2200"), Some("ssh://user@host:2200".into()));
        // -l / -p fold into a reconnectable single-token destination.
        assert_eq!(d("ssh -l root host"), Some("root@host".into()));
        assert_eq!(d("ssh -lroot host"), Some("root@host".into()));
        assert_eq!(d("ssh -p 2222 host"), Some("ssh://host:2222".into()));
        assert_eq!(d("ssh -p2222 user@host"), Some("ssh://user@host:2222".into()));
        assert_eq!(d("ssh -p 22 host"), Some("host".into())); // default port
        // Bracket IPv6 in the reconnect URI so the explicit port survives.
        assert_eq!(d("ssh -p 2222 ::1"), Some("ssh://[::1]:2222".into()));
        assert_eq!(
            d("ssh -l root -p 2222 2001:db8::1"),
            Some("ssh://root@[2001:db8::1]:2222".into())
        );
        assert_eq!(d("ssh -p 22 ::1"), Some("::1".into()));
        // -l never overrides an explicit user@.
        assert_eq!(d("ssh -l root admin@host"), Some("admin@host".into()));
    }

    #[test]
    fn destination_rejected_for_non_logins() {
        let d = ssh_destination;
        assert_eq!(d(""), None);
        assert_eq!(d("vim notes.md"), None);
        assert_eq!(d("nebula run x"), None);
        assert_eq!(d("pebrel run x"), None);
        assert_eq!(d("ssh"), None); // no destination
        assert_eq!(d("ssh -p 2222"), None);
        assert_eq!(d("ssh host ls -la"), None); // explicit remote command
        assert_eq!(d("ssh -- host ls"), None);
        assert_eq!(d("ssh -G host"), None); // query / no-session forms
        assert_eq!(d("ssh -T git@github.com"), None);
        assert_eq!(d("ssh -N -L 8080:localhost:80 host"), None);
        assert_eq!(d("ssh -fN host"), None);
        assert_eq!(d("ssh -W target:22 jump"), None);
        assert_eq!(d("ssh -V"), None);
        assert_eq!(d("ssh host; echo done"), None);
        assert_eq!(d("ssh host | cat"), None);
        assert_eq!(d("ssh 'host"), None);
    }
}
