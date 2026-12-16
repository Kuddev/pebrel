//! Provider-owned OSC title forms. A title never establishes Agent identity.

use super::{AgentKind, AgentStatus};

/// Codex replaces its activity item with this two-frame attention indicator.
/// Match the complete reserved segment, not words appearing in a task name.
fn attention_task(title: &str) -> Option<&str> {
    let title = title.strip_prefix("● ").unwrap_or(title);
    ["[ ! ] Action Required", "[ . ] Action Required"].iter().find_map(|prefix| {
        let rest = title.strip_prefix(prefix)?;
        if rest.is_empty() { Some(rest) } else { rest.strip_prefix(" | ") }
    })
}

pub(crate) fn activity(program: Option<&str>, title: &str) -> Option<AgentStatus> {
    if program.and_then(AgentKind::parse) != Some(AgentKind::Codex) {
        return None;
    }
    let title = title.trim();
    if attention_task(title).is_some() {
        return Some(AgentStatus::Blocked);
    }
    let title = title.strip_prefix("● ").unwrap_or(title);
    let mut chars = title.chars();
    (matches!(chars.next(), Some('⠋' | '⠙' | '⠹' | '⠸' | '⠼' | '⠴' | '⠦' | '⠧' | '⠇' | '⠏'))
        && chars.next().is_none_or(char::is_whitespace))
    .then_some(AgentStatus::Working)
}

/// ConPTY may forward a shell executable or the name of an MCP child as the window title.
pub(crate) fn windows_process_title(title: &str) -> bool {
    let bytes = title.as_bytes();
    let rooted_path = title.starts_with(r"\\")
        || title.starts_with("//")
        || matches!(bytes, [drive, b':', b'\\' | b'/', ..] if drive.is_ascii_alphabetic());
    let command =
        bytes.iter().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.'));
    let exe = title
        .get(title.len().saturating_sub(4)..)
        .is_some_and(|ext| ext.eq_ignore_ascii_case(".exe"));
    exe && (rooted_path || command)
        || command && (title.ends_with("-mcp") || title.starts_with("mcp-server-"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn conpty_titles_do_not_consume_provider_summaries_containing_a_command() {
        for process in [
            r"C:\Program Files\PowerShell\7\pwsh.exe",
            r"\\server\bin\Tool.EXE",
            "node.exe",
            "chrome-devtools-mcp",
            "mcp-server-git",
        ] {
            assert!(windows_process_title(process), "{process}");
        }
        for summary in [
            "Debug chrome-devtools-mcp",
            "Package bin/tool.exe",
            r"排查 C:\Windows\tool.exe",
            "Release plan",
            "改名",
        ] {
            assert!(!windows_process_title(summary), "{summary}");
        }
    }
}

pub(crate) fn task_name(agent: AgentKind, title: &str) -> &str {
    let title = title.trim();
    let title =
        if agent == AgentKind::Codex { attention_task(title).unwrap_or(title) } else { title };
    title.trim_start_matches(|ch: char| ch.is_whitespace() || matches!(ch, '\u{2800}'..='\u{28ff}'))
}
