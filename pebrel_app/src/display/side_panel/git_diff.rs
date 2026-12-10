//! Bounded Git diff queries for the desktop VCS drawer.
//!
//! The drawer already knows whether a row belongs to the index or worktree. This
//! module keeps that identity with the command so a partially staged file cannot
//! accidentally display the other side of its diff.

use super::GitLocation;
use std::path::{Component, Path};
use std::process::{Command, Output};
use std::time::Duration;

const DIFF_TIMEOUT: Duration = Duration::from_secs(25);
const MAX_DIFF_BYTES: usize = 256 * 1024;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum GitDiffSource {
    Staged,
    Unstaged,
    Untracked,
}

impl GitDiffSource {
    pub(crate) fn label(self) -> &'static str {
        match self {
            Self::Staged => "staged",
            Self::Unstaged => "unstaged",
            Self::Untracked => "untracked",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct GitDiffSelection {
    pub(crate) location: GitLocation,
    pub(crate) path: String,
    pub(crate) source: GitDiffSource,
}

impl GitDiffSelection {
    pub(crate) fn new(
        location: GitLocation,
        path: impl Into<String>,
        source: GitDiffSource,
    ) -> Option<Self> {
        let path = path.into();
        valid_relative_path(&path).then_some(Self { location, path, source })
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum GitDiffError {
    InvalidPath,
    Command(String),
    Timeout,
    OutputTooLarge,
    InvalidUtf8,
}

impl std::fmt::Display for GitDiffError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::InvalidPath => formatter.write_str("the selected path is invalid"),
            Self::Command(error) => formatter.write_str(error),
            Self::Timeout => formatter.write_str("Git timed out while reading the diff"),
            Self::OutputTooLarge => {
                formatter.write_str("the diff is larger than the display limit")
            },
            Self::InvalidUtf8 => formatter.write_str("Git returned non-UTF-8 diff output"),
        }
    }
}

pub(crate) fn query(selection: &GitDiffSelection) -> Result<String, GitDiffError> {
    if !valid_relative_path(&selection.path) {
        return Err(GitDiffError::InvalidPath);
    }
    let mut command = command_for(&selection.location, selection);
    crate::platform::process::hidden_command(&mut command);
    let output =
        crate::display::side_panel::command_output_with_timeout(command, Some(DIFF_TIMEOUT))
            .map_err(|error| {
                if error.kind() == std::io::ErrorKind::TimedOut {
                    GitDiffError::Timeout
                } else {
                    GitDiffError::Command(error.to_string())
                }
            })?;
    validate_status(&output, selection.source)?;
    if output.stdout.len() > MAX_DIFF_BYTES {
        return Err(GitDiffError::OutputTooLarge);
    }
    String::from_utf8(output.stdout).map_err(|_| GitDiffError::InvalidUtf8)
}

fn command_for(location: &GitLocation, selection: &GitDiffSelection) -> Command {
    let mut command = match location {
        GitLocation::Local { root } => {
            let mut command = Command::new("git");
            command
                .arg("-c")
                .arg(format!("safe.directory={}", root.display()))
                .args(["--no-optional-locks", "--no-pager", "--literal-pathspecs", "-C"])
                .arg(root);
            command
        },
        GitLocation::Wsl { distro, root } => {
            let mut command = crate::shell_detect::wsl_exec_command(distro, None);
            command.args([
                "git",
                "-C",
                root,
                "--no-optional-locks",
                "--no-pager",
                "--literal-pathspecs",
            ]);
            command
        },
    };
    command.args(["diff", "--no-ext-diff", "--no-textconv", "--no-color"]);
    match selection.source {
        GitDiffSource::Staged => {
            command.arg("--cached").args(["--", &selection.path]);
        },
        GitDiffSource::Unstaged => {
            command.args(["--", &selection.path]);
        },
        GitDiffSource::Untracked => {
            command.args(["--no-index", "--", "/dev/null", &selection.path]);
        },
    }
    command
}

fn validate_status(output: &Output, source: GitDiffSource) -> Result<(), GitDiffError> {
    if output.status.success()
        || (source == GitDiffSource::Untracked && output.status.code() == Some(1))
    {
        return Ok(());
    }
    let detail = String::from_utf8_lossy(&output.stderr)
        .lines()
        .find(|line| !line.trim().is_empty())
        .unwrap_or("Git could not read the selected diff")
        .to_owned();
    Err(GitDiffError::Command(detail))
}

fn valid_relative_path(path: &str) -> bool {
    !path.is_empty()
        && !path.chars().any(char::is_control)
        && !Path::new(path).components().any(|component| {
            matches!(component, Component::Prefix(_) | Component::RootDir | Component::ParentDir)
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn args(command: &Command) -> Vec<String> {
        command.get_args().map(|arg| arg.to_string_lossy().into_owned()).collect()
    }

    #[test]
    fn staged_and_worktree_commands_keep_the_same_path_identity() {
        let location = GitLocation::Local { root: "/repo".into() };
        let staged =
            GitDiffSelection::new(location.clone(), "src/中文 name.rs", GitDiffSource::Staged)
                .unwrap();
        let unstaged =
            GitDiffSelection::new(location, "src/中文 name.rs", GitDiffSource::Unstaged).unwrap();
        let staged_args = args(&command_for(&staged.location, &staged));
        let unstaged_args = args(&command_for(&unstaged.location, &unstaged));
        assert!(staged_args.iter().any(|arg| arg == "--cached"));
        assert!(!unstaged_args.iter().any(|arg| arg == "--cached"));
        assert_eq!(staged_args.last().unwrap(), "src/中文 name.rs");
        assert_eq!(unstaged_args.last().unwrap(), "src/中文 name.rs");
    }

    #[test]
    fn untracked_commands_use_no_index_and_dev_null() {
        let selection = GitDiffSelection::new(
            GitLocation::Local { root: "/repo".into() },
            "new file.txt",
            GitDiffSource::Untracked,
        )
        .unwrap();
        let command_args = args(&command_for(&selection.location, &selection));
        let no_index = command_args.iter().position(|arg| arg == "--no-index").unwrap();
        assert_eq!(command_args[no_index + 2], "/dev/null");
        assert_eq!(command_args.last().unwrap(), "new file.txt");
        assert!(status_code_is_acceptable(false, Some(1), GitDiffSource::Untracked));
        assert!(!status_code_is_acceptable(false, Some(1), GitDiffSource::Unstaged));
    }

    #[test]
    fn invalid_paths_cannot_escape_the_repository() {
        let location = GitLocation::Local { root: "/repo".into() };
        for path in ["", "../outside", "/absolute", "src/../outside", "bad\nname"] {
            assert!(
                GitDiffSelection::new(location.clone(), path, GitDiffSource::Unstaged).is_none(),
                "{path:?}"
            );
        }
        assert!(
            GitDiffSelection::new(location, "src/normal file.rs", GitDiffSource::Unstaged)
                .is_some()
        );
    }

    fn status_code_is_acceptable(success: bool, code: Option<i32>, source: GitDiffSource) -> bool {
        success || (source == GitDiffSource::Untracked && code == Some(1))
    }
}
