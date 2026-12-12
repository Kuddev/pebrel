/// Literal argv for an individual entered command. Preserve quoted executable
/// paths and option values; compound expressions have no single executable identity.
pub(crate) fn words(line: &str) -> Option<Vec<String>> {
    let line = line.trim().strip_prefix("& ").unwrap_or(line.trim());
    let mut words = Vec::new();
    let mut word = String::new();
    let mut quote = None;
    let mut started = false;
    for c in line.chars() {
        if quote == Some(c) {
            quote = None;
        } else if quote.is_some() {
            word.push(c);
        } else if matches!(c, '\'' | '"') {
            quote = Some(c);
            started = true;
        } else if matches!(c, ';' | '|' | '&' | '\n' | '\r') {
            return None;
        } else if c.is_whitespace() {
            if started {
                words.push(std::mem::take(&mut word));
                started = false;
            }
        } else {
            started = true;
            word.push(c);
        }
    }
    if quote.is_some() {
        return None;
    }
    if started {
        words.push(word);
    }
    (!words.is_empty()).then_some(words)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn quoted_words_keep_empty_arguments_and_literal_windows_separators() {
        assert_eq!(
            words(r#"& 'C:\Program Files\ssh.exe' -i 'key file' '' host"#).unwrap(),
            [r"C:\Program Files\ssh.exe", "-i", "key file", "", "host"]
        );
        assert_eq!(words("node 'a;b.js' 'a b'").unwrap(), ["node", "a;b.js", "a b"]);
        for command in ["ssh host | cat", "ssh 'host", "codex && echo done", " "] {
            assert!(words(command).is_none(), "{command}");
        }
    }
}
