//! Persist literal options, never the prompt or an arbitrary shell command.
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LaunchOptions {
    cli: String,
    // None means the invocation cannot be reconstructed without changing its behavior.
    args: Option<Vec<String>>,
}

impl LaunchOptions {
    pub(crate) fn from_submission(cli: &str, command: &str) -> Option<Self> {
        let first = command.split_whitespace().next()?.to_ascii_lowercase();
        if !["", ".exe", ".cmd", ".ps1", ".bat"]
            .iter()
            .any(|suffix| first.strip_prefix(cli) == Some(*suffix))
        {
            // A wrapper may choose another binary, workspace or permission policy.
            return Some(Self { cli: cli.into(), args: None });
        }
        Self::capture(command)
    }

    pub(crate) fn capture(command: &str) -> Option<Self> {
        let (program, rest) = command.trim_start().split_once(char::is_whitespace)?;
        let stem = program.to_ascii_lowercase();
        let cli = [".exe", ".cmd", ".ps1", ".bat"]
            .iter()
            .find_map(|s| stem.strip_suffix(s))
            .unwrap_or(&stem);
        if !matches!(cli, "claude" | "codex" | "gemini" | "opencode") {
            return None;
        }
        let args = words(rest).and_then(|args| options(cli, &args));
        if args.as_ref().is_some_and(Vec::is_empty) {
            return None;
        }
        Some(Self { cli: cli.into(), args })
    }

    pub(crate) fn for_cli(&self, cli: &str) -> Option<Self> {
        (self.cli == cli).then(|| self.clone())
    }

    pub(super) fn codex_picker_command(&self) -> Option<String> {
        // The picker may select a different thread. Preserve the client's
        // isolation and profile, but never apply task-specific options to it.
        let safe = match self.args.as_deref()? {
            [only] => only == "--no-daemon",
            [flag, _] => flag == "-p",
            [first, second, third] => {
                (first == "--no-daemon" && second == "-p")
                    || (first == "-p" && third == "--no-daemon")
            },
            _ => false,
        };
        if !safe {
            return None;
        }
        self.command("codex", "codex resume".into(), None)
    }

    pub(crate) fn needs_print_input(&self) -> bool {
        self.cli == "claude" && self.args.as_ref().is_some_and(|a| a.iter().any(|s| s == "-p"))
    }

    pub(crate) fn command(
        &self,
        cli: &str,
        command: String,
        observed_mode: Option<&str>,
    ) -> Option<String> {
        if self.cli != cli {
            return None;
        }
        let args = self.args.as_ref()?;
        // Validate again on disk input. Only canonical arguments can be emitted.
        if options(cli, args)?.as_slice() != args.as_slice() {
            return None;
        }
        let (program, resume) = command.split_once(' ')?;
        if program != cli {
            return None;
        }
        let mut output = vec![program.to_owned()];
        let mut it = args.iter();
        while let Some(arg) = it.next() {
            if cli == "claude" && observed_mode.is_some() && arg == "--permission-mode" {
                it.next()?;
            } else if arg.is_empty() || arg.contains([' ', '(', ')', ',', ':', '*']) {
                output.push(format!("\"{arg}\""));
            } else {
                output.push(arg.clone());
            }
        }
        output.push(resume.into());
        if cli == "claude"
            && let Some(mode) = observed_mode
        {
            if !valid_value(cli, "--permission-mode", mode) {
                return None;
            }
            output.extend(["--permission-mode".into(), mode.into()]);
        }
        Some(output.join(" "))
    }
}

// Only whole literal words (optionally quoted) are portable across the supported shells.
fn words(line: &str) -> Option<Vec<String>> {
    if line.len() > 4096 || line.contains(['\r', '\n', '\0']) {
        return None;
    }
    let mut words = Vec::new();
    let (mut word, mut quote, mut present) = (String::new(), None, false);
    for c in line.chars() {
        if let Some(q) = quote {
            if c == q {
                quote = None;
            } else {
                word.push(c);
            }
        } else if c == '\'' || c == '"' {
            quote = Some(c);
            present = true;
        } else if c.is_ascii_whitespace() {
            if present {
                words.push(std::mem::take(&mut word));
                present = false;
            }
        } else if "&|;<>`$%!*?()[]{}\\^#~".contains(c) {
            return None;
        } else {
            word.push(c);
            present = true;
        }
    }
    if quote.is_some() {
        return None;
    }
    if present {
        words.push(word);
    }
    (words.len() <= 64).then_some(words)
}

