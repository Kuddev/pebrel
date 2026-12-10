use super::{
    SftpBrowseMode, SftpBrowseSession, SftpClientError, SftpEntry, SftpSession, StatusCode, lock,
    normalize_remote_path, read_remote_dir, validate_name,
};
use std::sync::Arc;
#[cfg(test)]
use std::sync::Mutex;

impl SftpBrowseSession {
    #[cfg(test)]
    pub(crate) fn from_test_sessions(
        destination: String,
        sessions: impl IntoIterator<Item = SftpSession>,
    ) -> Self {
        let mut sessions: std::collections::VecDeque<_> = sessions.into_iter().collect();
        Self {
            destination: Arc::from(destination),
            session: Arc::new(tokio::sync::Mutex::new(sessions.pop_front())),
            test_sessions: Some(Arc::new(Mutex::new(sessions))),
        }
    }

    pub(crate) fn new(destination: impl Into<String>) -> Self {
        Self {
            destination: Arc::from(destination.into()),
            session: Arc::new(tokio::sync::Mutex::new(None)),
            #[cfg(test)]
            test_sessions: None,
        }
    }

    pub(crate) fn destination(&self) -> &str {
        &self.destination
    }

    /// List an absolute browser path on the existing subsystem. Browser paths
    /// already come from an absolute cwd, a returned entry, or normalized `..`;
    /// calling `canonicalize` before every `readdir` adds a full network RTT
    /// without changing the result.
    pub(crate) async fn list_dir(
        &self,
        path: &str,
        mode: SftpBrowseMode,
    ) -> Result<(String, Vec<SftpEntry>), String> {
        let mut path = normalize_remote_path("/", path);
        let mut slot = self.session.lock().await;
        loop {
            let cached = slot.is_some();
            // read_dir may leave a handle open if it fails or is cancelled.
            // Each failed attempt retires its subsystem, including during recovery.
            let session = match slot.take() {
                Some(session) => session,
                None => self.open_session().await?,
            };
            match read_remote_dir(&session, &path).await {
                Ok(entries) => {
                    *slot = Some(session);
                    return Ok((path, entries));
                },
                Err(error) if cached && stale_browse_session(&error) => continue,
                Err(SftpClientError::Status(status))
                    if status.status_code == StatusCode::NoSuchFile
                        && mode == SftpBrowseMode::RecoverMissing
                        && path != "/" =>
                {
                    path = normalize_remote_path(&path, "..");
                },
                Err(error) => return Err(format!("无法读取目录 {path}：{error}")),
            }
        }
    }

    /// Rename one entry on the browsing session and return a fresh listing of
    /// the same directory. The destination check happens immediately before
    /// the server rename so the normal UI path never asks a server to replace
    /// an existing sibling.
    pub(crate) async fn rename_in_dir(
        &self,
        directory: &str,
        old_path: &str,
        new_name: &str,
    ) -> Result<Vec<SftpEntry>, String> {
        let new_name = validate_name(new_name).map_err(str::to_owned)?.to_owned();
        let directory = normalize_remote_path("/", directory);
        let new_path = normalize_remote_path(&directory, &new_name);
        let mut slot = self.session.lock().await;
        let session = match slot.take() {
            Some(session) => session,
            None => self.open_session().await?,
        };
        match rename_and_list(&session, &directory, old_path, &new_path, &new_name).await {
            Ok(entries) => {
                *slot = Some(session);
                Ok(entries)
            },
            Err(RenameFailure::Sftp(error)) if stale_browse_session(&error) => {
                // rename may already have reached the server before the
                // refresh read lost the session. Retrying the whole mutation
                // on a new session could apply it twice or report a false
                // conflict, so make the caller refresh explicitly instead.
                Err(format!("无法确认远端重命名结果：{error}"))
            },
            Err(error) => {
                *slot = Some(session);
                Err(format!("无法重命名远端项目：{error}"))
            },
        }
    }

    pub(super) async fn open_session(&self) -> Result<SftpSession, String> {
        #[cfg(test)]
        if let Some(sessions) = &self.test_sessions {
            return lock(sessions).pop_front().ok_or_else(|| "No test SFTP session left".into());
        }
        crate::ssh_session::open_sftp(&self.destination)
            .await
            .map_err(|error| format!("无法连接 {}：{error}", self.destination))
    }
}

enum RenameFailure {
    Exists(String),
    Sftp(SftpClientError),
}

impl std::fmt::Display for RenameFailure {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Exists(name) => write!(f, "远端目录中已存在名称“{name}”"),
            Self::Sftp(error) => write!(f, "{error}"),
        }
    }
}

impl From<SftpClientError> for RenameFailure {
    fn from(error: SftpClientError) -> Self {
        Self::Sftp(error)
    }
}

async fn rename_and_list(
    session: &SftpSession,
    directory: &str,
    old_path: &str,
    new_path: &str,
    new_name: &str,
) -> Result<Vec<SftpEntry>, RenameFailure> {
    let entries = read_remote_dir(session, directory).await?;
    if entries.iter().any(|entry| entry.name == new_name && entry.path != old_path) {
        return Err(RenameFailure::Exists(new_name.to_owned()));
    }
    session.rename(old_path.to_owned(), new_path.to_owned()).await?;
    Ok(read_remote_dir(session, directory).await?)
}

fn stale_browse_session(error: &SftpClientError) -> bool {
    match error {
        SftpClientError::IO(_) | SftpClientError::Timeout => true,
        SftpClientError::Status(status) => {
            matches!(status.status_code, StatusCode::NoConnection | StatusCode::ConnectionLost)
        },
        SftpClientError::UnexpectedBehavior(message) => {
            matches!(message.as_str(), "session closed" | "sender dropped")
                || message.starts_with("SendError:")
        },
        _ => false,
    }
}
