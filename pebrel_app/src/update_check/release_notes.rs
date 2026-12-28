//! First-start release notes use the built artifact's changelog and a per-profile receipt.
use std::io;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

const CHANGELOG: &str = include_str!("../../../CHANGELOG.md");

#[derive(Default, Serialize, Deserialize)]
struct Seen {
    version: String,
}

pub(crate) struct Pending {
    pub path: PathBuf,
    state: PathBuf,
    version: String,
    _lock: crate::atomic_file::LifetimeFileLock,
}

impl Pending {
    /// Only acknowledge after the workspace has accepted the document tab.
    pub fn acknowledge(self) -> io::Result<()> {
        write_seen(&self.state, &self.version)
    }
}

pub(crate) fn prepare(updated: bool) -> io::Result<Option<Pending>> {
    prepare_in(&pebrel_settings::settings_dir(), env!("CARGO_PKG_VERSION"), updated, CHANGELOG)
}

fn prepare_in(
    root: &Path,
    version: &str,
    updated: bool,
    changelog: &str,
) -> io::Result<Option<Pending>> {
    let state = root.join("release-notes-state.json");
    let Some(lock) = crate::atomic_file::try_lifetime_lock(&state)? else { return Ok(None) };
    let previous = match std::fs::read(&state) {
        Ok(bytes) => Some(serde_json::from_slice::<Seen>(&bytes).map_err(io::Error::other)?),
        Err(error) if error.kind() == io::ErrorKind::NotFound => None,
        Err(error) => return Err(error),
    };
    let newer = previous.as_ref().is_some_and(|seen| super::is_newer(version, &seen.version));
    if !newer && !(updated && previous.is_none()) {
        // 首次安装只记录基线；降级不能覆盖已读的新版本，避免来回切换重复打开。
        if previous.is_none() {
            write_seen(&state, version)?;
        }
        return Ok(None);
    }
    let content = version_section(changelog, version).ok_or_else(|| {
        io::Error::new(io::ErrorKind::NotFound, "current release notes are missing")
    })?;
    let path = root.join("release-notes").join(format!("v{version}.md"));
    crate::atomic_file::write(&path, content.as_bytes())?;
    Ok(Some(Pending { path, state, version: version.into(), _lock: lock }))
}

fn write_seen(path: &Path, version: &str) -> io::Result<()> {
    let data = serde_json::to_vec(&Seen { version: version.into() }).map_err(io::Error::other)?;
    crate::atomic_file::write(path, &data)
}

pub(crate) fn current_version_section() -> Option<String> {
    version_section(CHANGELOG, env!("CARGO_PKG_VERSION"))
}

fn version_section(changelog: &str, version: &str) -> Option<String> {
    use pulldown_cmark::{Event, HeadingLevel, Parser, Tag};

    // The startup document and window.capture must agree on the exact release.
    // Delimiters inside a longer fence, examples in HTML and nested headings
    // are not section boundaries. Slice the original source, not rendered text.
    let mut depth = 0usize;
    let mut start = None;
    let mut end = changelog.len();
    for (event, range) in Parser::new(changelog).into_offset_iter() {
        match event {
            Event::Start(tag) => {
                if depth == 0 && matches!(tag, Tag::Heading { level: HeadingLevel::H2, .. }) {
                    let mut words = changelog[range.clone()].split_whitespace();
                    if words.next() == Some("##") {
                        if start.is_some() {
                            end = range.start;
                            break;
                        }
                        if words.next().is_some_and(|v| v.trim_start_matches('v') == version) {
                            start = Some(range.start);
                        }
                    }
                }
                depth += 1;
            },
            Event::End(_) => depth -= 1,
            _ => {},
        }
    }
    let mut output = String::new();
    for line in changelog[start?..end].lines() {
        output.push_str(line);
        output.push('\n');
    }
    Some(output)
}

#[cfg(test)]
mod tests {
    use super::*;
    const LOG: &str =
        "# Changelog\n## Unreleased\nfuture\n## 2.0.0 - today\nEnglish\n中文\n\n## 1.0.0\nold\n";

