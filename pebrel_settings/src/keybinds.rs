//! Key binding text parsing and persistence.

use std::path::Path;

use crate::{settings_path, update_settings_file};

/// [`keybind_pairs`] 的纯文本解析，单测锁定。
pub fn keybind_pairs_from_text(text: &str) -> Vec<(String, String)> {
    let mut pairs = Vec::new();
    for line in text.lines() {
        let Some((key, value)) = line.split_once('=') else { continue };
        if !key.trim().eq_ignore_ascii_case("keybind") {
            continue;
        }
        let Some((combo, action)) = value.split_once(':') else { continue };
        let (combo, action) = (combo.trim(), action.trim());
        if combo.is_empty() || action.is_empty() {
            continue;
        }
        pairs.push((combo.to_owned(), action.to_owned()));
    }
    pairs
}

/// 整表替换全部 `keybind=` 行（删除旧行、按给定顺序追加到尾部），其余行
/// 原样保留（注释、未知键、行序）。键位编辑器的提交路径——逐行增删的
/// 语义由调用方（keymap.rs）先算好整表再落盘。
pub fn persist_keybinds(pairs: &[(String, String)]) -> std::io::Result<()> {
    persist_keybinds_at(&settings_path(), pairs)
}

fn persist_keybinds_at(path: &Path, pairs: &[(String, String)]) -> std::io::Result<()> {
    update_settings_file(path, |text| apply_keybinds(text, pairs))
}

/// [`persist_keybinds`] 的纯文本变换，单测锁定。
pub fn apply_keybinds(text: &str, pairs: &[(String, String)]) -> String {
    let mut out = String::with_capacity(text.len() + 64);
    for line in text.lines() {
        let is_keybind =
            line.split_once('=').is_some_and(|(key, _)| key.trim().eq_ignore_ascii_case("keybind"));
        if !is_keybind {
            out.push_str(line);
            out.push('\n');
        }
    }
    for (combo, action) in pairs {
        out.push_str("keybind=");
        out.push_str(combo);
        out.push(':');
        out.push_str(action);
        out.push('\n');
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keybind_save_creates_missing_files_but_never_replaces_unreadable_preferences() {
        use std::fs;
        use std::time::{SystemTime, UNIX_EPOCH};

        let stamp = SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_nanos();
        let root = std::env::temp_dir().join(format!("pebrel-keys-{}-{stamp}", std::process::id()));
        let path = root.join("pebrel_settings.txt");
        let pairs = [("ctrl+x".to_owned(), "Copy".to_owned())];
        persist_keybinds_at(&path, &pairs).unwrap();
        assert_eq!(fs::read_to_string(&path).unwrap(), "keybind=ctrl+x:Copy\n");

        let invalid = b"other=keep\n\xff\xfe\n";
        fs::write(&path, invalid).unwrap();
        let error = persist_keybinds_at(&path, &pairs).unwrap_err();
        assert_eq!(error.kind(), std::io::ErrorKind::InvalidData);
        assert_eq!(fs::read(&path).unwrap(), invalid);
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn keybind_pairs_parse_and_rewrite() {
        let text = "theme=Nebula\nkeybind=ctrl+x:Copy\n# comment\nkeybind=alt+f1:SplitRight\n";
        assert_eq!(
            keybind_pairs_from_text(text),
            vec![
                ("ctrl+x".to_owned(), "Copy".to_owned()),
                ("alt+f1".to_owned(), "SplitRight".to_owned()),
            ]
        );
        let rewritten = apply_keybinds(text, &[("ctrl+y".to_owned(), "Paste".to_owned())]);
        assert_eq!(rewritten, "theme=Nebula\n# comment\nkeybind=ctrl+y:Paste\n");
    }
}
