//! OpenSSH command text keeps its quoting and expands only documented tokens.
use std::io;

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ProxyCommand {
    template: String,
    original_host: String,
}

impl ProxyCommand {
    pub(super) fn new(template: &str, original_host: &str) -> Self {
        Self { template: template.to_owned(), original_host: original_host.to_owned() }
    }

    pub(in crate::ssh_session) fn render(
        &self,
        host: &str,
        port: u16,
        user: &str,
    ) -> io::Result<String> {
        let port = port.to_string();
        let mut result = String::with_capacity(self.template.len());
        let mut chars = self.template.chars();
        while let Some(ch) = chars.next() {
            if ch != '%' {
                result.push(ch);
                continue;
            }
            let value = match chars.next() {
                Some('%') => {
                    result.push('%');
                    continue;
                },
                Some('h') => host,
                Some('p') => &port,
                Some('r') => user,
                Some('n') => &self.original_host,
                _ => return Err(io::Error::other("unsupported SSH ProxyCommand token")),
            };
            if value.is_empty()
                || !value.chars().all(|ch| ch.is_alphanumeric() || "-._:@,+=".contains(ch))
            {
                return Err(io::Error::other("unsafe SSH ProxyCommand substitution"));
            }
            result.push_str(value);
        }
        Ok(result)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn config_commands_keep_quoted_arguments_and_original_alias() {
        let command = ProxyCommand::new(
            r#""/tools/proxy client" --host "%h" --port %p --user %r --alias %n --literal %%h"#,
            "office",
        );
        assert_eq!(
            command.render("100.64.0.8", 2200, "deploy").unwrap(),
            r#""/tools/proxy client" --host "100.64.0.8" --port 2200 --user deploy --alias office --literal %h"#
        );
        assert_eq!(
            ProxyCommand::new("tailscale nc %h %p", "::1").render("::1", 2222, "user").unwrap(),
            "tailscale nc ::1 2222"
        );
    }

    #[test]
    fn config_commands_allow_fixed_targets_and_reject_invalid_substitutions() {
        let command = ProxyCommand::new("cloudflared access ssh --hostname %h", "office");
        assert_eq!(
            command.render("office.example", 22, "user").unwrap(),
            "cloudflared access ssh --hostname office.example"
        );
        assert!(command.render("host;touch marker", 22, "user").is_err());
        for template in ["proxy %x", "proxy %"] {
            assert!(ProxyCommand::new(template, "office").render("host", 22, "user").is_err());
        }
        assert_eq!(
            ProxyCommand::new("fixed-tunnel", "office").render("host", 22, "user").unwrap(),
            "fixed-tunnel"
        );
    }
}
