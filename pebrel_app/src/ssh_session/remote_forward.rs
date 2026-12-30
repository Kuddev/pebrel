//! TCP `RemoteForward` (`ssh_config`) support for built-in russh sessions.
//!
//! Parses `[bind_address:]port host:hostport` rules from `ssh -G` or the fallback
//! `ssh_config` parser, requests server-side `tcpip-forward` listeners after
//! authentication, and bridges incoming `forwarded-tcpip` channels to the local
//! target without blocking the SSH event loop.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use log::{info, warn};
use tokio::net::TcpStream;

use super::{ClientSession, SessionError, SharedSession, SshDestination, lifecycle};

mod ownership;
use ownership::{Registry, Reservation};

pub(super) const MAX_CONNECTIONS: usize = 64;

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub(crate) struct RemoteForwardSpec {
    /// RFC 4254 address sent in `tcpip-forward` (`""` for wildcard `*`, `"127.0.0.1"` by default).
    pub bind_address: String,
    pub bind_port: u16,
    pub target_host: String,
    pub target_port: u16,
}

#[derive(Debug, Default)]
pub(super) struct RemoteForwardTable {
    /// Keyed by `(normalized_bind_address, bound_port)` -> `(target_host, target_port)`.
    routes: Mutex<HashMap<(String, u16), (String, u16)>>,
}

impl RemoteForwardTable {
    pub(super) fn register(
        &self,
        bind_address: String,
        bound_port: u16,
        target_host: String,
        target_port: u16,
    ) {
        let mut routes = self.routes.lock().unwrap_or_else(|e| e.into_inner());
        routes.insert((normalize_bind_key(&bind_address), bound_port), (target_host, target_port));
    }

    pub(super) fn unregister(&self, bind_address: &str, bound_port: u16) {
        let mut routes = self.routes.lock().unwrap_or_else(|e| e.into_inner());
        routes.remove(&(normalize_bind_key(bind_address), bound_port));
    }

    pub(super) fn lookup(
        &self,
        connected_address: &str,
        connected_port: u16,
    ) -> Option<(String, u16)> {
        let routes = self.routes.lock().unwrap_or_else(|e| e.into_inner());
        let key = normalize_bind_key(connected_address);
        let loopback = matches!(key.as_str(), "127.0.0.1" | "::1");
        routes
            .get(&(key, connected_port))
            .or_else(|| routes.get(&(String::new(), connected_port)))
            .or_else(|| {
                // Servers commonly report `127.0.0.1` or `::1` for `localhost` binds.
                loopback
                    .then(|| {
                        routes
                            .get(&("127.0.0.1".to_owned(), connected_port))
                            .or_else(|| routes.get(&("::1".to_owned(), connected_port)))
                    })
                    .flatten()
            })
            .cloned()
    }

    pub(super) fn clear(&self) {
        self.routes.lock().unwrap_or_else(|e| e.into_inner()).clear();
    }
}

fn normalize_bind_key(address: &str) -> String {
    let trimmed = address.trim().trim_start_matches('[').trim_end_matches(']');
    if trimmed.is_empty() || trimmed == "*" || trimmed == "0.0.0.0" || trimmed == "::" {
        String::new()
    } else if trimmed.eq_ignore_ascii_case("localhost") {
        "127.0.0.1".to_owned()
    } else {
        trimmed.to_ascii_lowercase()
    }
}

/// Parse `RemoteForward [bind_address:]port host:hostport` from `ssh -G`.
/// Keep the exact two-field requirement; other lines are not TCP forwards.
pub(super) fn push_resolved(list: &mut Vec<RemoteForwardSpec>, value: &str) {
    let mut fields = value.split_ascii_whitespace();
    if let (Some(bind_spec), Some(target_spec), None) =
        (fields.next(), fields.next(), fields.next())
        && let Some(spec) = parse_remote_forward_tokens(bind_spec, target_spec)
        && !list.contains(&spec)
    {
        list.push(spec);
    }
}

