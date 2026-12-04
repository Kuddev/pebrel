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
}
