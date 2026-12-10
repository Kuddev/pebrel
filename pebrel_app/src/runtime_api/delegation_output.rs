//! JSON worker output must also satisfy the terminal's one-line prompt contract.

pub(super) fn escape_controls(encoded: String) -> String {
    if !encoded.chars().any(char::is_control) {
        return encoded;
    }
    use std::fmt::Write as _;
    let mut escaped = String::with_capacity(encoded.len());
    for character in encoded.chars() {
        if character.is_control() {
            write!(escaped, "\\u{:04x}", character as u32)
                .expect("writing to a string cannot fail");
        } else {
            escaped.push(character);
        }
    }
    escaped
}

#[cfg(test)]
mod tests {
    use super::escape_controls;

    #[test]
    fn completion_output_escapes_del_and_c1_controls_as_json_unicode() {
        for value in 0x7f..=0x9f {
            let character = char::from_u32(value).unwrap();
            let encoded = escape_controls(format!("\"完成{character}下一行😀\""));
            assert_eq!(encoded, format!("\"完成\\u{value:04x}下一行😀\""));
            assert!(!encoded.chars().any(char::is_control));
        }
    }

    #[test]
    fn completion_output_preserves_json_escapes_and_readable_unicode() {
        for encoded in
            ["\"完成😀\"", r#""line\nquoted \"result\"""#, r#""literal \\u0085""#, "\"\""]
        {
            assert_eq!(escape_controls(encoded.into()), encoded);
        }
    }

    #[test]
    fn escaped_completion_output_fits_the_prompt_budget() {
        let encoded = escape_controls(format!("\"{}...\"", "\u{85}".repeat(4_000)));
        assert_eq!(encoded.len(), 24_005);
        assert!(!encoded.chars().any(char::is_control));
    }
}