pub(super) fn parse_remote_forward_tokens(
    bind_spec: &str,
    target_spec: &str,
) -> Option<RemoteForwardSpec> {
    if bind_spec.contains('/') || target_spec.contains('/') {
        return None;
    }
    let (bind_address, bind_port) = parse_bind_spec(bind_spec)?;
    let (target_host, target_port) = parse_target_spec(target_spec)?;
    Some(RemoteForwardSpec { bind_address, bind_port, target_host, target_port })
}

fn parse_bind_spec(spec: &str) -> Option<(String, u16)> {
    let spec = spec.trim();
    if spec.is_empty() {
        return None;
    }
    if let Ok(port) = spec.parse::<u16>() {
        return Some(("127.0.0.1".to_owned(), port));
    }
    let (raw_addr, raw_port) = split_host_port(spec)?;
    let port = raw_port.parse::<u16>().ok()?;
    let bind_address = match raw_addr {
        "" | "*" => String::new(),
        other => other.to_owned(),
    };
    Some((bind_address, port))
}

fn parse_target_spec(spec: &str) -> Option<(String, u16)> {
    let (host, raw_port) = split_host_port(spec.trim())?;
    let port = raw_port.parse::<u16>().ok().filter(|p| *p != 0)?;
    if host.is_empty() {
        return None;
    }
    Some((host.to_owned(), port))
}

fn split_host_port(spec: &str) -> Option<(&str, &str)> {
    if let Some(rest) = spec.strip_prefix('[') {
        let (host, suffix) = rest.split_once(']')?;
        let port = suffix.strip_prefix(':')?;
        return Some((host, port));
    }
    spec.rsplit_once(':')
}

/// A private transport reference for the listener only. In particular, neither the
/// shell channel nor the shell's agent grant is retained by other panes.
pub(super) struct Listener {
    session: SharedSession,
    jumps: Vec<SharedSession>,
    table: Arc<RemoteForwardTable>,
    address: String,
    port: u16,
    reservation: Option<Arc<Reservation<Self>>>,
}

impl Drop for Listener {
    fn drop(&mut self) {
        let address = std::mem::take(&mut self.address);
        let cleanup = cancel(self.session.clone(), &self.table, address, self.port);
        if self.session.is_closed() {
            return;
        }
        // Transport shutdown may also drop the last reference outside its runtime.
        let Ok(runtime) = tokio::runtime::Handle::try_current() else { return };
        let jumps = std::mem::take(&mut self.jumps);
        let reservation = self.reservation.take();
        runtime.spawn(async move {
            // Keep the slot reserved until the bounded cancellation completes, even
            // when the same route is reopened immediately after closing its last pane.
            let _keep_alive = (reservation, jumps);
            if let Err(error) = cleanup.await {
                warn!("SSH RemoteForward cancellation failed: {error}");
            }
        });
    }
}

pub(super) async fn acquire_dedicated(
    route: &str,
    destination: &SshDestination,
    session: &SharedSession,
    jumps: &[SharedSession],
    table: &Arc<RemoteForwardTable>,
) -> Vec<Arc<Listener>> {
    static LISTENERS: Registry<Listener> = Registry::new();
    LISTENERS
        .acquire(
            route,
            destination,
            |owner| owner.session.is_closed(),
            |spec, reservation| {
                let session = session.clone();
                let jumps = jumps.to_vec();
                let table = table.clone();
                async move {
                    // Collect a bounded reply even if startup is cancelled, so an
                    // accepted listener (including an allocated port) is released.
                    tokio::spawn(async move {
                        let (address, port) = activate(&session, &table, &[spec]).await.pop()?;
                        Some(Listener { session, jumps, table, address, port, reservation })
                    })
                    .await
                    .ok()?
                }
            },
        )
        .await
}