fn literal(value: &str) -> bool {
    let b = value.as_bytes();
    b.len() <= 128
        && b.first().is_some_and(u8::is_ascii_alphanumeric)
        && b.iter().all(|c| c.is_ascii_alphanumeric() || b"._/-".contains(c))
}

fn tool_rule(value: &str) -> bool {
    if value.len() > 256 {
        return false;
    }
    value.split(',').all(|rule| {
        let (name, pattern) = rule.split_once('(').map_or((rule, None), |(n, p)| (n, Some(p)));
        name.as_bytes().first().is_some_and(u8::is_ascii_alphabetic)
            && name.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'_')
            && pattern.is_none_or(|p| {
                p.strip_suffix(')').is_some_and(|p| {
                    !p.is_empty()
                        && p.bytes().all(|c| c.is_ascii_alphanumeric() || b"_.:*/- ".contains(&c))
                })
            })
    })
}

fn valid_value(cli: &str, flag: &str, v: &str) -> bool {
    match (cli, flag) {
        ("codex", "-p") => literal(v) && !v.contains('/'),
        ("codex", "--sandbox") => {
            matches!(v, "read-only" | "workspace-write" | "danger-full-access")
        },
        ("codex", "--ask-for-approval") => {
            matches!(v, "untrusted" | "on-request" | "on-failure" | "never")
        },
        ("claude", "--permission-mode") => matches!(
            v,
            "default" | "acceptEdits" | "plan" | "bypassPermissions" | "auto" | "dontAsk"
        ),
        ("claude", "--input-format" | "--output-format") => {
            matches!(v, "text" | "stream-json") || flag == "--output-format" && v == "json"
        },
        ("gemini", "--approval-mode") => matches!(v, "default" | "auto_edit" | "plan" | "yolo"),
        ("claude" | "opencode", "--agent")
        | ("codex" | "claude" | "gemini" | "opencode", "--model") => literal(v),
        _ => false,
    }
}

