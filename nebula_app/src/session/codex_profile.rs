//! The literal profile selected at the shell prompt is part of a Codex launch.

fn literal(value: &str) -> Option<&str> {
    let bytes = value.as_bytes();
    (bytes.len() <= 128
        && bytes.first().is_some_and(u8::is_ascii_alphanumeric)
        && bytes.iter().all(|b| b.is_ascii_alphanumeric() || b"._-".contains(b)))
    .then_some(value)
}

/// Recognize a direct launch or the resume command emitted below. Do not infer
/// options from prompt text, shell expressions, wrappers or a second command.
pub(crate) fn launch_profile(command: &str) -> Option<&str> {
    if command.contains(['\n', '\r']) {
        return None;
    }
    let mut words = command.split_ascii_whitespace();
    let program = words.next()?;
    if !["codex", "codex.exe", "codex.cmd", "codex.ps1"]
        .iter()
        .any(|s| program.eq_ignore_ascii_case(s))
    {
        return None;
    }
    let option = words.next()?;
    let value = match option {
        "-p" | "--profile" => words.next()?,
        _ => option.strip_prefix("--profile=")?,
    };
    let value = value
        .strip_prefix('"')
        .and_then(|v| v.strip_suffix('"'))
        .or_else(|| value.strip_prefix('\'').and_then(|v| v.strip_suffix('\'')))
        .unwrap_or(value);
    let name = literal(value)?;
    match (words.next(), words.next(), words.next()) {
        (None, None, None) | (Some("resume"), None, None) => Some(name),
        (Some("resume"), Some(id), None) if literal(id).is_some() => Some(name),
        _ => None,
    }
}

pub(crate) fn resume(command: String, profile: Option<&str>) -> Option<String> {
    let Some(name) = profile else { return Some(command) };
    let name = literal(name)?;
    Some(format!("codex -p {name} {}", command.strip_prefix("codex ")?))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn named_launch_round_trips_through_cold_resume() {
        for command in
            ["codex -p work_2", "CODEX.EXE --profile work_2", "codex.cmd --profile=\"work_2\""]
        {
            let profile = launch_profile(command);
            assert_eq!(profile, Some("work_2"));
            let next = resume("codex resume thread-1".into(), profile).unwrap();
            assert_eq!(next, "codex -p work_2 resume thread-1");
            assert_eq!(launch_profile(&next), profile);
        }
    }

    #[test]
    fn dialogue_compound_commands_and_expansions_are_not_launch_metadata() {
        for line in [
            "codex",
            "echo codex -p example",
            "codex 'try -p foo'",
            "codex -- -p other",
            "codex -p $PROFILE",
            "codex -p a && codex -p b",
            "codex -p a\ncodex",
            "codex -p -x",
        ] {
            assert_eq!(launch_profile(line), None, "{line}");
        }
        assert_eq!(resume("codex resume id".into(), None).as_deref(), Some("codex resume id"));
        assert!(resume("codex resume id".into(), Some("p;x")).is_none());
    }
}
