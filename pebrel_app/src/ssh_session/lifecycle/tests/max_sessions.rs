use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

use super::*;
use crate::ssh_session::pool::MAX_POOLED_SHELLS;

struct CappedStats {
    max_sessions: usize,
    probe_delay: Duration,
    reject_all_opens: AtomicBool,
    rejected_opens: AtomicUsize,
    monitor_execs: AtomicUsize,
    in_flight_monitor_execs: AtomicUsize,
    peak_monitor_execs: AtomicUsize,
}

impl CappedStats {
    fn new(max_sessions: usize, probe_delay: Duration) -> Arc<Self> {
        Arc::new(Self {
            max_sessions,
            probe_delay,
            reject_all_opens: AtomicBool::new(false),
            rejected_opens: AtomicUsize::new(0),
            monitor_execs: AtomicUsize::new(0),
            in_flight_monitor_execs: AtomicUsize::new(0),
            peak_monitor_execs: AtomicUsize::new(0),
        })
    }
}

struct CappedHandler {
    stats: Arc<CappedStats>,
    channels: HashMap<ChannelId, Channel<server::Msg>>,
}

impl server::Handler for CappedHandler {
    type Error = russh::Error;

    async fn auth_none(&mut self, _user: &str) -> Result<Auth, Self::Error> {
        Ok(Auth::Accept)
    }

    async fn channel_open_session(
        &mut self,
        channel: Channel<server::Msg>,
        reply: ChannelOpenHandle,
        _session: &mut Session,
    ) -> Result<(), Self::Error> {
        if self.stats.reject_all_opens.load(Ordering::Acquire)
            || self.channels.len() >= self.stats.max_sessions
        {
            self.stats.rejected_opens.fetch_add(1, Ordering::AcqRel);
            reply.reject(russh::ChannelOpenFailure::ResourceShortage).await;
            return Ok(());
        }
        reply.accept().await;
        self.channels.insert(channel.id(), channel);
        Ok(())
    }

    async fn pty_request(
        &mut self,
        channel: ChannelId,
        _term: &str,
        _columns: u32,
        _rows: u32,
        _width: u32,
        _height: u32,
        _modes: &[(Pty, u32)],
        session: &mut Session,
    ) -> Result<(), Self::Error> {
        session.channel_success(channel)
    }

    async fn exec_request(
        &mut self,
        channel: ChannelId,
        command: &[u8],
        session: &mut Session,
    ) -> Result<(), Self::Error> {
        if command == resume::probe_command().as_bytes() {
            session.channel_success(channel)?;
            session.data(channel, resume::PROBE_REPLY)?;
            session.exit_status_request(channel, 0)?;
            session.eof(channel)?;
            self.channels.remove(&channel);
            return session.close(channel);
        }
        if command == b"python3 -" {
            // Skip remote hook deployment in this fixture so only PTY + resume probes run.
            return session.channel_failure(channel);
        }
        if let Ok(text) = std::str::from_utf8(command)
            && text.contains("ps -t ")
        {
            session.channel_success(channel)?;
            let Some(chan) = self.channels.remove(&channel) else {
                return Ok(());
            };
            let stats = self.stats.clone();
            tokio::spawn(async move {
                stats.monitor_execs.fetch_add(1, Ordering::AcqRel);
                let current = stats.in_flight_monitor_execs.fetch_add(1, Ordering::AcqRel) + 1;
                stats.peak_monitor_execs.fetch_max(current, Ordering::AcqRel);
                if !stats.probe_delay.is_zero() {
                    tokio::time::sleep(stats.probe_delay).await;
                }
                let _ = chan.data_bytes(b"42 pts/3 bash\n".to_vec()).await;
                let _ = chan.exit_status(0).await;
                let _ = chan.eof().await;
                let _ = chan.close().await;
                stats.in_flight_monitor_execs.fetch_sub(1, Ordering::AcqRel);
            });
            return Ok(());
        }
        session.channel_success(channel)
    }