/// Request all configured `RemoteForward` listeners on an authenticated session.
/// Server rejections are logged without aborting the interactive shell
/// (matching OpenSSH's default `ExitOnForwardFailure=no`).
pub(super) async fn activate(
    session: &ClientSession,
    table: &RemoteForwardTable,
    specs: &[RemoteForwardSpec],
) -> Vec<(String, u16)> {
    let mut active = Vec::new();
    for spec in specs {
        // Pre-register before awaiting so an immediate incoming connection after
        // the server accepts `tcpip-forward` never races the route table.
        if spec.bind_port != 0 {
            table.register(
                spec.bind_address.clone(),
                spec.bind_port,
                spec.target_host.clone(),
                spec.target_port,
            );
        }
        match lifecycle::network(
            "remote port forward",
            session.tcpip_forward(spec.bind_address.clone(), u32::from(spec.bind_port)),
        )
        .await
        {
            Ok(allocated_port) => {
                let bound_port = u16::try_from(allocated_port)
                    .ok()
                    .filter(|port| *port != 0)
                    .unwrap_or(spec.bind_port);
                if bound_port == 0 {
                    warn!(
                        "SSH RemoteForward {}:0 -> {}:{} returned no allocated port",
                        if spec.bind_address.is_empty() { "*" } else { &spec.bind_address },
                        spec.target_host,
                        spec.target_port,
                    );
                    continue;
                }
                if bound_port != spec.bind_port {
                    table.register(
                        spec.bind_address.clone(),
                        bound_port,
                        spec.target_host.clone(),
                        spec.target_port,
                    );
                }
                info!(
                    "SSH RemoteForward active: {}:{} -> {}:{}",
                    if spec.bind_address.is_empty() { "*" } else { &spec.bind_address },
                    bound_port,
                    spec.target_host,
                    spec.target_port,
                );
                active.push((spec.bind_address.clone(), bound_port));
            },
            Err(error) => {
                if spec.bind_port != 0 {
                    table.unregister(&spec.bind_address, spec.bind_port);
                }
                warn!(
                    "SSH RemoteForward {}:{} -> {}:{} failed: {error}",
                    if spec.bind_address.is_empty() { "*" } else { &spec.bind_address },
                    spec.bind_port,
                    spec.target_host,
                    spec.target_port,
                );
            },
        }
    }
    active
}

fn cancel(
    session: SharedSession,
    table: &RemoteForwardTable,
    bind_address: String,
    bound_port: u16,
) -> impl Future<Output = Result<(), SessionError>> + use<> {
    table.unregister(&bind_address, bound_port);
    async move {
        lifecycle::network(
            "cancel remote port forward",
            session.cancel_tcpip_forward(bind_address, u32::from(bound_port)),
        )
        .await?;
        Ok(())
    }
}

pub(super) async fn handle_channel(
    table: &RemoteForwardTable,
    tasks: &mut tokio::task::JoinSet<()>,
    channel: russh::Channel<russh::client::Msg>,
    connected_address: &str,
    connected_port: u32,
    reply: russh::client::ChannelOpenHandle,
) {
    while tasks.try_join_next().is_some() {}
    let Ok(port) = u16::try_from(connected_port) else {
        reply.reject(russh::ChannelOpenFailure::AdministrativelyProhibited).await;
        return;
    };
    let Some((target_host, target_port)) = table.lookup(connected_address, port) else {
        reply.reject(russh::ChannelOpenFailure::AdministrativelyProhibited).await;
        return;
    };
    if tasks.len() >= MAX_CONNECTIONS {
        reply.reject(russh::ChannelOpenFailure::ResourceShortage).await;
        return;
    }
    reply.accept().await;
    tasks.spawn(async move {
        if let Err(error) = bridge_channel(channel, &target_host, target_port).await {
            warn!("SSH RemoteForward -> {target_host}:{target_port} failed: {error}");
        }
    });
}

