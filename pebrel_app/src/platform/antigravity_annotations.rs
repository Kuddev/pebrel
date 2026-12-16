//! Read the local Antigravity CLI's title for a single identified conversation.

use std::io::Read;
use std::path::{Path, PathBuf};

const MAX_ANNOTATION_BYTES: u64 = 64 * 1024;

pub(crate) fn directory() -> Option<PathBuf> {
    Some(super::dirs::home_dir()?.join(".gemini").join("antigravity-cli"))
}

pub(crate) fn title(session_id: &str) -> Option<String> {
    read_title(&directory()?, session_id)
}

fn read_title(root: &Path, session_id: &str) -> Option<String> {
    if !crate::session::valid_uuid(session_id) {
        return None;
    }
    let file = super::regular_file::open_regular_under_root(
        root,
        &["annotations", &format!("{session_id}.pbtxt")],
    )
    .ok()?;
    let mut data = String::new();
    file.take(MAX_ANNOTATION_BYTES + 1).read_to_string(&mut data).ok()?;
    if data.len() as u64 > MAX_ANNOTATION_BYTES {
        return None;
    }
    annotation_title(&data)
}

// Annotations use protobuf text format. Fields can share a line, and nested
// messages, comments and quoted strings can themselves contain the word title.
fn annotation_title(data: &str) -> Option<String> {
    let mut input = data.as_bytes();
    let mut depth = 0usize;
    while let Some((&first, rest)) = input.split_first() {
        match first {
            b'#' => input = &rest[rest.iter().position(|&b| b == b'\n').unwrap_or(rest.len())..],
            b'"' | b'\'' => input = quoted(input)?.1,
            b'{' | b'<' | b'[' => {
                depth += 1;
                input = rest;
            },
            b'}' | b'>' | b']' => {
                depth = depth.checked_sub(1)?;
                input = rest;
            },
            ch if ch.is_ascii_alphanumeric() || ch == b'_' => {
                let end = input
                    .iter()
                    .position(|b| !b.is_ascii_alphanumeric() && *b != b'_')
                    .unwrap_or(input.len());
                let (name, tail) = input.split_at(end);
                input = tail;
                if depth == 0 && name == b"title" {
                    let value = tail.trim_ascii_start().strip_prefix(b":")?.trim_ascii_start();
                    return unescape(quoted(value)?.0);
                }
            },
            _ => input = rest,
        }
    }
    None
}

fn quoted(input: &[u8]) -> Option<(&[u8], &[u8])> {
    let (&quote, body) = input.split_first()?;
    if !matches!(quote, b'"' | b'\'') {
        return None;
    }
    let mut iter = body.iter().enumerate();
    while let Some((n, &byte)) = iter.next() {
        match byte {
            b'\\' => {
                iter.next()?;
            },
            b'\n' | b'\r' => return None,
            byte if byte == quote => return Some((&body[..n], &body[n + 1..])),
            _ => {},
        }
    }
    None
}

fn unescape(mut input: &[u8]) -> Option<String> {
    let mut output = Vec::with_capacity(input.len());
    while let Some((&byte, rest)) = input.split_first() {
        input = rest;
        if byte != b'\\' {
            output.push(byte);
            continue;
        }
        let (&escaped, rest) = input.split_first()?;
        input = rest;
        let byte = match escaped {
            b'\\' | b'"' | b'\'' | b'?' => escaped,
            b'n' => b'\n',
            b'r' => b'\r',
            b't' => b'\t',
            b'a' => 7,
            b'b' => 8,
            b'f' => 12,
            b'v' => 11,
            b'0'..=b'7' | b'x' | b'X' => {
                let octal = escaped.is_ascii_digit();
                let radix = if octal { 8 } else { 16 };
                let mut value = if octal { escaped - b'0' } else { 0 };
                let digits =
                    input.iter().take(2).map_while(|&b| char::from(b).to_digit(radix)).count();
                if !octal && digits == 0 {
                    return None;
                }
                for &digit in &input[..digits] {
                    value = value
                        .checked_mul(radix as u8)?
                        .checked_add(char::from(digit).to_digit(radix)? as u8)?;
                }
                input = &input[digits..];
                value
            },
            b'u' | b'U' => {
                let digits = if escaped == b'u' { 4 } else { 8 };
                let (hex, rest) = input.split_at_checked(digits)?;
                if !hex.iter().all(u8::is_ascii_hexdigit) {
                    return None;
                }
                let scalar = u32::from_str_radix(std::str::from_utf8(hex).ok()?, 16).ok()?;
                output
                    .extend_from_slice(char::from_u32(scalar)?.encode_utf8(&mut [0; 4]).as_bytes());
                input = rest;
                continue;
            },
            _ => return None,
        };
        output.push(byte);
    }
    String::from_utf8(output).ok().filter(|value| !value.trim().is_empty())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_top_level_title_is_used_and_protobuf_escapes_are_decoded() {
        assert_eq!(
            annotation_title(
                r#"# title: "old"
nested { title:"inner" } note:"title:\"quoted\"" title: "排查 \"启动项\"\n\344\270\255\u6587" "#
            )
            .as_deref(),
            Some("排查 \"启动项\"\n中文")
        );
        assert_eq!(annotation_title("title: 'dev\\x2flogs'").as_deref(), Some("dev/logs"));
        for invalid in [
            r#"subtitle:"other""#,
            r#"item {title:"nested"}"#,
            "title: 7",
            "title:\"unfinished",
            r#"title:"\777""#,
            r#"title:"   ""#,
        ] {
            assert_eq!(annotation_title(invalid), None, "{invalid}");
        }
    }

    #[test]
    fn only_a_bounded_regular_file_for_the_selected_session_supplies_a_title() {
        const ID: &str = "007a30ca-b594-4d30-9876-1afaacbd2360";
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path().canonicalize().unwrap();
        let dir = root.join("annotations");
        std::fs::create_dir(&dir).unwrap();
        let path = dir.join(format!("{ID}.pbtxt"));
        std::fs::write(&path, r#"title:"Original""#).unwrap();
        assert_eq!(read_title(&root, ID).as_deref(), Some("Original"));
        std::fs::write(&path, r#"title:"Renamed""#).unwrap();
        assert_eq!(read_title(&root, ID).as_deref(), Some("Renamed"));
        assert_eq!(read_title(&root, &format!("../annotations/{ID}")), None);
        assert_eq!(read_title(&root, "007a30ca-b594-4d30-9876-1afaacbd2361"), None);
        std::fs::write(
            path,
            format!("title:\"too large\"{}", " ".repeat(MAX_ANNOTATION_BYTES as usize)),
        )
        .unwrap();
        assert_eq!(read_title(&root, ID), None);
    }
}