    async fn channel_close(
        &mut self,
        channel: ChannelId,
        _session: &mut Session,
    ) -> Result<(), Self::Error> {
        self.channels.remove(&channel);
        Ok(())
    }
}

struct CappedFixture {
    route: ResolvedRoute,
    stats: Arc<CappedStats>,
    task: tokio::task::JoinHandle<()>,
    _directory: tempfile::TempDir,
}

impl Drop for CappedFixture {
    fn drop(&mut self) {
        self.task.abort();
    }
}

impl CappedFixture {
    async fn new(max_sessions: usize, probe_delay: Duration) -> Self {
        let directory = tempfile::tempdir().unwrap();
        let known_hosts = directory.path().join("known_hosts");
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = listener.local_addr().unwrap();
        let key = PrivateKey::random(&mut rand::rng(), Algorithm::Ed25519).unwrap();
        russh::keys::known_hosts::learn_known_hosts_path(
            "127.0.0.1",
            address.port(),
            key.public_key(),
            &known_hosts,
        )
        .unwrap();
        let config = Arc::new(server::Config {
            keys: vec![key],
            auth_rejection_time: Duration::ZERO,
            auth_rejection_time_initial: Some(Duration::ZERO),
            ..Default::default()
        });
        let stats = CappedStats::new(max_sessions, probe_delay);
        let server_stats = stats.clone();
        let task = tokio::spawn(async move {
            let mut connections = tokio::task::JoinSet::new();
            loop {
                let (stream, _) = listener.accept().await.unwrap();
                stream.set_nodelay(true).unwrap();
                let handler =
                    CappedHandler { stats: server_stats.clone(), channels: HashMap::new() };
                let config = config.clone();
                connections.spawn(async move {
                    if let Ok(session) = server::run_stream(config, stream, handler).await {
                        let _ = session.await;
                    }
                });
            }
        });
        let destination = format!("capped@127.0.0.1:{}", address.port());
        let route = ResolvedRoute {
            destination: SshDestination::parse(&destination).unwrap(),
            profile: crate::ssh_profiles::SshProfiles::default().for_destination(&destination),
            transport: RouteTransport::Direct,
            known_hosts_path: Some(known_hosts),
        };
        Self { route, stats, task, _directory: directory }
    }

    async fn forget(&self, session: &SharedSession) {
        crate::ssh_session::evict_pooled_session(&self.route.pool_key(), session).await;
    }
}

#[test]
fn pooled_shells_spill_to_new_transport_at_soft_limit_without_downgrading() {
    check(async {
        let fixture = CappedFixture::new(10, Duration::ZERO).await;
        let events = Events::default();
        let mut opened = Vec::new();
        for _ in 0..(MAX_POOLED_SHELLS + 2) {
            let (acquired, shell, _) =
                connect_shell(&fixture.route, size(), None, None, &events).await.unwrap();
            assert!(shell.identity_input.is_some());
            assert!(shell.allows_auxiliary_channels);
            opened.push((acquired, shell));
        }
        let first_transport = opened[0].0.session.clone();
        for (index, (acquired, _)) in opened[..MAX_POOLED_SHELLS].iter().enumerate() {
            assert!(
                Arc::ptr_eq(&acquired.session, &first_transport),
                "shell {index} within soft limit should reuse the first transport"
            );
        }
        let second_transport = opened[MAX_POOLED_SHELLS].0.session.clone();
        assert!(!Arc::ptr_eq(&first_transport, &second_transport));
        assert!(Arc::ptr_eq(&opened[MAX_POOLED_SHELLS + 1].0.session, &second_transport));
        assert_eq!(fixture.stats.rejected_opens.load(Ordering::Acquire), 0);

        for (acquired, mut shell) in opened {
            shell.finish().await.unwrap();
            fixture.forget(&acquired.session).await;
        }
    });
}