    #[test]
    fn packaged_release_notes_include_both_languages_for_the_running_version() {
        let root = tempfile::tempdir().unwrap();
        let version = env!("CARGO_PKG_VERSION");
        let pending = prepare_in(root.path(), version, true, CHANGELOG).unwrap().unwrap();
        let content = std::fs::read_to_string(&pending.path).unwrap();
        assert!(content.starts_with(&format!("## {version}")));
        assert!(content.contains("### English\n"));
        assert!(content.contains("### 中文\n") || content.contains("### 简体中文\n"));
        assert_eq!(content.lines().filter(|line| line.starts_with("## ")).count(), 1);
    }

    #[test]
    fn release_boundaries_use_real_headings_not_embedded_examples() {
        for (open, inside, close) in [
            ("````markdown", "```", "````"),
            ("~~~text", "```", "~~~"),
            ("  ```text", "plain text", "  ```"),
            ("<!--", "example", "-->"),
        ] {
            let examples = format!("{open}\n{inside}\n## 7.8.9\n### English\n- Example\n{close}\n");
            let section = format!(
                "## v9.8.7 - today\n{examples}\n### English\n- Fixed launch.\n\n### 中文\n- 修复启动。\n"
            );
            let input = format!("# Changes\n\n{section}## 1.0.0\nold");
            assert_eq!(version_section(&input, "9.8.7").as_deref(), Some(section.as_str()));
            assert!(version_section(&input, "7.8.9").is_none());
            assert_eq!(version_section(&input, "1.0.0").as_deref(), Some("## 1.0.0\nold\n"));
        }
    }

    #[test]
    fn only_root_headings_split_release_entries_and_keep_existing_newline_policy() {
        let section = "## 1.0.2\n\n> ## 1.0.1\n\n- Notes\n  ## 1.0.1\n\n### 中文\n- 示例\n";
        let log = format!("##\n\n{section}## 1.0.0\nprevious\n").replace('\n', "\r\n");
        assert_eq!(version_section(&log, "1.0.2").as_deref(), Some(section));
        assert!(version_section(&log, "1.0.1").is_none());
    }

    #[test]
    fn release_notes_open_once_after_upgrade_and_retry_unaccepted_tabs() {
        let root = tempfile::tempdir().unwrap();
        assert!(prepare_in(root.path(), "1.0.0", false, LOG).unwrap().is_none());
        let pending = prepare_in(root.path(), "2.0.0", false, LOG).unwrap().unwrap();
        let text = std::fs::read_to_string(&pending.path).unwrap();
        assert!(text.contains("中文"));
        assert!(!text.contains("old") && !text.contains("future"));
        assert!(
            prepare_in(root.path(), "2.0.0", false, LOG).unwrap().is_none(),
            "another process cannot open a duplicate"
        );
        drop(pending);
        prepare_in(root.path(), "2.0.0", false, LOG).unwrap().unwrap().acknowledge().unwrap();
        assert!(prepare_in(root.path(), "2.0.0", true, LOG).unwrap().is_none());
        assert!(prepare_in(root.path(), "1.0.0", false, LOG).unwrap().is_none());
        assert!(prepare_in(root.path(), "1.0.0", true, LOG).unwrap().is_none());
        assert!(prepare_in(root.path(), "2.0.0", false, LOG).unwrap().is_none());
    }

    #[test]
    fn release_notes_support_first_update_and_do_not_acknowledge_missing_content() {
        let root = tempfile::tempdir().unwrap();
        assert!(prepare_in(root.path(), "2.0.0", true, "## 1.0.0\nold").is_err());
        assert!(!root.path().join("release-notes-state.json").exists());
        prepare_in(root.path(), "2.0.0", true, LOG).unwrap().unwrap().acknowledge().unwrap();
        assert!(prepare_in(root.path(), "2.0.0", true, LOG).unwrap().is_none());
        assert!(
            version_section("## 2.0.0\n```\n## source\n```\nbody\n## 1.0.0\nold", "2.0.0")
                .unwrap()
                .contains("body")
        );
    }
}
