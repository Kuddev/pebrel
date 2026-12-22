//! Completion uses an already authenticated connection and its own bounded channel.

use super::*;
use russh::ChannelMsg;

#[derive(Clone)]
pub(crate) struct Connection {
    session: SharedSession,
    id: u64,
    owner: Option<PaneConnection>,
}

impl Connection {
    pub(crate) fn from_pane(pane: &PaneConnection) -> Option<Self> {
        let session = pane.completion_session()?;
        Some(Self { session, id: pane.generation(), owner: Some(pane.clone()) })
    }

    pub(crate) fn key(&self) -> (&'static str, u64) {
        // Pane and pool generations have independent counters.
        (if self.owner.is_some() { "pane" } else { "pool" }, self.id)
    }
}

pub(crate) async fn capture(destination: &str) -> Result<Connection, SessionError> {
    let pool = connection_pool().lock().await;
    let mut matches = pool
        .values()
        .filter(|entry| entry.destination == destination && !entry.session.is_closed());
    let entry = matches.next().ok_or("completion_connection_unavailable")?;
    if matches.next().is_some() {
        return Err("completion_connection_ambiguous".into());
    }
    Ok(Connection { session: entry.session.clone(), id: entry.id, owner: None })
}

#[cfg(test)]
pub(crate) async fn prepare_owned_fixture(
    destination: &str,
    key: &std::path::Path,
    known_hosts: &std::path::Path,
) -> Result<(), SessionError> {
    let parsed = SshDestination::resolve(destination)?;
    if parsed.host != "127.0.0.1" {
        return Err("completion fixture must use the owned loopback server".into());
    }
    let path = crate::display::nebula_data_dir().join("ssh_profiles.json");
    let mut profiles = crate::ssh_profiles::SshProfiles::load(&path)?;
    let mut profile = profiles.for_destination(destination);
    profile.auth = crate::ssh_profiles::SshAuthMode::PublicKey;
    profile.private_keys = vec![key.to_owned()];
    profiles.upsert(profile.clone());
    profiles.save(&path)?;
    let route = route::ResolvedRoute {
        destination: parsed,
        profile,
        transport: route::RouteTransport::Direct,
        known_hosts_path: Some(known_hosts.to_owned()),
    };
    authenticated_route(&route, None::<&NoopSshEventHost>, false, false).await?;
    Ok(())
}

#[cfg(test)]
pub(crate) async fn read(
    destination: &str,
    command: &str,
    script: &[u8],
    budget: Duration,
    limit: usize,
    cancelled: &dyn Fn() -> bool,
) -> Result<Vec<u8>, SessionError> {
    let connection = capture(destination).await?;
    read_connection(&connection, command, script, budget, limit, cancelled).await
}

pub(crate) async fn read_connection(
    connection: &Connection,
    command: &str,
    script: &[u8],
    budget: Duration,
    limit: usize,
    cancelled: &dyn Fn() -> bool,
) -> Result<Vec<u8>, SessionError> {
    let query = async {
        if cancelled() {
            return Err("completion_cancelled".into());
        }
        let channel = connection.session.channel_open_session().await?;
        let mut channel = lifecycle::own_channel(channel);
        channel.exec(true, command).await?;
        let mut submitted = script.is_empty();
        let mut output = Vec::new();
        let mut status = None;
        let mut eof = false;
        let mut poll = tokio::time::interval(Duration::from_millis(20));
        loop {
            let message = tokio::select! {
                message = channel.wait() => message,
                _ = poll.tick() => {
                    if cancelled() { return Err("completion_cancelled".into()); }
                    continue;
                }
            };
            match message {
                Some(ChannelMsg::Success) if !submitted => {
                    channel.data_bytes(script.to_vec()).await?;
                    channel.eof().await?;
                    submitted = true;
                },
                Some(ChannelMsg::Data { data }) => {
                    if output.len().saturating_add(data.len()) > limit {
                        return Err("completion_output_limit".into());
                    }
                    output.extend_from_slice(&data);
                },
                Some(ChannelMsg::ExitStatus { exit_status }) => {
                    status = Some(exit_status);
                    if eof {
                        break;
                    }
                },
                Some(ChannelMsg::Failure) => return Err("completion_exec_rejected".into()),
                Some(ChannelMsg::Eof) => {
                    eof = true;
                    if status.is_some() {
                        break;
                    }
                },
                Some(ChannelMsg::Close) | None => break,
                _ => {},
            }
        }
        channel.finish().await?;
        if status != Some(0) || cancelled() {
            return Err("completion_exec_failed".into());
        }
        Ok(output)
    };
    run_query(connection.owner.as_ref(), budget, query).await
}

async fn run_query(
    owner: Option<&PaneConnection>,
    budget: Duration,
    query: impl Future<Output = Result<Vec<u8>, SessionError>>,
) -> Result<Vec<u8>, SessionError> {
    let query = tokio::time::timeout(budget, query);
    let result = if let Some(owner) = owner {
        // Revoke the whole operation, including channel open, exec and stdin submission.
        tokio::select! {
            biased;
            _ = owner.closed() => return Err("completion_cancelled".into()),
            result = query => result,
        }
    } else {
        query.await
    };
    result.map_err(|_| "completion_query_timeout")?
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn metadata_queries_follow_the_pane_lifetime_without_affecting_pool_queries() {
        let (owner, pane) = PaneConnection::detached_for_test();
        let (_other, replacement) = PaneConnection::detached_for_test();
        assert_eq!(pane.generation(), pane.clone().generation());
        assert_ne!(pane.generation(), replacement.generation());
        let runtime = tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap();
        runtime.block_on(async {
            let budget = Duration::from_secs(1);
            let probe = || async { Ok(vec![42]) };
            assert_eq!(run_query(Some(&pane), budget, probe()).await.unwrap(), [42]);
            let pending = async {
                drop(owner);
                std::future::pending().await
            };
            let error = run_query(Some(&pane), budget, pending).await.unwrap_err();
            assert_eq!(error.to_string(), "completion_cancelled");
            let never_start = async { panic!("closed pane started a query") };
            assert!(run_query(Some(&pane), budget, never_start).await.is_err());
            assert_eq!(run_query(Some(&replacement), budget, probe()).await.unwrap(), [42]);
            assert_eq!(run_query(None, budget, probe()).await.unwrap(), [42]);
        });
    }
}