#[test]
fn low_max_sessions_server_spills_instead_of_downgrading_to_single_channel() {
    check(async {
        // Server enforces MaxSessions=4 (below our soft cap of 6): the 4th tab opens its PTY
        // on the 4th slot and hits ChannelOpenFailure on the capability probe. It must spill
        // to a fresh transport with full POSIX integration instead of downgrading.
        let fixture = CappedFixture::new(4, Duration::ZERO).await;
        let events = Events::default();
        let mut opened = Vec::new();
        for _ in 0..5 {
            let (acquired, shell, _) =
                connect_shell(&fixture.route, size(), None, None, &events).await.unwrap();
            assert!(
                shell.identity_input.is_some() && shell.allows_auxiliary_channels,
                "pooled saturation must spill to a fresh transport rather than downgrade"
            );
            opened.push((acquired, shell));
        }
        let first_transport = opened[0].0.session.clone();
        assert!(Arc::ptr_eq(&opened[1].0.session, &first_transport));
        assert!(Arc::ptr_eq(&opened[2].0.session, &first_transport));
        let second_transport = opened[3].0.session.clone();
        assert!(!Arc::ptr_eq(&first_transport, &second_transport));
        assert!(Arc::ptr_eq(&opened[4].0.session, &second_transport));

        for (acquired, mut shell) in opened {
            shell.finish().await.unwrap();
            fixture.forget(&acquired.session).await;
        }
    });
}

#[test]
fn monitor_serializes_probes_per_session_and_backs_off_on_channel_open_failure() {
    check(async {
        let fixture = CappedFixture::new(10, Duration::from_millis(35)).await;
        let events = Events::default();
        let (acquired, mut shell, token) =
            connect_shell(&fixture.route, size(), None, None, &events).await.unwrap();

        let make_identity = |tty: &str| {
            let identity = Arc::new(Mutex::new(None));
            let mut filter = resume::IdentityInput::new(&token, identity.clone());
            let _ = filter.feed(format!("\x1ePEBREL_PTY_{token}={tty}:42\x1f").as_bytes());
            assert!(identity.lock().unwrap().is_some());
            identity
        };

        let mut tasks = tokio::task::JoinSet::new();
        for n in 0..4 {
            let session = acquired.session.clone();
            let identity = make_identity(&format!("/dev/pts/{}", n + 3));
            let token = token.clone();
            let events = events.clone();
            tasks.spawn(async move {
                let _ = resume::monitor_with_interval(
                    &session,
                    identity,
                    None,
                    None,
                    &token,
                    &events,
                    Duration::from_millis(20),
                )
                .await;
            });
        }
        tokio::time::sleep(Duration::from_millis(260)).await;
        tasks.abort_all();
        while tasks.join_next().await.is_some() {}

        assert!(
            fixture.stats.monitor_execs.load(Ordering::Acquire) >= 4,
            "expected multiple serialized monitor probes to complete"
        );
        assert_eq!(
            fixture.stats.peak_monitor_execs.load(Ordering::Acquire),
            1,
            "concurrent panes on one transport must serialize monitor exec channels"
        );

        // Now force ChannelOpenFailure on all new channels and verify exponential backoff
        // plus pooled saturation marking.
        fixture.stats.rejected_opens.store(0, Ordering::Release);
        fixture.stats.reject_all_opens.store(true, Ordering::Release);
        let session = acquired.session.clone();
        let identity = make_identity("/dev/pts/3");
        let backoff_task = tokio::spawn(async move {
            let _ = resume::monitor_with_interval(
                &session,
                identity,
                None,
                None,
                &token,
                &events,
                Duration::from_millis(30),
            )
            .await;
        });
        tokio::time::sleep(Duration::from_millis(320)).await;
        backoff_task.abort();
        let _ = backoff_task.await;

        let rejections = fixture.stats.rejected_opens.load(Ordering::Acquire);
        assert!(
            (2..=5).contains(&rejections),
            "expected exponential backoff (2..=5 opens in 320ms), got {rejections}"
        );
        assert!(
            crate::ssh_session::pool::cached(&fixture.route.pool_key()).await.is_none(),
            "ChannelOpenFailure from monitor should mark the pooled transport saturated"
        );

        shell.finish().await.unwrap();
        fixture.forget(&acquired.session).await;
    });
}
