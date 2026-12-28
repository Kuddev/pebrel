use std::net::IpAddr;

/// 目标主机是否命中绕过列表。`*` 全绕过，IP 地址按数值匹配。
/// 域名做完整匹配或点边界后缀匹配（`example.com` 命中 `a.example.com`，
/// 不命中 `notexample.com`）。另收 WinINET ProxyOverride 的两种惯用形态：
/// `<local>`（无点主机名）与尾通配（`192.168.*` / `*.example.com`）——
/// Windows 代理软件写进注册表的就是这些，不认等于系统绕过列表白读。
pub(super) fn bypassed(target_host: &str, no_proxy: &[String]) -> bool {
    let host = target_host.trim_end_matches('.').to_ascii_lowercase();
    let host_ip = host.parse::<IpAddr>().ok();
    no_proxy.iter().any(|entry| {
        if entry.contains('/') {
            return host_ip.is_some_and(|ip| in_network(ip, entry));
        }
        if entry == "*" {
            return true;
        }
        if entry == "<local>" {
            return !host.contains('.') && !host.contains(':');
        }
        if let Some(prefix) = entry.strip_suffix('*') {
            if !prefix.is_empty() {
                return host.starts_with(prefix);
            }
        }
        if let Ok(address) = entry.trim_end_matches('.').parse::<IpAddr>() {
            return host_ip == Some(address);
        }
        let suffix = entry
            .strip_prefix("*.")
            .or_else(|| entry.strip_prefix('.'))
            .unwrap_or(entry)
            .trim_end_matches('.');
        host == *suffix || host.ends_with(&format!(".{suffix}"))
    })
}

fn in_network(host: IpAddr, network: &str) -> bool {
    let Some((network, prefix)) = network.split_once('/') else { return false };
    let (Ok(network), Ok(prefix)) = (network.parse::<IpAddr>(), prefix.parse::<u32>()) else {
        return false;
    };
    match (host, network) {
        (IpAddr::V4(host), IpAddr::V4(network)) if prefix <= 32 => {
            let mask = u32::MAX.checked_shl(32 - prefix).unwrap_or(0);
            u32::from(host) & mask == u32::from(network) & mask
        },
        (IpAddr::V6(host), IpAddr::V6(network)) if prefix <= 128 => {
            let mask = u128::MAX.checked_shl(128 - prefix).unwrap_or(0);
            u128::from(host) & mask == u128::from(network) & mask
        },
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn literal_ipv4_bypass_does_not_match_a_dns_suffix() {
        let entries = ["100.64.0.8".into()];
        assert!(bypassed("100.64.0.8", &entries));
        assert!(!bypassed("mesh.100.64.0.8", &entries));
    }

    #[test]
    fn literal_ipv6_bypass_matches_equivalent_spellings() {
        let expanded = "fd00:0:0:0:0:0:0:8";
        assert!(bypassed(expanded, &["fd00::8".into()]));
        assert!(bypassed("fd00::8", &[expanded.into()]));
        assert!(!bypassed("fd00::9", &[expanded.into()]));
    }

    #[test]
    fn private_network_cidr_bypasses_only_matching_ip_addresses() {
        for (network, inside, outside) in [
            ("100.64.0.0/10", "100.100.10.20", "100.128.0.1"),
            ("10.0.0.0/8", "10.255.10.20", "11.0.0.1"),
            ("192.168.2.7/24", "192.168.2.255", "192.168.3.0"),
            ("fd00::/8", "fd12:3456::1", "fc00::1"),
            ("2001:db8::1/128", "2001:db8::1", "2001:db8::2"),
        ] {
            assert!(bypassed(inside, &[network.into()]), "{inside} in {network}");
            assert!(!bypassed(outside, &[network.into()]));
            assert!(!bypassed("office.example", &[network.into()]));
        }
        assert!(bypassed("192.0.2.1", &["0.0.0.0/0".into()]));
        assert!(!bypassed("::1", &["0.0.0.0/0".into()]));
        for entry in ["10.0.0.0/33", "fd00::/129", "host/8", "10.0.0.0/-1"] {
            assert!(!bypassed("10.0.0.1", &[entry.into()]));
        }
    }

    #[test]
    fn dns_and_wininet_bypass_rules_keep_label_boundaries() {
        for entry in ["example.test", ".example.test", "*.example.test"] {
            assert!(bypassed("API.EXAMPLE.TEST", &[entry.into()]));
            assert!(!bypassed("badexample.test", &[entry.into()]));
        }
        assert!(bypassed("100.64.1.1", &["100.64.*".into()]));
        assert!(bypassed("office", &["<local>".into()]));
        assert!(bypassed("::1", &["*".into()]));
    }

    #[test]
    fn absolute_dns_names_keep_the_same_proxy_bypass_as_relative_names() {
        assert!(bypassed("API.EXAMPLE.TEST.", &["example.test".into()]));
        assert!(bypassed("api.example.test", &["example.test.".into()]));
        assert!(!bypassed("badexample.test.", &["example.test".into()]));
    }
}
