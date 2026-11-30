//! Background Git ignore annotations for an owned directory snapshot.

use std::collections::HashSet;
use std::path::{Path, PathBuf};

use super::{FileRow, SidePanel, git_repository_root};

impl SidePanel {
    /// Annotate the already-sorted snapshot in one `git check-ignore` call. This
    /// runs after flattening, so ignore state can never change row order.
    /// Returns whether a git process was actually consulted.
    pub(super) fn mark_ignored(root: &Path, rows: &mut [FileRow]) -> bool {
        let paths = rows.iter().filter(|row| !row.is_parent).map(|row| row.path.as_path());
        let Some(ignored) = Self::ignored_paths(root, paths) else { return false };
        for row in rows {
            row.ignored = ignored.contains(&row.path);
        }
        true
    }

    /// Absolute paths among `paths` that `git check-ignore` reports as ignored.
    /// `None` when there is nothing to ask — no candidates, or no `.git` in
    /// `root`'s ancestors, in which case spawning git can only fail.
    pub(super) fn ignored_paths<'a>(
        root: &Path,
        paths: impl IntoIterator<Item = &'a Path>,
    ) -> Option<HashSet<PathBuf>> {
        use std::io::Write;
        use std::process::{Command, Stdio};

        // 普通目录（不在仓库里）是文件树最常见的形态，不能为一次注定失败的
        // 查询起子进程。先解析符号链接，否则通过仓库子目录符号链接打开时，
        // 词法祖先链里看不到真实仓库的 `.git`。
        let repository_root = root.canonicalize().ok().and_then(|root| git_repository_root(&root));
        if repository_root.is_none() {
            return None;
        }
        let candidates: Vec<(PathBuf, String)> = paths
            .into_iter()
            .filter_map(|path| {
                let relative = path.strip_prefix(root).ok()?;
                Some((path.to_owned(), relative.to_string_lossy().replace('\\', "/")))
            })
            .collect();
        if candidates.is_empty() {
            return None;
        }

        let mut command = Command::new("git");
        command
            .args(["--no-optional-locks", "check-ignore", "-z", "--stdin"])
            .current_dir(root)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null());
        crate::platform::process::hidden_command(&mut command);
        let Ok(mut child) = command.spawn() else { return None };
        let Some(mut stdin) = child.stdin.take() else { return None };
        for (_, relative) in &candidates {
            if stdin.write_all(relative.as_bytes()).is_err() || stdin.write_all(&[0]).is_err() {
                return None;
            }
        }
        drop(stdin);
        let Ok(output) = child.wait_with_output() else { return None };
        if !output.status.success() && output.status.code() != Some(1) {
            return None;
        }
        let ignored: HashSet<String> = output
            .stdout
            .split(|byte| *byte == 0)
            .filter(|path| !path.is_empty())
            .map(|path| String::from_utf8_lossy(path).replace('\\', "/"))
            .collect();
        Some(
            candidates
                .into_iter()
                .filter(|(_, relative)| ignored.contains(relative))
                .map(|(path, _)| path)
                .collect(),
        )
    }
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;

    #[test]
    fn symlinked_repository_subdirectory_uses_its_real_ignore_rules() {
        let fixture = tempfile::tempdir().unwrap();
        let repository = fixture.path().join("repository");
        let nested = repository.join("nested");
        std::fs::create_dir_all(&nested).unwrap();
        assert!(
            std::process::Command::new("git")
                .args(["init", "-q"])
                .arg(&repository)
                .status()
                .unwrap()
                .success()
        );
        std::fs::write(repository.join(".gitignore"), b"*.generated\n").unwrap();
        std::fs::write(nested.join("build.generated"), b"generated").unwrap();
        std::fs::write(nested.join("source.rs"), b"source").unwrap();
        let alias = fixture.path().join("alias");
        std::os::unix::fs::symlink(&nested, &alias).unwrap();
        let ignored = alias.join("build.generated");
        let visible = alias.join("source.rs");
        assert_eq!(
            SidePanel::ignored_paths(&alias, [ignored.as_path(), visible.as_path()]),
            Some(HashSet::from([ignored])),
        );
        let plain = fixture.path().join("plain");
        std::fs::create_dir(&plain).unwrap();
        let unrelated = plain.join("build.generated");
        std::fs::write(&unrelated, b"plain").unwrap();
        assert_eq!(SidePanel::ignored_paths(&plain, [unrelated.as_path()]), None);
        let missing = fixture.path().join("missing");
        assert_eq!(SidePanel::ignored_paths(&missing, [visible.as_path()]), None);
    }
}