pub(super) async fn bridge_channel(
    channel: russh::Channel<russh::client::Msg>,
    target_host: &str,
    target_port: u16,
) -> Result<(), SessionError> {
    let mut local = TcpStream::connect((target_host, target_port)).await?;
    let _ = local.set_nodelay(true);
    let mut remote = channel.into_stream();
    tokio::io::copy_bidirectional(&mut local, &mut remote).await?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use russh::keys::ssh_key::{Algorithm, PrivateKey};
    use russh::{client, server};
    use std::net::Ipv4Addr;
    use std::sync::Arc;
    use std::time::Duration;
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    use tokio::net::TcpListener;
    use tokio::sync::oneshot;

    #[test]
    fn parses_ssh_g_and_ssh_config_remote_forward_variants() {
        assert_eq!(
            parse_remote_forward_tokens("7890", "[127.0.0.1]:7897"),
            Some(RemoteForwardSpec {
                bind_address: "127.0.0.1".into(),
                bind_port: 7890,
                target_host: "127.0.0.1".into(),
                target_port: 7897,
            })
        );
        assert_eq!(
            parse_remote_forward_tokens("*:8080", "localhost:3000"),
            Some(RemoteForwardSpec {
                bind_address: String::new(),
                bind_port: 8080,
                target_host: "localhost".into(),
                target_port: 3000,
            })
        );
        assert_eq!(
            parse_remote_forward_tokens("[::1]:9000", "[::1]:9001"),
            Some(RemoteForwardSpec {
                bind_address: "::1".into(),
                bind_port: 9000,
                target_host: "::1".into(),
                target_port: 9001,
            })
        );
        // Unix domain socket paths are ignored cleanly.
        assert_eq!(parse_remote_forward_tokens("/tmp/remote.sock", "/tmp/local.sock"), None);
    }

    #[test]
    fn parse_resolved_config_collects_multiple_remote_forwards() {
        let output = "user alice
hostname 10.0.0.5
port 22
remoteforward 7890 [127.0.0.1]:7897
remoteforward [::1]:8443 [::1]:443
remoteforward 7890 [127.0.0.1]:7897
remoteforward 9999 [::1]:2222 extra
remoteforward 8888
";
        let resolved = super::super::parse_resolved_config("devbox", output).unwrap();
        assert_eq!(resolved.remote_forwards.len(), 2);
        assert_eq!(resolved.remote_forwards[0].bind_port, 7890);
        assert_eq!(resolved.remote_forwards[0].target_port, 7897);
        assert_eq!(resolved.remote_forwards[1].bind_address, "::1");
        assert_eq!(resolved.remote_forwards[1].bind_port, 8443);
    }

    struct ForwardServer {
        handle_tx: Option<oneshot::Sender<server::Handle>>,
        cancelled: Arc<Mutex<Vec<(String, u32)>>>,
        reject_port: u32,
    }

    impl server::Handler for ForwardServer {
        type Error = russh::Error;

        async fn auth_none(&mut self, _: &str) -> Result<server::Auth, Self::Error> {
            Ok(server::Auth::Accept)
        }

        async fn tcpip_forward(
            &mut self,
            address: &str,
            port: &mut u32,
            session: &mut server::Session,
        ) -> Result<bool, Self::Error> {
            if *port == self.reject_port {
                return Ok(false);
            }
            if *port == 0 {
                *port = 41234;
            }
            let _ = address;
            if let Some(tx) = self.handle_tx.take() {
                let _ = tx.send(session.handle());
            }
            Ok(true)
        }

        async fn cancel_tcpip_forward(
            &mut self,
            address: &str,
            port: u32,
            _: &mut server::Session,
        ) -> Result<bool, Self::Error> {
            self.cancelled.lock().unwrap().push((address.to_owned(), port));
            Ok(true)
        }
    }

    #[test]
    fn remote_forward_bridges_bytes_handles_rejection_and_cancels_cleanly() {
        let runtime = tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap();
        runtime.block_on(async {
            tokio::time::timeout(Duration::from_secs(10), async {
                let local_listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).await.unwrap();
                let target_port = local_listener.local_addr().unwrap().port();
                let echo_task = tokio::spawn(async move {
                    let (mut stream, _) = local_listener.accept().await.unwrap();
                    let mut buf = [0u8; 64];
                    let n = stream.read(&mut buf).await.unwrap();
                    stream.write_all(&buf[..n]).await.unwrap();
                    let _ = stream.shutdown().await;
                });

                let dir = tempfile::tempdir().unwrap();
                let known_hosts = dir.path().join("known_hosts");
                let key = PrivateKey::random(&mut rand::rng(), Algorithm::Ed25519).unwrap();
                russh::keys::known_hosts::learn_known_hosts_path(
                    "remote-forward.test",
                    22,
                    key.public_key(),
                    &known_hosts,
                )
                .unwrap();

                let (handle_tx, handle_rx) = oneshot::channel();
                let cancelled = Arc::new(Mutex::new(Vec::new()));
                let (client_io, server_io) = tokio::io::duplex(65536);
                let config = Arc::new(server::Config {
                    keys: vec![key],
                    auth_rejection_time: Duration::ZERO,
                    auth_rejection_time_initial: Some(Duration::ZERO),
                    ..Default::default()
                });
                let server_task = tokio::spawn({
                    let cancelled = cancelled.clone();
                    async move {
                        let session = server::run_stream(
                            config,
                            server_io,
                            ForwardServer {
                                handle_tx: Some(handle_tx),
                                cancelled,
                                reject_port: 19999,
                            },
                        )
                        .await
                        .unwrap();
                        let _ = session.await;
                    }
                });

                let table = Arc::new(RemoteForwardTable::default());
                let mut session = client::connect_stream(
                    Arc::new(client::Config::default()),
                    client_io,
                    super::super::ClientHandler {
                        host: "remote-forward.test".into(),
                        port: 22,
                        allow_prompt: false,
                        handshake: super::super::lifecycle::Handshake::default(),
                        disconnect_reason: Default::default(),
                        remote_forwards: table.clone(),
                        agent_forward: None,
                        remote_forward_tasks: tokio::task::JoinSet::new(),
                        known_hosts_path: Some(known_hosts),
                    },
                )
                .await
                .unwrap();
                assert!(session.authenticate_none("tester").await.unwrap().success());

                let specs = vec![
                    RemoteForwardSpec {
                        bind_address: "127.0.0.1".into(),
                        bind_port: 19999, // rejected by server
                        target_host: "127.0.0.1".into(),
                        target_port,
                    },
                    RemoteForwardSpec {
                        bind_address: "127.0.0.1".into(),
                        bind_port: 0, // dynamically allocated to 41234
                        target_host: "127.0.0.1".into(),
                        target_port,
                    },
                ];
                let active = activate(&session, &table, &specs).await;
                assert_eq!(active, vec![("127.0.0.1".to_owned(), 41234)]);

                let server_handle = handle_rx.await.unwrap();
                let channel = server_handle
                    .channel_open_forwarded_tcpip("127.0.0.1", 41234, "127.0.0.1", 55000)
                    .await
                    .unwrap();
                let mut stream = channel.into_stream();
                stream.write_all(b"ping-remote").await.unwrap();
                stream.shutdown().await.unwrap();
                let mut reply = Vec::new();
                stream.read_to_end(&mut reply).await.unwrap();
                assert_eq!(reply, b"ping-remote");
                echo_task.await.unwrap();

                cancel(Arc::new(session), &table, "127.0.0.1".into(), 41234).await.unwrap();
                assert_eq!(table.lookup("127.0.0.1", 41234), None);
                assert_eq!(
                    cancelled.lock().unwrap().as_slice(),
                    &[("127.0.0.1".to_owned(), 41234)]
                );
                server_task.abort();
            })
            .await
            .expect("remote forward loopback test timed out");
        });
    }
}