fn options(cli: &str, words: &[String]) -> Option<Vec<String>> {
    if words.len() > 64 {
        return None;
    }
    let mut out = Vec::new();
    let mut codex_resume = false;
    let mut allow_selector = false;
    let mut iter = words.iter().map(String::as_str).peekable();
    while let Some(word) = iter.next() {
        if cli == "claude" && word == "--" && out.iter().any(|s| s == "-p") {
            // The remaining words are the previous print request, including any flag-like text.
            break;
        }
        let (flag, attached) = word.split_once('=').map_or((word, None), |(k, v)| (k, Some(v)));
        if cli == "claude"
            && matches!(
                flag,
                "--allowedTools"
                    | "--allowed-tools"
                    | "--disallowedTools"
                    | "--disallowed-tools"
                    | "--tools"
            )
        {
            let canonical = match flag {
                "--allowed-tools" => "--allowedTools",
                "--disallowed-tools" => "--disallowedTools",
                other => other,
            };
            out.push(canonical.into());
            let first = attached.or_else(|| iter.next_if(|v| !v.starts_with('-')))?;
            if !tool_rule(first) && !(canonical == "--tools" && first.is_empty()) {
                return None;
            }
            out.push(first.into());
            while let Some(rule) = iter.next_if(|w| !w.starts_with('-')) {
                if !tool_rule(rule) {
                    return None;
                }
                out.push(rule.into());
            }
            continue;
        }
        if cli == "codex" && word == "--no-daemon" {
            if out.iter().any(|option| option == word) {
                return None;
            }
            out.push(word.into());
            continue;
        }
        if cli == "codex" && word == "resume" && !codex_resume {
            codex_resume = true;
            allow_selector = true;
            continue;
        }
        if allow_selector && (word == "--last" || literal(word)) {
            // The one positional ID or name may follow resume-scoped flags.
            // Consume it like --last, never as launch metadata. A second
            // positional (or one with --last) could be a prompt: reject it.
            allow_selector = false;
            continue;
        }
        if matches!(
            (cli, flag),
            ("claude" | "gemini", "--resume" | "-r") | ("opencode", "--session" | "-s")
        ) {
            let id = attached.or_else(|| iter.next_if(|s| !s.starts_with('-')));
            if id.is_some_and(|id| !literal(id)) {
                return None;
            }
            continue;
        }
        if matches!((cli, flag), ("claude" | "opencode", "--continue" | "-c")) && attached.is_none()
        {
            continue;
        }
        let flag = match (cli, flag) {
            ("claude", "--print" | "-p") => "-p",
            ("claude", "--dangerously-skip-permissions") if attached.is_none() => {
                out.extend(["--permission-mode".into(), "bypassPermissions".into()]);
                continue;
            },
            ("codex", "-p" | "--profile") => "-p",
            ("codex", "-a") => "--ask-for-approval",
            ("codex", "-s") => "--sandbox",
            ("codex" | "gemini" | "opencode", "-m") => "--model",
            // A Claude prompt is input to a previous turn. Do not persist its text.
            ("claude", _) if !word.starts_with('-') && out.iter().any(|s| s == "-p") => continue,
            _ => flag,
        };
        if matches!(
            (cli, flag),
            ("claude", "-p" | "--verbose" | "--allow-dangerously-skip-permissions")
                | ("codex", "--dangerously-bypass-approvals-and-sandbox")
        ) {
            if attached.is_some() {
                return None;
            }
            out.push(flag.into());
            continue;
        }
        let value = attached.or_else(|| iter.next())?;
        if !valid_value(cli, flag, value) {
            return None;
        }
        out.extend([flag.into(), value.into()]);
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn restored(start: &str, cli: &str, mode: Option<&str>) -> Option<String> {
        LaunchOptions::capture(start)?.command(cli, format!("{cli} --resume thread"), mode)
    }

    #[test]
    fn print_does_not_replay_the_prompt_and_the_last_permission_wins() {
        let start = "claude -p 'example prompt' --permission-mode acceptEdits --output-format json";
        assert_eq!(
            restored(start, "claude", Some("plan")).unwrap(),
            "claude -p --output-format json --resume thread --permission-mode plan"
        );
        assert!(!format!("{:?}", LaunchOptions::capture(start)).contains("example prompt"));
        assert_eq!(restored("claude -p", "claude", None).unwrap(), "claude -p --resume thread");
        assert_eq!(
            restored("claude --dangerously-skip-permissions", "claude", Some("default")).unwrap(),
            "claude --resume thread --permission-mode default"
        );
    }

    #[test]
    fn claude_print_option_terminator_ends_launch_metadata() {
        let start =
            "claude -p --permission-mode plan --disallowedTools Edit -- '--model old-request'";
        let opts = LaunchOptions::capture(start).unwrap();
        assert_eq!(
            opts.command("claude", "claude --resume thread".into(), None).as_deref(),
            Some("claude -p --permission-mode plan --disallowedTools Edit --resume thread")
        );
        assert!(!format!("{opts:?}").contains("old-request"));
        for invalid in
            ["claude -- -p", "claude -p --permission-mode -- prompt", "claude -p -- prompt && next"]
        {
            assert!(restored(invalid, "claude", None).is_none(), "{invalid}");
        }
    }

    #[test]
    fn tool_restrictions_survive_without_shell_expansion() {
        let start = "claude -p --disallowed-tools 'Bash(git push:*)' Edit --tools '' --permission-mode plan";
        let command = restored(start, "claude", None).unwrap();
        assert_eq!(
            command,
            "claude -p --disallowedTools \"Bash(git push:*)\" Edit --tools \"\" --permission-mode plan --resume thread"
        );
        assert_eq!(restored(&command, "claude", None).as_deref(), Some(command.as_str()));
    }

    #[test]
    fn profiles_sandbox_and_approval_belong_to_their_cli() {
        let start = "codex -p work -s read-only -a untrusted";
        let opts = LaunchOptions::capture(start).unwrap();
        assert_eq!(
            opts.command("codex", "codex resume thread".into(), None).unwrap(),
            "codex -p work --sandbox read-only --ask-for-approval untrusted resume thread"
        );
        assert!(opts.codex_picker_command().is_none());
        assert!(restored(start, "claude", None).is_none());
        assert_eq!(
            restored("gemini --approval-mode plan -m qa-model", "gemini", None).unwrap(),
            "gemini --approval-mode plan --model qa-model --resume thread"
        );
        assert_eq!(
            restored("opencode --agent build -m qa/model", "opencode", None).unwrap(),
            "opencode --agent build --model qa/model --resume thread"
        );
    }

    #[test]
    fn isolated_codex_resume_never_replays_last_or_a_previous_thread() {
        for (start, expected) in [
            ("codex --no-daemon", "codex --no-daemon resume"),
            ("codex.exe resume previous --no-daemon", "codex --no-daemon resume"),
            ("codex resume --no-daemon previous", "codex --no-daemon resume"),
            ("codex resume -p work previous --no-daemon", "codex -p work --no-daemon resume"),
            (
                "codex.ps1 resume --no-daemon --profile=work 0199a213-c2a4-7cf5-8f6b-d746fbb6e86c",
                "codex --no-daemon -p work resume",
            ),
            ("codex.cmd --no-daemon resume --last", "codex --no-daemon resume"),
            ("codex -p work resume --last --no-daemon", "codex -p work --no-daemon resume"),
            ("codex resume --no-daemon --last --profile=work", "codex --no-daemon -p work resume"),
        ] {
            let options = LaunchOptions::capture(start).unwrap();
            assert_eq!(options.codex_picker_command().as_deref(), Some(expected));
            let exact = options.command("codex", "codex resume verified".into(), None).unwrap();
            assert_eq!(exact, format!("{expected} verified"));
            assert_eq!(LaunchOptions::capture(&exact), Some(options));
        }
        let previous =
            LaunchOptions::capture("codex resume -s read-only previous --no-daemon").unwrap();
        assert!(previous.codex_picker_command().is_none());
        assert_eq!(
            previous.command("codex", "codex resume verified".into(), None).unwrap(),
            "codex --sandbox read-only --no-daemon resume verified"
        );
        let restricted = LaunchOptions::capture("codex --no-daemon -s read-only").unwrap();
        assert!(restricted.codex_picker_command().is_none());
        assert_eq!(
            restricted.command("codex", "codex resume id".into(), None).unwrap(),
            "codex --no-daemon --sandbox read-only resume id"
        );
    }

    #[test]
    fn invalid_daemon_launches_cannot_supply_restore_arguments() {
        for start in [
            "codex --no-daemon=false",
            "codex --no-daemon --no-daemon",
            "codex --no-daemon --last",
            "codex --no-daemon resume id --last",
            "codex resume --no-daemon previous --last",
            "codex resume --no-daemon previous second",
            "codex resume --no-daemon --last prompt",
            "codex resume --no-daemon previous resume",
            "codex resume --no-daemon '$previous'",
            "codex resume=previous --no-daemon",
            "codex --no-daemon previous",
            "codex resume --last --last --no-daemon",
            "codex --no-daemon resume --last 'old prompt'",
            "codex --no-daemon --remote remote",
            "codex --no-daemon && next",
            "claude --no-daemon",
        ] {
            let options = LaunchOptions::capture(start).unwrap();
            assert!(options.args.is_none(), "{start}");
            assert!(options.codex_picker_command().is_none());
        }
        let invalid = LaunchOptions {
            cli: "codex".into(),
            args: Some(vec!["--no-daemon".into(), "-p".into(), "invalid;name".into()]),
        };
        assert!(invalid.codex_picker_command().is_none());
    }

    #[test]
    fn incomplete_and_modified_options_cannot_fall_back_to_a_weaker_command() {
        for start in [
            "claude --permission-mode",
            "claude -p --settings file",
            "claude --permission-mode 'plan;x'",
            "claude -p && next",
            "codex --sandbox strange",
        ] {
            let cli = start.split_whitespace().next().unwrap();
            assert!(restored(start, cli, None).is_none(), "{start}");
        }
        let forged = LaunchOptions {
            cli: "claude".into(),
            args: Some(vec!["--tools".into(), "A$(id)".into()]),
        };
        assert!(forged.command("claude", "claude --resume thread".into(), None).is_none());
        assert!(LaunchOptions::capture("echo claude -p").is_none());
        let wrapped =
            LaunchOptions::from_submission("claude", "env RESTRICTED=1 claude -p").unwrap();
        assert!(wrapped.command("claude", "claude --resume thread".into(), None).is_none());
    }
}
