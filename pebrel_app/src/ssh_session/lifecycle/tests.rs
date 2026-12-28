use std::sync::Mutex;

use pebrel_terminal::event::EventListener;
use pebrel_terminal::grid::Dimensions;
use russh::keys::ssh_key::{Algorithm, PrivateKey};
use russh::server::{self, Auth, ChannelOpenHandle, Session};
use russh::{ChannelId, Pty};
use tokio::net::TcpListener;

use super::*;
use crate::ssh_session::route::{ResolvedRoute, RouteTransport};
use crate::ssh_session::{AcquiredSession, NoopSshEventHost, authenticated_route};

#[derive(Clone, Default)]
struct Events {
    exits: Arc<std::sync::atomic::AtomicUsize>,
    stages: Arc<Mutex<Vec<SshStage>>>,
    replies: Option<mpsc::UnboundedSender<Msg>>,
    hooks: Arc<Mutex<Vec<Vec<u8>>>>,
    wakeups: Option<mpsc::UnboundedSender<()>>,
    icons: Option<mpsc::UnboundedSender<Option<String>>>,
}

impl EventListener for Events {
    fn send_event(&self, event: TerminalEvent) {
        if matches!(event, TerminalEvent::Wakeup)
            && let Some(sender) = &self.wakeups
        {
            let _ = sender.send(());
        }
        if let TerminalEvent::AiHookEnvelope(envelope) = &event {
            self.hooks.lock().unwrap().push(envelope.clone());
        }
        if let TerminalEvent::PtyWrite(reply) = &event
            && let Some(sender) = &self.replies
        {
            sender.send(Msg::Input(reply.as_bytes().to_vec().into())).unwrap();
        }
        if matches!(event, TerminalEvent::Exit) {
            self.exits.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        }
    }
}

impl SshEventHost for Events {
    fn ssh_host_icon(&self, icon: Option<String>) {
        if let Some(icons) = &self.icons {
            let _ = icons.send(icon);
        }
    }

    fn ssh_stage(&self, stage: SshStage) {
        self.stages.lock().unwrap().push(stage);
    }
}

fn size() -> WindowSize {
    WindowSize { num_cols: 80, num_lines: 24, cell_width: 8, cell_height: 16 }
}

fn terminal(events: &Events) -> Arc<FairMutex<Term<Events>>> {
    Arc::new(FairMutex::new(Term::new(Default::default(), &size(), events.clone())))
}

fn check(future: impl Future<Output = ()>) {
    tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap().block_on(async {
        tokio::time::timeout(Duration::from_secs(10), future)
            .await
            .expect("SSH regression timed out");
    });
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Mode {
    Open,
    EchoOutput,
    BackpressuredEcho,
    TerminalQuery,
    RejectPty,
    RejectShell,
    DropWithoutStatus,
    ExitAfterEof,
    HangFirstConnection,
    ExecEof,
    ExecHang,
    CompletionMetadata,
    Integration,
    RejectIntegration,
    BrokenPosixQuoting,
    NoAssetExecTty,
    SingleSessionGateway,
    DisconnectOnExec,
    RejectSftp,
    HangSftp,
    AcceptSftp,
    BusyFirstSftpChannel,
    BusyFirstSftpTransport,
}

struct Loopback {
    mode: Mode,
    hang: bool,
    channel_gate: Arc<tokio::sync::Semaphore>,
    reject_channel: bool,
    data: mpsc::UnboundedSender<Vec<u8>>,
    window_changes: mpsc::UnboundedSender<WindowSize>,
    channels: Vec<Channel<server::Msg>>,
    scripts: std::collections::HashMap<ChannelId, Vec<u8>>,
    last_pty: Option<ChannelId>,
}

impl server::Handler for Loopback {
    type Error = russh::Error;

    async fn auth_none(&mut self, _user: &str) -> Result<Auth, Self::Error> {
        Ok(Auth::Accept)
    }

    async fn exec_request(
        &mut self,
        channel: ChannelId,
        command: &[u8],
        session: &mut Session,
    ) -> Result<(), Self::Error> {
        if command == b"sh -c 'printf PEBREL_POSIX_1'" {
            if self.mode == Mode::BrokenPosixQuoting {
                session.channel_success(channel)?;
                session.data(channel, "PEBREL_POSIX_1")?;
                session.exit_status_request(channel, 0)?;
                session.eof(channel)?;
                return session.close(channel);
            }
            return session.channel_failure(channel);
        }
        if self.mode == Mode::DisconnectOnExec {
            let _ = self.data.send(b"forbidden-exec".to_vec());
            return session.disconnect(
                russh::Disconnect::ByApplication,
                "interactive shell only",
                "",
            );
        }
        if command == resume::probe_command().as_bytes() {
            if self.mode == Mode::NoAssetExecTty {
                assert_eq!(self.last_pty, Some(channel), "probe must use its own accepted PTY");
                session.channel_success(channel)?;
                session.exit_status_request(channel, 1)?;
                session.eof(channel)?;
                return session.close(channel);
            }
            if matches!(self.mode, Mode::Integration | Mode::RejectIntegration) {
                session.channel_success(channel)?;
                session.data(channel, resume::PROBE_REPLY)?;
                session.exit_status_request(channel, 0)?;
                session.eof(channel)?;
                return session.close(channel);
            }
            return session.channel_failure(channel);
        }
        if self.mode == Mode::BrokenPosixQuoting && command.starts_with(b"sh -c ") {
            // Windows OpenSSH can accept exec, then the outer shell corrupts
            // the nested command. Exec success is not shell startup success.
            session.channel_success(channel)?;
            session.data(channel, "unexpected EOF while looking for matching quote")?;
            session.exit_status_request(channel, 2)?;
            session.eof(channel)?;
            return session.close(channel);
        }
        if self.mode == Mode::CompletionMetadata {
            if command == b"python3 -I -S -" {
                self.scripts.insert(channel, Vec::new());
                return session.channel_success(channel);
            }
            session.channel_success(channel)?;
            if command == b"hang" {
                return Ok(());
            }
            let command = std::str::from_utf8(command).unwrap();
            let output = if command.contains("'config'") {
                "remote.origin.fetch\n+refs/heads/*:refs/remotes/origin/*\0completion.snapshot\ntrue\0"
            } else if command.contains("'remote'") {
                "origin\n"
            } else {
                // A direct commit has neither a peeled object nor an inner tag target.
                "refs/heads/feature/guest\0feature/guest\0\0\0commit\0\0\0 \n"
            };
            session.data(channel, output)?;
            session.exit_status_request(channel, 0)?;
            session.eof(channel)?;
            return Ok(());
        }
        if command == b"exec sh"
            && matches!(self.mode, Mode::BrokenPosixQuoting | Mode::RejectIntegration)
        {
            self.scripts.insert(channel, Vec::new());
            return session.channel_success(channel);
        }
        if command == b"python3 -" {
            if matches!(self.mode, Mode::Integration | Mode::RejectIntegration) {
                self.scripts.insert(channel, Vec::new());
                return session.channel_success(channel);
            }
            return session.channel_failure(channel);
        }
        if command.starts_with(b"sh -c ")
            && matches!(self.mode, Mode::Integration | Mode::RejectIntegration)
        {
            self.data.send(b"bootstrap".to_vec()).unwrap();
            if self.mode == Mode::RejectIntegration {
                return session.channel_failure(channel);
            }
            use base64::Engine as _;
            let command = std::str::from_utf8(command).unwrap();
            let token = command
                .split('\'')
                .find(|part| part.len() == 32 && part.bytes().all(|b| b.is_ascii_hexdigit()))
                .unwrap();
            let envelope = b"nebula-hook/1 source=codex codex_hooks=full process=42:100\n{\"hook_event_name\":\"SessionStart\",\"session_id\":\"ssh\",\"bridge_sequence\":1}";
            let encoded = base64::engine::general_purpose::STANDARD.encode(envelope);
            // The server rejects env requests; bootstrap must carry its own token.
            session.channel_success(channel)?;
            session.data(channel, format!("\x1b]777;nebula-hook;00000000000000000000000000000000;{encoded}\x07\x1b]777;nebula-hook;{token};{encoded}\x07\x1b]133;A\x07"))?;
            session.exit_status_request(channel, 0)?;
            session.eof(channel)?;
            return Ok(());
        }
        session.channel_success(channel)?;
        if self.mode == Mode::ExecEof {
            session.data(channel, &b"probe result\n"[..])?;
            session.eof(channel)?;
        }
        Ok(())
    }

    async fn channel_close(
        &mut self,
        channel: ChannelId,
        _session: &mut Session,
    ) -> Result<(), Self::Error> {
        self.channels.retain(|value| value.id() != channel);
        if matches!(
            self.mode,
            Mode::ExecEof
                | Mode::ExecHang
                | Mode::CompletionMetadata
                | Mode::RejectSftp
                | Mode::HangSftp
                | Mode::AcceptSftp
        ) {
            let _ = self.data.send(b"closed".to_vec());
        }
        Ok(())
    }

    async fn subsystem_request(
        &mut self,
        channel: ChannelId,
        name: &str,
        session: &mut Session,
    ) -> Result<(), Self::Error> {
        assert_eq!(name, "sftp");
        let _ = self.data.send(b"sftp-request".to_vec());
        match self.mode {
            Mode::HangSftp => Ok(()),
            Mode::AcceptSftp | Mode::BusyFirstSftpChannel | Mode::BusyFirstSftpTransport => {
                session.channel_success(channel)?;
                let index = self.channels.iter().position(|c| c.id() == channel).unwrap();
                let stream = self.channels.remove(index).into_stream();
                tokio::spawn(russh_sftp::server::run(stream, sftp::Peer));
                Ok(())
            },
            _ => session.channel_failure(channel),
        }
    }

    async fn channel_open_session(
        &mut self,
        channel: Channel<server::Msg>,
        reply: ChannelOpenHandle,
        _session: &mut Session,
    ) -> Result<(), Self::Error> {
        if self.hang {
            let _ = self.data.send(b"channel-pending".to_vec());
            let permit = self.channel_gate.acquire().await.unwrap();
            permit.forget();
            self.hang = false;
        }
        if self.reject_channel {
            self.reject_channel =
                matches!(self.mode, Mode::BusyFirstSftpTransport | Mode::SingleSessionGateway);
            reply.reject(russh::ChannelOpenFailure::ConnectFailed).await;
            return Ok(());
        }
        if self.mode == Mode::SingleSessionGateway {
            self.reject_channel = true;
        }
        reply.accept().await;
        if self.mode == Mode::BackpressuredEcho {
            // Consume the fixture's channel queue as a real shell would. The
            // backpressure under test belongs to the client's receive queue.
            let (mut reader, writer) = channel.split();
            tokio::spawn(async move {
                while reader.wait().await.is_some() {}
                drop(writer);
            });
        } else {
            self.channels.push(channel);
        }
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
        self.last_pty = Some(channel);
        if self.mode == Mode::RejectPty {
            session.channel_failure(channel)
        } else {
            session.channel_success(channel)
        }
    }

    async fn window_change_request(
        &mut self,
        channel: ChannelId,
        col_width: u32,
        row_height: u32,
        pix_width: u32,
        pix_height: u32,
        session: &mut Session,
    ) -> Result<(), Self::Error> {
        self.window_changes
            .send(WindowSize {
                num_cols: u16::try_from(col_width).unwrap(),
                num_lines: u16::try_from(row_height).unwrap(),
                cell_width: u16::try_from(pix_width / col_width).unwrap(),
                cell_height: u16::try_from(pix_height / row_height).unwrap(),
            })
            .unwrap();
        session.channel_success(channel)?;
        Ok(())
    }

    async fn agent_request(
        &mut self,
        _channel: ChannelId,
        _session: &mut Session,
    ) -> Result<bool, Self::Error> {
        self.data.send(b"agent-forward".to_vec()).unwrap();
        Ok(true)
    }

    async fn shell_request(
        &mut self,
        channel: ChannelId,
        session: &mut Session,
    ) -> Result<(), Self::Error> {
        if self.mode == Mode::RejectShell {
            return session.channel_failure(channel);
        }
        session.data(channel, &b"welcome before shell confirmation\r\n"[..])?;
        session.channel_success(channel)?;
        match self.mode {
            Mode::TerminalQuery => {
                // The primary DA reply terminates crossterm's capability discovery.
                session.data(channel, &b"\x1b[2J\x1b[?u\x1b[c"[..])?;
            },
            Mode::DropWithoutStatus => {
                session.eof(channel)?;
                session.close(channel)?;
            },
            Mode::ExitAfterEof => {
                session.eof(channel)?;
                session.exit_status_request(channel, 0)?;
                session.close(channel)?;
            },
            _ => {},
        }
        Ok(())
    }

    async fn data(
        &mut self,
        channel: ChannelId,
        data: &[u8],
        session: &mut Session,
    ) -> Result<(), Self::Error> {
        if let Some(script) = self.scripts.get_mut(&channel) {
            script.extend_from_slice(data);
            return Ok(());
        }
        let _ = self.data.send(data.to_vec());
        if matches!(
            self.mode,
            Mode::EchoOutput
                | Mode::BackpressuredEcho
                | Mode::SingleSessionGateway
                | Mode::DisconnectOnExec
        ) {
            match data {
                b"\x04" => {
                    session.eof(channel)?;
                    session.exit_status_request(channel, 0)?;
                },
                b"\x03" => session.close(channel)?,
                _ => session.data(channel, data.to_vec())?,
            }
        }
        Ok(())
    }

    async fn channel_eof(
        &mut self,
        channel: ChannelId,
        session: &mut Session,
    ) -> Result<(), Self::Error> {
        let Some(script) = self.scripts.remove(&channel) else { return Ok(()) };
        if script.starts_with(b"uname -s ") {
            session.data(channel, &b"Linux\n\x1e\nID=debian\n"[..])?;
            session.exit_status_request(channel, 0)?;
            session.eof(channel)?;
            return session.close(channel);
        }
        if self.mode == Mode::CompletionMetadata {
            use base64::Engine as _;
            let script = std::str::from_utf8(&script).unwrap();
            let encoded = script
                .lines()
                .next()
                .unwrap()
                .strip_prefix("INPUT = '")
                .unwrap()
                .strip_suffix('\'')
                .unwrap();
            let query: serde_json::Value = serde_json::from_slice(
                &base64::engine::general_purpose::STANDARD.decode(encoded).unwrap(),
            )
            .unwrap();
            let output = if query["mode"] == "root" {
                serde_json::json!({"root":"/remote", "manifest":{"name":"fixture", "workspaces":["packages/*"], "scripts":{"guest-task":""}}, "yaml":null})
            } else {
                serde_json::json!([{"path":"packages/app", "manifest":{"name":"app", "scripts":{"workspace-task":""}}}])
            };
            session.data(channel, output.to_string())?;
            session.exit_status_request(channel, 0)?;
            session.eof(channel)?;
            return Ok(());
        }
        use base64::Engine as _;
        use serde_json::json;
        let script = std::str::from_utf8(&script).unwrap();
        let encoded =
            script.rsplit("base64.b64decode('").next().unwrap().split('\'').next().unwrap();
        let request: serde_json::Value = serde_json::from_slice(
            &base64::engine::general_purpose::STANDARD.decode(encoded).unwrap(),
        )
        .unwrap();
        let action = request["action"].as_str().unwrap();
        self.data.send(action.as_bytes().to_vec()).unwrap();
        let result = if action == "snapshot" {
            let files: serde_json::Map<String, serde_json::Value> = [
                "claude",
                "codex",
                "codex_config",
                "opencode",
                "pi",
                "manifest",
                "disabled",
                "pebrel-hook",
                "bridge.py",
                "remote_tmux.py",
                "shell.py",
                "bashrc",
                ".zshenv",
                ".zprofile",
                ".zshrc",
            ]
            .into_iter()
            .map(|name| {
                (
                    name.into(),
                    json!({"path":format!("/test/{name}"), "sha256":null, "content":null}),
                )
            })
            .collect();
            json!({"version":1,"root":"/test","python":"/usr/bin/python3","files":files,"providers":{},"codex_version":"","codex_features":""})
        } else {
            assert!(
                request["files"].as_array().unwrap().iter().any(|file| file["name"] == "shell.py")
            );
            json!({"version":1,"applied":true})
        };
        session.data(channel, format!("PEBREL_INTEGRATION={result}\n"))?;
        session.eof(channel)?;
        Ok(())
    }
}

#[test]
fn exec_probe_closes_each_channel_after_eof_on_one_connection() {
    check(async {
        let mut fixture = Fixture::new(Mode::ExecEof).await;
        let acquired = fixture.connect().await;
        for _ in 0..16 {
            let channel = acquired.session.channel_open_session().await.unwrap();
            let result = super::super::exec::capture(
                channel,
                "probe",
                &[],
                Duration::from_secs(1),
                "loopback",
            )
            .await
            .unwrap();
            assert_eq!(result, "probe result\n");
            assert_eq!(fixture.data.recv().await.unwrap(), b"closed");
        }
        fixture.forget(&acquired.session).await;
    });
}

#[test]
fn exec_probe_timeout_and_cancellation_close_the_channel() {
    check(async {
        let mut fixture = Fixture::new(Mode::ExecHang).await;
        let acquired = fixture.connect().await;
        let channel = acquired.session.channel_open_session().await.unwrap();
        assert!(
            super::super::exec::capture(
                channel,
                "probe",
                &[],
                Duration::from_millis(20),
                "loopback"
            )
            .await
            .is_err()
        );
        assert_eq!(fixture.data.recv().await.unwrap(), b"closed");
        let channel = acquired.session.channel_open_session().await.unwrap();
        // Dropping the whole operation models a cancelled remote-CWD request.
        assert!(
            tokio::time::timeout(
                Duration::from_millis(20),
                super::super::exec::capture(
                    channel,
                    "probe",
                    &[],
                    Duration::from_secs(5),
                    "loopback",
                )
            )
            .await
            .is_err()
        );
        assert_eq!(fixture.data.recv().await.unwrap(), b"closed");
        fixture.forget(&acquired.session).await;
    });
}

#[test]
fn ssh_first_capability_query_receives_reply_and_input_keeps_flowing() {
    check(async {
        let mut fixture = Fixture::new(Mode::TerminalQuery).await;
        let acquired = fixture.connect().await;
        let (sender, mut input) = mpsc::unbounded_channel();
        let events = Events { replies: Some(sender.clone()), ..Events::default() };
        let options = super::super::terminal_config(pebrel_terminal::term::Config {
            conpty_resize: true,
            kitty_keyboard: false,
            ..Default::default()
        });
        assert!(!options.conpty_resize);
        let terminal = Arc::new(FairMutex::new(Term::new(options, &size(), events.clone())));
        let (mut channel, token) =
            open_shell(&acquired, size(), None, None, &events).await.unwrap();
        let exchange = async {
            let mut replies = Vec::new();
            while !replies.ends_with(b"\x1b[?62;4c") {
                replies.extend(fixture.data.recv().await.unwrap());
            }
            assert_eq!(replies, b"\x1b[?0u\x1b[?62;4c");
            let keys = b"\x1b[A\x1b[B\x03\x1a";
            sender.send(Msg::Input(keys.to_vec().into())).unwrap();
            let mut received = Vec::new();
            while received.len() < keys.len() {
                received.extend(fixture.data.recv().await.unwrap());
            }
            assert_eq!(received, keys);
            sender.send(Msg::Shutdown).unwrap();
        };
        let (result, ()) = tokio::join!(
            pump(&mut channel, token, size(), &terminal, &events, &mut input),
            exchange,
        );
        result.unwrap();
        fixture.forget(&acquired.session).await;
    });
}

#[test]
fn ssh_terminal_options_preserve_preferences_but_disable_conpty_only_behavior() {
    use pebrel_terminal::term::{Config, Osc52};
    use pebrel_terminal::vte::ansi::{CursorShape, CursorStyle};

    let local = Config {
        conpty_resize: true,
        kitty_keyboard: true,
        scrolling_history: 42,
        semantic_escape_chars: "test".to_owned(),
        osc52: Osc52::Disabled,
        default_cursor_style: CursorStyle { shape: CursorShape::Underline, blinking: true },
        ..Default::default()
    };
    let remote = super::super::terminal_config(local.clone());
    assert!(!remote.conpty_resize);
    assert_eq!(remote.kitty_keyboard, local.kitty_keyboard);
    assert_eq!(remote.scrolling_history, local.scrolling_history);
    assert_eq!(remote.semantic_escape_chars, local.semantic_escape_chars);
    assert_eq!(remote.osc52, local.osc52);
    assert_eq!(remote.default_cursor_style, local.default_cursor_style);

    let (sender, mut input) = mpsc::unbounded_channel();
    let events = Events { replies: Some(sender), ..Default::default() };
    let mut terminal = Term::new(local, &size(), events);
    let mut parser: pebrel_terminal::vte::ansi::Processor =
        pebrel_terminal::vte::ansi::Processor::new();
    parser.advance(&mut terminal, b"\x1b[c");
    // 预应答状态由真实 PTY 注入；单独创建的 Term 必须正常回答每次查询。
    assert!(matches!(input.try_recv(), Ok(Msg::Input(reply)) if reply.as_ref() == b"\x1b[?62;4c"));
    parser.advance(&mut terminal, b"\x1b[c");
    assert!(matches!(input.try_recv(), Ok(Msg::Input(reply)) if reply.as_ref() == b"\x1b[?62;4c"));
}

#[test]
fn duplicate_ssh_directory_preserves_literal_paths_and_rejects_control_characters() {
    use super::super::initial_remote_cd_command;

    assert_eq!(
        initial_remote_cd_command(Some("/srv/Team's \"App\" ")),
        Some(b"cd '/srv/Team'\\''s \"App\" '\r".to_vec())
    );
    assert_eq!(
        initial_remote_cd_command(Some("/srv/$(whoami);pwd")),
        Some(b"cd '/srv/$(whoami);pwd'\r".to_vec())
    );
    for path in ["/srv/app\n", "/srv/app\r", "\t/srv/app", "/srv/\x1bapp", "", "relative"] {
        assert_eq!(initial_remote_cd_command(Some(path)), None, "{path:?}");
    }
    assert_eq!(initial_remote_cd_command(Some(&format!("/{}", "x".repeat(16 * 1024)))), None);
}

struct Fixture {
    route: ResolvedRoute,
    data: mpsc::UnboundedReceiver<Vec<u8>>,
    window_changes: mpsc::UnboundedReceiver<WindowSize>,
    task: tokio::task::JoinHandle<()>,
    channel_gate: Arc<tokio::sync::Semaphore>,
    _directory: tempfile::TempDir,
}

impl Drop for Fixture {
    fn drop(&mut self) {
        self.task.abort();
    }
}

impl Fixture {
    async fn new(mode: Mode) -> Self {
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
            window_size: if mode == Mode::BackpressuredEcho { 4096 } else { 2097152 },
            maximum_packet_size: if mode == Mode::BackpressuredEcho { 512 } else { 32768 },
            auth_rejection_time: Duration::ZERO,
            auth_rejection_time_initial: Some(Duration::ZERO),
            ..Default::default()
        });
        let (data_tx, data) = mpsc::unbounded_channel();
        let (window_changes_tx, window_changes) = mpsc::unbounded_channel();
        let channel_gate = Arc::new(tokio::sync::Semaphore::new(0));
        let gate = channel_gate.clone();
        let task = tokio::spawn(async move {
            let mut connections = tokio::task::JoinSet::new();
            let mut first = true;
            loop {
                let (stream, _) = listener.accept().await.unwrap();
                stream.set_nodelay(true).unwrap();
                let handler = Loopback {
                    mode,
                    last_pty: None,
                    hang: first && mode == Mode::HangFirstConnection,
                    channel_gate: gate.clone(),
                    reject_channel: first
                        && matches!(
                            mode,
                            Mode::BusyFirstSftpChannel | Mode::BusyFirstSftpTransport
                        ),
                    data: data_tx.clone(),
                    window_changes: window_changes_tx.clone(),
                    channels: Vec::new(),
                    scripts: Default::default(),
                };
                first = false;
                let config = config.clone();
                connections.spawn(async move {
                    if let Ok(session) = server::run_stream(config, stream, handler).await {
                        let _ = session.await;
                    }
                });
            }
        });
        let destination = format!("fixture@127.0.0.1:{}", address.port());
        let route = ResolvedRoute {
            destination: SshDestination::parse(&destination).unwrap(),
            profile: crate::ssh_profiles::SshProfiles::default().for_destination(&destination),
            transport: RouteTransport::Direct,
            known_hosts_path: Some(known_hosts),
        };
        Self { route, data, window_changes, task, channel_gate, _directory: directory }
    }

    async fn connect(&self) -> AcquiredSession {
        authenticated_route(&self.route, None::<&NoopSshEventHost>, false, true).await.unwrap()
    }

    async fn forget(&self, session: &SharedSession) {
        super::super::evict_pooled_session(&self.route.pool_key(), session).await;
    }
}

#[test]
fn opted_in_host_has_no_forwarding_gate_on_fresh_or_reused_auxiliary_routes() {
    check(async {
        let mut fixture = Fixture::new(Mode::Open).await;
        fixture.route.destination.forward_agent = true;
        let fresh = fixture.connect().await;
        let cached = fixture.connect().await;
        assert!(!fresh.reused && cached.reused);
        assert!(Arc::ptr_eq(&fresh.session, &cached.session));
        assert!(fresh.agent_forward.is_none());
        assert!(cached.agent_forward.is_none());
        assert!(fixture.data.try_recv().is_err());
        fixture.forget(&fresh.session).await;
    });
}

#[test]
fn agent_forwarding_is_dedicated_to_the_opted_in_shell_not_the_pool() {
    check(async {
        let mut fixture = Fixture::new(Mode::Open).await;
        let events = Events::default();
        let ordinary = fixture.connect().await;
        fixture.route.destination.forward_agent = true;
        let (first, mut first_shell, _) =
            connect_shell(&fixture.route, size(), None, None, &events).await.unwrap();
        assert_eq!(fixture.data.recv().await.unwrap(), b"agent-forward");
        assert!(!first.reused);
        assert!(!Arc::ptr_eq(&ordinary.session, &first.session));
        let (second, mut second_shell, _) =
            connect_shell(&fixture.route, size(), None, None, &events).await.unwrap();
        assert_eq!(fixture.data.recv().await.unwrap(), b"agent-forward");
        assert!(!Arc::ptr_eq(&first.session, &second.session));
        first_shell.finish().await.unwrap();
        second_shell.finish().await.unwrap();
        fixture.route.destination.forward_agent = false;
        let (again, mut shell, _) =
            connect_shell(&fixture.route, size(), None, None, &events).await.unwrap();
        assert!(again.reused);
        assert!(Arc::ptr_eq(&ordinary.session, &again.session));
        assert!(fixture.data.try_recv().is_err());
        shell.finish().await.unwrap();
        fixture.forget(&ordinary.session).await;
    });
}

#[test]
fn forwarded_agent_is_requested_only_for_the_final_exec_and_its_shell_fallback() {
    check(async {
        for mode in [Mode::Integration, Mode::RejectIntegration] {
            let mut fixture = Fixture::new(mode).await;
            fixture.route.destination.forward_agent = true;
            let (acquired, mut shell, _) =
                connect_shell(&fixture.route, size(), None, None, &Events::default())
                    .await
                    .unwrap();
            // Setup is optional when hooks are disabled. Neither probes nor a
            // setup exec can get an agent. Shell confirmation orders these events.
            let mut observed = Vec::new();
            while let Ok(event) = fixture.data.try_recv() {
                observed.push(event);
            }
            let mut expected = Vec::new();
            if observed.first().is_some_and(|event| event == b"snapshot") {
                expected.extend([b"snapshot".to_vec(), b"apply".to_vec()]);
            }
            expected.extend([b"agent-forward".to_vec(), b"bootstrap".to_vec()]);
            if mode == Mode::RejectIntegration {
                expected.push(b"agent-forward".to_vec());
            }
            assert_eq!(observed, expected);
            assert!(super::super::pool::cached(&acquired.key).await.is_none());
            assert!(shell.agent_lease.is_some());
            shell.finish().await.unwrap();
            assert!(shell.agent_lease.is_none());
        }
    });
}

#[test]
fn integration_exec_routes_only_the_current_channel_token_without_accept_env() {
    check(async {
        let mut fixture = Fixture::new(Mode::Integration).await;
        let acquired = fixture.connect().await;
        let events = Events::default();
        let terminal = terminal(&events);
        let (mut channel, token) =
            open_shell(&acquired, size(), None, None, &events).await.unwrap();
        for expected in [b"snapshot".as_slice(), b"apply", b"bootstrap"] {
            assert_eq!(fixture.data.recv().await.unwrap(), expected);
        }
        let (_sender, mut input) = mpsc::unbounded_channel();
        pump(&mut channel, token, size(), &terminal, &events, &mut input).await.unwrap();
        let hooks = events.hooks.lock().unwrap();
        assert_eq!(hooks.len(), 1, "a foreign pane token must never become an event");
        let event = crate::ai_hook::parse_remote_envelope(&hooks[0], Some(1)).unwrap();
        assert_eq!(event.remote_process.as_deref(), Some("42:100"));
        assert_eq!(event.session_id.as_deref(), Some("ssh"));
        drop(hooks);
        fixture.forget(&acquired.session).await;
    });
}

#[test]
fn rejected_integration_exec_falls_back_to_a_fresh_ordinary_shell_channel() {
    check(async {
        let mut fixture = Fixture::new(Mode::RejectIntegration).await;
        let acquired = fixture.connect().await;
        let (channel, _) =
            open_shell(&acquired, size(), Some("/requested"), None, &Events::default())
                .await
                .unwrap();
        for expected in [b"snapshot".as_slice(), b"apply", b"bootstrap", b"cd '/requested'\r"] {
            assert_eq!(fixture.data.recv().await.unwrap(), expected);
        }
        assert!(channel.pending.iter().any(
            |message| matches!(message, ChannelMsg::Data{data} if data.starts_with(b"welcome"))
        ));
        drop(channel);
        fixture.forget(&acquired.session).await;
    });
}

#[test]
fn a_host_with_sh_but_incompatible_exec_quoting_opens_its_ordinary_shell() {
    check(async {
        let fixture = Fixture::new(Mode::BrokenPosixQuoting).await;
        let acquired = fixture.connect().await;
        let (channel, _) =
            open_shell(&acquired, size(), None, None, &Events::default()).await.unwrap();
        assert!(channel.identity_input.is_none(), "unsupported startup must not run POSIX code");
        assert!(channel.pending.iter().any(
            |message| matches!(message, ChannelMsg::Data { data } if data.starts_with(b"welcome"))
        ));
        drop(channel);
        fixture.forget(&acquired.session).await;
    });
}

#[test]
fn gateway_with_a_frontend_pty_and_piped_asset_exec_opens_an_interactive_shell() {
    check(async {
        let fixture = Fixture::new(Mode::NoAssetExecTty).await;
        let acquired = fixture.connect().await;
        let (channel, _) =
            open_shell(&acquired, size(), None, None, &Events::default()).await.unwrap();
        assert!(channel.identity_input.is_none());
        assert!(channel.pending.iter().any(
            |message| matches!(message, ChannelMsg::Data { data } if data.starts_with(b"welcome"))
        ));
        drop(channel);
        fixture.forget(&acquired.session).await;
    });
}

#[test]
fn cancellation_stops_startup_before_a_shell_exists() {
    check(async {
        let (sender, receiver) = std::sync::mpsc::channel();
        let (_input, mut cancellation) = input_bridge(receiver);
        let events = Events::default();
        let terminal = terminal(&events);
        sender.send(Msg::Shutdown).unwrap();
        drive(std::future::pending(), &mut cancellation, &terminal, &events).await;
        assert_eq!(events.exits.load(std::sync::atomic::Ordering::Relaxed), 1);
        assert!(events.stages.lock().unwrap().is_empty());
    });
}

#[test]
fn handshake_budget_excludes_interactive_host_confirmation() {
    check(async {
        let handshake = Handshake::default();
        let operation = async {
            assert!(
                handshake
                    .confirm(async {
                        tokio::time::sleep(Duration::from_millis(100)).await;
                        true
                    })
                    .await
            );
            Ok(())
        };
        handshake.connect_with_budget(operation, Duration::from_millis(30)).await.unwrap();
    });
}

#[test]
fn cancelled_handshake_cannot_leave_a_pending_host_prompt() {
    check(async {
        let handshake = Handshake::default();
        {
            let connection = handshake.connect(std::future::pending::<Result<(), russh::Error>>());
            tokio::pin!(connection);
            tokio::select! {
                _ = &mut connection => panic!("handshake must still be waiting"),
                _ = tokio::time::sleep(Duration::from_millis(10)) => {},
            }
        }
        assert!(!handshake.confirm(std::future::pending()).await);
    });
}

#[test]
fn rejected_pty_and_shell_do_not_become_ready() {
    check(async {
        for mode in [Mode::RejectPty, Mode::RejectShell] {
            let fixture = Fixture::new(mode).await;
            let acquired = fixture.connect().await;
            let events = Events::default();
            let result = open_shell(&acquired, size(), None, None, &events).await;
            assert!(result.is_err());
            assert!(
                !events.stages.lock().unwrap().iter().any(|stage| matches!(stage, SshStage::Ready))
            );
            fixture.forget(&acquired.session).await;
        }
    });
}

#[test]
fn shell_confirmation_preserves_early_output_and_remote_directory() {
    check(async {
        let mut fixture = Fixture::new(Mode::Open).await;
        let acquired = fixture.connect().await;
        let (channel, _) =
            open_shell(&acquired, size(), Some("/srv/Team's App "), None, &Events::default())
                .await
                .unwrap();
        assert!(channel.pending.iter().any(
            |message| matches!(message, ChannelMsg::Data { data } if data.starts_with(b"welcome"))
        ));
        let command = fixture.data.recv().await.unwrap();
        assert_eq!(command, b"cd '/srv/Team'\\''s App '\r");
        drop(channel);
        fixture.forget(&acquired.session).await;
    });
}

#[test]
fn ssh_grid_previews_preserve_alternate_screen_until_pty_resize() {
    use pebrel_terminal::index::{Column, Line};

    let events = Events::default();
    let terminal = terminal(&events);
    let mut stream = StreamProcessor::default();
    let narrow = WindowSize { num_cols: 40, num_lines: 12, ..size() };
    stream.resize(size());
    stream.feed(&mut terminal.lock(), &events, b"\x1b[?1049h\x1b[24;79HS\x1b[1;23r");

    // A preview does not send window-change. Output still uses the old PTY
    // coordinates, and returning to the original viewport gets no redraw.
    resize_grid(&terminal, &mut stream, &events, size(), Some(narrow));
    stream.feed(&mut terminal.lock(), &events, b"\x1b[23;1Hlog\x1bD");
    resize_grid(&terminal, &mut stream, &events, size(), Some(size()));
    assert_eq!(terminal.lock().grid()[Line(21)][Column(0)].c, 'l');
    assert_eq!(terminal.lock().grid()[Line(23)][Column(78)].c, 'S');
    stream.feed(&mut terminal.lock(), &events, b"\x1b[S");
    assert_eq!(terminal.lock().grid()[Line(23)][Column(78)].c, 'S');

    resize_grid(&terminal, &mut stream, &events, narrow, None);
    resize_grid(&terminal, &mut stream, &events, narrow, Some(size()));
    let term = terminal.lock();
    assert_eq!((term.columns(), term.screen_lines()), (40, 12));
}

#[test]
fn ssh_primary_preview_can_return_to_pty_size_after_entering_alternate_screen() {
    let events = Events::default();
    let terminal = terminal(&events);
    let mut stream = StreamProcessor::default();
    let preview = WindowSize { num_cols: 100, num_lines: 30, ..size() };
    resize_grid(&terminal, &mut stream, &events, size(), Some(preview));
    assert_eq!(terminal.lock().columns(), 100);
    stream.feed(&mut terminal.lock(), &events, b"\x1b[?1049h");
    resize_grid(&terminal, &mut stream, &events, size(), Some(size()));
    let term = terminal.lock();
    assert_eq!((term.columns(), term.screen_lines()), (80, 24));
}

#[test]
fn ssh_alternate_first_frame_uses_pty_coordinates_during_primary_preview() {
    use pebrel_terminal::index::{Column, Line};

    let frame = b"\x1b[?1049h\x1b[24;79HS\x1b[1;23r\x1b[23;1Hlog\x1bD";
    for chunk_size in [1, 7, frame.len()] {
        let events = Events::default();
        let terminal = terminal(&events);
        let mut stream = StreamProcessor::default();
        stream.resize(size());
        let narrow = WindowSize { num_cols: 40, num_lines: 12, ..size() };
        resize_grid(&terminal, &mut stream, &events, size(), Some(narrow));
        assert_eq!(terminal.lock().columns(), 40);

        // The first repaint can follow DECSET 1049 in the same SSH packet.
        for chunk in frame.chunks(chunk_size) {
            stream.feed(&mut terminal.lock(), &events, chunk);
        }
        {
            let term = terminal.lock();
            assert_eq!((term.columns(), term.screen_lines()), (80, 24));
            assert_eq!(term.grid()[Line(21)][Column(0)].c, 'l');
            assert_eq!(term.grid()[Line(23)][Column(78)].c, 'S');
        }

        resize_grid(&terminal, &mut stream, &events, size(), Some(size()));
        stream.feed(&mut terminal.lock(), &events, b"\x1b[S");
        assert_eq!(terminal.lock().grid()[Line(23)][Column(78)].c, 'S');
    }
}

#[test]
fn ssh_committed_preview_is_not_undone_on_alternate_entry() {
    let events = Events::default();
    let terminal = terminal(&events);
    let mut stream = StreamProcessor::default();
    let narrow = WindowSize { num_cols: 40, num_lines: 12, ..size() };
    resize_grid(&terminal, &mut stream, &events, size(), Some(narrow));
    resize_grid(&terminal, &mut stream, &events, narrow, None);
    stream.feed(&mut terminal.lock(), &events, b"\x1b[?1049h");
    let term = terminal.lock();
    assert_eq!((term.columns(), term.screen_lines()), (40, 12));
}

#[test]
fn ssh_resize_updates_grid_and_remote_pty() {
    check(async {
        let mut fixture = Fixture::new(Mode::Open).await;
        let acquired = fixture.connect().await;
        let events = Events::default();
        let terminal = terminal(&events);
        let (mut channel, token) =
            open_shell(&acquired, size(), None, None, &events).await.unwrap();
        let (input_tx, mut input) = mpsc::unbounded_channel();
        let pump_terminal = Arc::clone(&terminal);
        let pump_events = events.clone();
        let mut running = tokio::spawn(async move {
            pump(&mut channel, token, size(), &pump_terminal, &pump_events, &mut input).await
        });

        let grid_size = WindowSize { num_cols: 100, num_lines: 30, ..size() };
        input_tx.send(Msg::ResizeGrid(grid_size)).unwrap();
        tokio::time::timeout(Duration::from_secs(1), async {
            loop {
                let dimensions = {
                    let terminal = terminal.lock();
                    (terminal.columns(), terminal.screen_lines())
                };
                if dimensions == (100, 30) {
                    break;
                }
                tokio::task::yield_now().await;
            }
        })
        .await
        .expect("SSH grid-only resize was not applied");

        let remote_size = WindowSize { num_cols: 132, num_lines: 40, ..size() };
        input_tx.send(Msg::Resize(remote_size)).unwrap();
        let observed = tokio::select! {
            observed = fixture.window_changes.recv() => observed.expect("SSH server stopped before window change"),
            result = &mut running => panic!("SSH pump stopped before window change: {result:?}"),
        };
        assert_eq!(observed.num_cols, remote_size.num_cols);
        assert_eq!(observed.num_lines, remote_size.num_lines);
        assert_eq!(observed.cell_width, remote_size.cell_width);
        assert_eq!(observed.cell_height, remote_size.cell_height);
        let dimensions = {
            let terminal = terminal.lock();
            (terminal.columns(), terminal.screen_lines())
        };
        assert_eq!(dimensions, (132, 40));

        input_tx.send(Msg::Shutdown).unwrap();
        assert!(running.await.unwrap().is_ok());
        fixture.forget(&acquired.session).await;
    });
}

fn first_row(terminal: &FairMutex<Term<Events>>) -> String {
    use pebrel_terminal::index::{Column, Line};
    let terminal = terminal.lock();
    (0..terminal.columns())
        .map(|column| terminal.grid()[Line(0)][Column(column)].c)
        .collect::<String>()
        .trim_end()
        .to_owned()
}

#[test]
fn ssh_delayed_synchronized_redraw_keeps_the_complete_screen_visible() {
    check(async {
        let mut fixture = Fixture::new(Mode::EchoOutput).await;
        let acquired = fixture.connect().await;
        let (wake_tx, mut wakes) = mpsc::unbounded_channel();
        let (reply_tx, mut replies) = mpsc::unbounded_channel();
        let events =
            Events { wakeups: Some(wake_tx), replies: Some(reply_tx), ..Default::default() };
        let terminal = terminal(&events);
        let (mut channel, token) =
            open_shell(&acquired, size(), None, None, &events).await.unwrap();
        let (input_tx, mut input) = mpsc::unbounded_channel();
        let pump_terminal = Arc::clone(&terminal);
        let pump_events = events.clone();
        let running = tokio::spawn(async move {
            pump(&mut channel, token, size(), &pump_terminal, &pump_events, &mut input).await
        });
        wakes.recv().await.unwrap(); // Initial shell output.

        // CSI 16 t is answered during feed even when VTE holds the frame. On this
        // single-thread runtime the batch finishes before the test can read the reply.
        let mut echo = async |bytes: &[u8]| {
            let packet = [bytes, b"\x1b[16t"].concat();
            input_tx.send(Msg::Input(packet.clone().into())).unwrap();
            assert_eq!(fixture.data.recv().await.unwrap(), packet);
            assert!(matches!(
                replies.recv().await,
                Some(Msg::Input(reply)) if reply.as_ref() == b"\x1b[6;16;8t"
            ));
        };
        echo(b"\x1b[2J\x1b[HCOMPLETE\x1b[?2026h").await;
        wakes.try_recv().expect("visible prefix");
        assert_eq!(first_row(&terminal), "COMPLETE");
        echo(b"\x1b[HEARLY HISTORY").await;
        // Exercise a gap longer than VTE's default with no SSH I/O outstanding.
        tokio::time::pause();
        assert!(tokio::time::timeout(Duration::from_millis(300), wakes.recv()).await.is_err());
        tokio::time::resume();
        assert_eq!(first_row(&terminal), "COMPLETE", "an incomplete remote redraw became visible");

        // Holding a display frame must not hold keyboard input behind it.
        echo(b"key").await;
        assert!(wakes.is_empty());
        assert_eq!(first_row(&terminal), "COMPLETE");

        echo(b"\x1b[2J\x1b[HLATEST\x1b[?2026l\x1b[?2026h").await;
        wakes.try_recv().expect("completed frame before the next synchronized update");
        assert_eq!(first_row(&terminal), "LATEST");
        echo(b"\x1b[2J\x1b[HRECOVERED").await;
        assert!(wakes.is_empty());
        assert_eq!(first_row(&terminal), "LATEST");
        // A silent peer that omits the end marker cannot freeze the pane.
        tokio::time::pause();
        tokio::time::timeout(Duration::from_secs(2), wakes.recv()).await.unwrap().unwrap();
        tokio::time::resume();
        assert_eq!(first_row(&terminal), "RECOVERED");
        input_tx.send(Msg::Shutdown).unwrap();
        assert!(running.await.unwrap().is_ok());
        fixture.forget(&acquired.session).await;
    });
}

#[test]
fn ssh_sync_deadline_drains_one_ready_batch_before_expiring_the_frame() {
    use pebrel_terminal::index::{Column, Line};

    check(async {
        let fixture = Fixture::new(Mode::Open).await;
        let acquired = fixture.connect().await;
        let mut channel = open_pty(&acquired.session, size()).await.unwrap();
        let (wake_tx, wakes) = mpsc::unbounded_channel();
        let events = Events { wakeups: Some(wake_tx), ..Default::default() };
        let terminal = terminal(&events);
        let mut stream = StreamProcessor::default();
        stream.feed(&mut terminal.lock(), &events, b"OLD\x1b[?2026h\rPART");
        let deadline = stream.next_sync_timeout().unwrap();

        // Deliver the watchdog directly with a split end marker and a new frame already queued.
        channel.pending.extend([
            ChannelMsg::Data { data: b"\rDONE\x1b[?20".as_slice().into() },
            ChannelMsg::ExtendedData { data: b"26l\x1b[?2026h\rNEXT".as_slice().into(), ext: 1 },
            ChannelMsg::Eof,
            ChannelMsg::ExitStatus { exit_status: 0 },
        ]);
        handle_sync_deadline(&mut channel, &mut stream, &terminal, &events, deadline);
        assert_eq!(wakes.len(), 1, "the watchdog published the partial redraw");
        assert_eq!(terminal.lock().grid()[Line(0)][Column(0)].c, 'D');
        let next = stream.next_sync_timeout().expect("the next frame must stay buffered");

        // A control at the head must stay there, without deferring the next timeout.
        handle_sync_deadline(&mut channel, &mut stream, &terminal, &events, next);
        assert_eq!(terminal.lock().grid()[Line(0)][Column(0)].c, 'N');
        assert!(matches!(channel.pending.pop_front(), Some(ChannelMsg::Eof)));
        assert!(matches!(channel.pending.pop_front(), Some(ChannelMsg::ExitStatus { .. })));

        // A begin without an end renews VTE's timer but does not replace the frame.
        stream.feed(&mut terminal.lock(), &events, b"\x1b[?2026h\rFIRST");
        let deadline = stream.next_sync_timeout().unwrap();
        channel.pending.extend([
            ChannelMsg::Data { data: b"\x1b[?2026h\rRENEW".as_slice().into() },
            ChannelMsg::Eof,
        ]);
        handle_sync_deadline(&mut channel, &mut stream, &terminal, &events, deadline);
        assert!(stream.next_sync_timeout().is_none());
        assert_eq!(first_row(&terminal), "RENEW");
        assert!(matches!(channel.pending.pop_front(), Some(ChannelMsg::Eof)));

        stream.feed(&mut terminal.lock(), &events, b"\x1b[?2026h\rBUSY");
        let deadline = stream.next_sync_timeout().unwrap();
        channel
            .pending
            .extend((0..129).map(|_| ChannelMsg::Data { data: b"\r".as_slice().into() }));
        handle_sync_deadline(&mut channel, &mut stream, &terminal, &events, deadline);
        assert_eq!(channel.pending.len(), 1, "the watchdog drained more than one batch");
        assert!(stream.next_sync_timeout().is_none());
        assert_eq!(terminal.lock().grid()[Line(0)][Column(0)].c, 'B');
        fixture.forget(&acquired.session).await;
    });
}

#[test]
fn ssh_unfinished_synchronized_output_is_preserved_on_exit_disconnect_and_shutdown() {
    check(async {
        for ending in [Some(b'\x04'), Some(b'\x03'), None] {
            let mut fixture = Fixture::new(Mode::EchoOutput).await;
            let acquired = fixture.connect().await;
            let (wake_tx, mut wakes) = mpsc::unbounded_channel();
            let events = Events { wakeups: Some(wake_tx), ..Default::default() };
            let terminal = terminal(&events);
            let (mut channel, token) =
                open_shell(&acquired, size(), None, None, &events).await.unwrap();
            let (input_tx, mut input) = mpsc::unbounded_channel();
            let pump_terminal = Arc::clone(&terminal);
            let pump_events = events.clone();
            let running = tokio::spawn(async move {
                pump(&mut channel, token, size(), &pump_terminal, &pump_events, &mut input).await
            });
            wakes.recv().await.unwrap();
            let frame = b"\x1b[2J\x1b[HBEFORE\x1b[?2026h\x1b[2J\x1b[HFINAL OUTPUT";
            input_tx.send(Msg::Input(frame.to_vec().into())).unwrap();
            assert_eq!(fixture.data.recv().await.unwrap(), frame);
            wakes.recv().await.expect("visible prefix before the unfinished frame");
            assert_eq!(first_row(&terminal), "BEFORE");
            input_tx
                .send(ending.map_or(Msg::Shutdown, |byte| Msg::Input(vec![byte].into())))
                .unwrap();
            let result = running.await.unwrap();
            assert_eq!(result.is_ok(), ending != Some(b'\x03'));
            assert_eq!(wakes.len(), 1, "flush the unfinished frame once on {ending:?}");
            assert_eq!(first_row(&terminal), "FINAL OUTPUT");
            fixture.forget(&acquired.session).await;
        }
    });
}

#[test]
fn ssh_repeated_mid_frame_packets_do_not_wake_until_commit() {
    check(async {
        let fixture = Fixture::new(Mode::Open).await;
        let acquired = fixture.connect().await;
        let (wake_tx, mut wakes) = mpsc::unbounded_channel();
        let events = Events { wakeups: Some(wake_tx), ..Default::default() };
        let terminal = terminal(&events);
        let (mut channel, token) =
            open_shell(&acquired, size(), None, None, &events).await.unwrap();
        channel.identity_input = Some(resume::IdentityInput::new(&token, channel.identity.clone()));
        // Keep each call a distinct batch, independent of socket scheduling.
        channel.pending = VecDeque::from([ChannelMsg::Eof]);
        let mut stream = StreamProcessor::default();
        let mut feed = |message| {
            feed_ready_output(&mut channel, message, &mut stream, &terminal, &events);
            (stream.sync_bytes_count(), stream.next_sync_timeout())
        };
        let (held, deadline) = feed(ChannelMsg::Data { data: b"A\x1b[?2026h".as_slice().into() });
        assert_eq!(held, 0);
        assert!(deadline.is_some());
        wakes.try_recv().expect("visible A");

        // The split startup identity is stripped before VTE sees the single held byte.
        let prefix = format!("\x1ePEBREL_PTY_{token}=");
        assert_eq!(feed(ChannelMsg::Data { data: prefix.into_bytes().into() }), (0, deadline));
        let suffix = ChannelMsg::Data { data: b"/dev/pts/7:42\x1fB".as_slice().into() };
        assert_eq!(feed(suffix), (1, deadline));
        for i in 0..32 {
            let message = if i % 2 == 0 {
                ChannelMsg::Data { data: b"x".as_slice().into() }
            } else {
                ChannelMsg::ExtendedData { data: b"y".as_slice().into(), ext: 1 }
            };
            assert_eq!(feed(message), (i + 2, deadline));
            assert_eq!(first_row(&terminal), "A");
        }
        assert_eq!(wakes.len(), 0, "filtered identity and 32 mid-frame packets");

        let end = ChannelMsg::ExtendedData { data: b"\x1b[?2026l".as_slice().into(), ext: 1 };
        assert_eq!(feed(end), (0, None));
        assert_eq!(wakes.len(), 1);
        assert_eq!(first_row(&terminal), format!("AB{}", "xy".repeat(16)));
        assert!(matches!(channel.pending.front(), Some(ChannelMsg::Eof)));
        fixture.forget(&acquired.session).await;
    });
}

#[test]
fn ssh_committed_output_wakes_once_before_a_held_image_in_the_same_batch() {
    use pebrel_terminal::index::{Column, Line};

    check(async {
        let fixture = Fixture::new(Mode::Open).await;
        let acquired = fixture.connect().await;
        let (wake_tx, mut wakes) = mpsc::unbounded_channel();
        let events = Events { wakeups: Some(wake_tx), ..Default::default() };
        let terminal = terminal(&events);
        let (mut channel, _) = open_shell(&acquired, size(), None, None, &events).await.unwrap();
        let mut stream = StreamProcessor::default();
        stream.resize(size());
        let image_at = |row| terminal.lock().grid()[Line(row)][Column(0)].image().is_some();
        let mut batch = |first, tail| {
            channel.pending = VecDeque::from([tail, ChannelMsg::Eof]);
            feed_ready_output(&mut channel, first, &mut stream, &terminal, &events);
            wakes.try_recv().expect("committed bytes before the held SIXEL image");
            assert!(wakes.is_empty());
        };

        // The injected image marker makes the held tail larger than the wire batch.
        batch(
            ChannelMsg::Data { data: b"A\x1b[?2026h".as_slice().into() },
            ChannelMsg::ExtendedData { data: b"\x1b[2;1H\x1bPq~\x1b\\".as_slice().into(), ext: 1 },
        );
        assert_eq!(first_row(&terminal), "A");
        assert!(!image_at(1));
        batch(
            ChannelMsg::ExtendedData { data: b"\x1b[?2026l\x1b[?2026h".as_slice().into(), ext: 1 },
            ChannelMsg::Data { data: b"\x1b[5;1H\x1bPq~\x1b\\".as_slice().into() },
        );
        assert!(image_at(1));
        assert!(!image_at(4));

        let end = ChannelMsg::Data { data: b"\x1b[?2026l".as_slice().into() };
        feed_ready_output(&mut channel, end, &mut stream, &terminal, &events);
        assert_eq!(wakes.len(), 1);
        assert!(image_at(4));
        fixture.forget(&acquired.session).await;
    });
}

#[test]
fn ssh_queued_unmarked_redraw_publishes_once_and_preserves_split_text() {
    check(async {
        let fixture = Fixture::new(Mode::Open).await;
        let acquired = fixture.connect().await;
        let (wake_tx, mut wakes) = mpsc::unbounded_channel();
        let events = Events { wakeups: Some(wake_tx), ..Default::default() };
        let terminal = terminal(&events);
        let (mut channel, token) =
            open_shell(&acquired, size(), None, None, &events).await.unwrap();
        channel.pending.clear();
        // An already received redraw has no frame markers. Packet boundaries
        // must not each trigger a separate display update or alter UTF-8/VT order.
        for row in 0..100 {
            channel.pending.push_back(ChannelMsg::Data {
                data: format!("\r\nEARLY HISTORY {row:03}").into_bytes().into(),
            });
        }
        let final_frame = "\x1b[2J\x1b[HLATEST 中文".as_bytes();
        for bytes in final_frame.chunks(3) {
            channel.pending.push_back(ChannelMsg::ExtendedData { data: bytes.into(), ext: 1 });
        }
        let (input_tx, mut input) = mpsc::unbounded_channel();
        input_tx.send(Msg::Shutdown).unwrap();
        pump(&mut channel, token, size(), &terminal, &events, &mut input).await.unwrap();
        let mut wakeups = 0;
        while wakes.try_recv().is_ok() {
            wakeups += 1;
        }
        assert_eq!(wakeups, 1, "one queued redraw produced {wakeups} display updates");
        let row = first_row(&terminal);
        assert!(row.starts_with("LATEST 中 文"), "{row:?}");
        fixture.forget(&acquired.session).await;
    });
}

#[test]
fn ssh_output_batches_yield_at_control_messages_and_work_limits() {
    check(async {
        let fixture = Fixture::new(Mode::Open).await;
        let acquired = fixture.connect().await;
        let events = Events::default();
        let terminal = terminal(&events);
        let (mut channel, _) = open_shell(&acquired, size(), None, None, &events).await.unwrap();
        let mut stream = StreamProcessor::default();

        for count in [1usize, 127, 128, 256] {
            channel.pending =
                (0..count).map(|_| ChannelMsg::Data { data: b"x".as_slice().into() }).collect();
            channel.pending.push_back(ChannelMsg::Eof);
            channel.pending.push_back(ChannelMsg::ExitStatus { exit_status: 0 });
            let first = channel.pending.pop_front().unwrap();
            feed_ready_output(&mut channel, first, &mut stream, &terminal, &events);
            let remaining_data = count.saturating_sub(128);
            assert_eq!(channel.pending.len(), remaining_data + 2);
            if remaining_data == 0 {
                assert!(matches!(channel.next_message().await, Some(ChannelMsg::Eof)));
                assert!(matches!(
                    channel.next_message().await,
                    Some(ChannelMsg::ExitStatus { .. })
                ));
            }
        }

        channel.pending =
            (0..8).map(|_| ChannelMsg::Data { data: vec![b'\r'; 32 * 1024].into() }).collect();
        let first = channel.pending.pop_front().unwrap();
        feed_ready_output(&mut channel, first, &mut stream, &terminal, &events);
        assert_eq!(channel.pending.len(), 6, "large packets must yield at the byte budget");
        fixture.forget(&acquired.session).await;
    });
}

#[test]
fn unexpected_disconnect_preserves_pane_but_explicit_exit_closes_it() {
    check(async {
        for mode in [Mode::DropWithoutStatus, Mode::ExitAfterEof] {
            let fixture = Fixture::new(mode).await;
            let acquired = fixture.connect().await;
            let events = Events::default();
            let terminal = terminal(&events);
            let (mut channel, token) =
                open_shell(&acquired, size(), None, None, &events).await.unwrap();
            let (_input_tx, mut input) = mpsc::unbounded_channel();
            let result = pump(&mut channel, token, size(), &terminal, &events, &mut input).await;
            assert_eq!(result.is_ok(), mode == Mode::ExitAfterEof);
            finish(result, &terminal, &events);
            assert_eq!(
                events.exits.load(std::sync::atomic::Ordering::Relaxed),
                usize::from(mode == Mode::ExitAfterEof)
            );
            assert_eq!(
                events
                    .stages
                    .lock()
                    .unwrap()
                    .iter()
                    .any(|stage| matches!(stage, SshStage::Failed(_))),
                mode == Mode::DropWithoutStatus
            );
            fixture.forget(&acquired.session).await;
        }
    });
}

#[test]
fn hung_channel_does_not_lock_reuse_and_fresh_connection_can_retry() {
    check(async {
        let fixture = Fixture::new(Mode::HangFirstConnection).await;
        let acquired = fixture.connect().await;
        let events = Events::default();
        let opening = open_shell_with_budget(
            &acquired,
            size(),
            None,
            None,
            &events,
            Duration::from_millis(100),
            true,
        );
        let reuse = async {
            tokio::time::sleep(Duration::from_millis(20)).await;
            let reused = fixture.connect().await;
            assert!(Arc::ptr_eq(&reused.session, &acquired.session));
        };
        let (result, ()) = tokio::join!(opening, reuse);
        assert!(result.is_err());
        fixture.forget(&acquired.session).await;
        let replacement = fixture.connect().await;
        assert!(!Arc::ptr_eq(&replacement.session, &acquired.session));
        let (channel, _) = open_shell(&replacement, size(), None, None, &events).await.unwrap();
        assert!(!super::super::evict_pooled_session(&replacement.key, &acquired.session).await);
        let reused = fixture.connect().await;
        assert!(Arc::ptr_eq(&reused.session, &replacement.session));
        drop(channel);
        fixture.forget(&replacement.session).await;
    });
}

#[test]
fn completion_metadata_uses_authenticated_channels_and_closes_cancelled_queries() {
    check(async {
        use crate::completion::{Cancellation, Session as CompletionSession};
        use crate::display::{CompletionStyle, SuggestEnv};
        let mut fixture = Fixture::new(Mode::CompletionMetadata).await;
        let destination = fixture.route.destination.original.clone();
        assert!(
            super::super::completion::read(
                &destination,
                "probe",
                &[],
                Duration::from_secs(1),
                1024,
                &|| false
            )
            .await
            .is_err()
        );
        let acquired = fixture.connect().await;
        let target = destination.clone();
        let captured = super::super::completion::capture(&destination).await.unwrap();
        {
            let mut pool = super::super::connection_pool().lock().await;
            let entry = pool.remove(&fixture.route.pool_key()).unwrap();
            pool.insert(
                fixture.route.pool_key(),
                super::super::PooledSession::new(entry.session, entry.destination),
            );
            pool.insert(
                "completion-ambiguous-fixture".into(),
                super::super::PooledSession::new(acquired.session.clone(), destination.clone()),
            );
        }
        assert!(
            super::super::completion::capture(&destination).await.is_err(),
            "ambiguous authenticated routes cannot be guessed"
        );
        assert!(
            !super::super::completion::read_connection(
                &captured,
                "probe",
                &[],
                Duration::from_secs(1),
                1024,
                &|| false
            )
            .await
            .unwrap()
            .is_empty(),
            "a captured query retains its original transport"
        );
        super::super::connection_pool().lock().await.remove("completion-ambiguous-fixture");
        let replacement = super::super::completion::capture(&destination).await.unwrap();
        assert_ne!(
            captured.key(),
            replacement.key(),
            "connection generations cannot share a metadata cache key"
        );
        tokio::task::spawn_blocking(move || {
            let session = CompletionSession::default();
            let env = SuggestEnv::Ssh { destination: target };
            for (line, suffix) in [
                ("git switch feature/gue", "st"),
                ("npm run gue", "st-task"),
                ("npm -w app run work", "space-task"),
            ] {
                let result = session
                    .request(
                        "/remote".into(),
                        env.clone(),
                        line.into(),
                        CompletionStyle::Popup,
                        None,
                    )
                    .calculate(&Cancellation::default());
                assert_eq!(
                    result.completion_items.first().map(|item| item.insert.as_str()),
                    Some(suffix),
                    "{line}"
                );
            }
        })
        .await
        .unwrap();
        let stopped = std::sync::atomic::AtomicBool::new(false);
        let cancel = async {
            tokio::time::sleep(Duration::from_millis(30)).await;
            stopped.store(true, std::sync::atomic::Ordering::Relaxed);
        };
        let is_stopped = || stopped.load(std::sync::atomic::Ordering::Relaxed);
        let query = super::super::completion::read(
            &destination,
            "hang",
            &[],
            Duration::from_secs(1),
            1024,
            &is_stopped,
        );
        let (result, _) = tokio::join!(query, cancel);
        assert!(result.is_err());
        assert!(!acquired.session.is_closed(), "cancel only the owned metadata channel");
        let bytes = super::super::completion::read(
            &destination,
            "probe",
            &[],
            Duration::from_secs(1),
            1024,
            &|| false,
        )
        .await
        .unwrap();
        assert!(!bytes.is_empty());
        let mut closed = 0;
        while let Ok(event) = fixture.data.try_recv() {
            if event == b"closed" {
                closed += 1;
            }
        }
        assert!(closed >= 4, "completed and cancelled query channels close");
        fixture.forget(&acquired.session).await;
    });
}

#[test]
#[ignore = "requires an owned loopback sshd fixture in PEBREL_COMPLETION_SSH_FIXTURE"]
fn completion_real_ssh_git_and_project_scripts_end_to_end() {
    check(async {
        use crate::completion::{Cancellation, Session as CompletionSession};
        use crate::display::{CompletionStyle, SuggestEnv};
        let path = std::env::var_os("PEBREL_COMPLETION_SSH_FIXTURE").expect("owned fixture");
        let fixture: serde_json::Value =
            serde_json::from_slice(&std::fs::read(path).unwrap()).unwrap();
        let destination = fixture["destination"].as_str().unwrap().to_owned();
        let cwd = fixture["cwd"].as_str().unwrap().to_owned();
        let mut profile = crate::ssh_profiles::SshProfiles::default().for_destination(&destination);
        profile.auth = crate::ssh_profiles::SshAuthMode::PublicKey;
        profile.private_keys = vec![fixture["key"].as_str().unwrap().into()];
        let route = ResolvedRoute {
            destination: SshDestination::parse(&destination).unwrap(),
            profile,
            transport: RouteTransport::Direct,
            known_hosts_path: Some(fixture["known_hosts"].as_str().unwrap().into()),
        };
        let acquired =
            authenticated_route(&route, None::<&NoopSshEventHost>, false, false).await.unwrap();
        let target = destination.clone();
        let project = cwd.clone();
        tokio::task::spawn_blocking(move || {
            let session = CompletionSession::default();
            let env = SuggestEnv::Ssh { destination: target };
            for style in [CompletionStyle::Inline, CompletionStyle::Popup, CompletionStyle::Hybrid]
            {
                for (line, expected) in [
                    ("git switch feature/gue", "git switch feature/guest"),
                    ("npm run gue", "npm run guest-task"),
                    ("npm -w app run work", "npm -w app run workspace-task"),
                ] {
                    let result = session
                        .request(project.clone(), env.clone(), line.into(), style, None)
                        .calculate(&Cancellation::default());
                    let edit = if style == CompletionStyle::Popup {
                        result.completion_items.first().unwrap()
                    } else {
                        result.suggestion_edit.as_ref().unwrap()
                    };
                    let head: String =
                        line.chars().take(line.chars().count() - edit.replace_chars).collect();
                    assert_eq!(format!("{head}{}", edit.insert), expected, "{style:?}");
                }
            }
        })
        .await
        .unwrap();
        let quote = |text: &str| format!("'{}'", text.replace('\'', "'\\''"));
        let before = format!(
            "test ! -e {} && test ! -e {}",
            quote(&format!("{cwd}/.qa-guest")),
            quote(&format!("{cwd}/.qa-workspace"))
        );
        super::super::completion::read(
            &destination,
            &before,
            &[],
            Duration::from_secs(2),
            8192,
            &|| false,
        )
        .await
        .unwrap();
        let execute = format!(
            "cd -- {} && git switch feature/guest && npm run guest-task && npm -w app run workspace-task",
            quote(&cwd)
        );
        super::super::completion::read(
            &destination,
            &execute,
            &[],
            Duration::from_secs(5),
            8192,
            &|| false,
        )
        .await
        .unwrap();
        let after = format!(
            "test -f {} && test -f {}",
            quote(&format!("{cwd}/.qa-guest")),
            quote(&format!("{cwd}/.qa-workspace"))
        );
        super::super::completion::read(
            &destination,
            &after,
            &[],
            Duration::from_secs(2),
            8192,
            &|| false,
        )
        .await
        .unwrap();
        super::super::evict_pooled_session(&route.pool_key(), &acquired.session).await;
    });
}

#[test]
fn ssh_echo_keeps_draining_while_a_large_input_waits_for_window_space() {
    check(async {
        let mut fixture = Fixture::new(Mode::BackpressuredEcho).await;
        let acquired = fixture.connect().await;
        let (sender, mut input) = mpsc::unbounded_channel();
        let events = Events::default();
        let terminal = terminal(&events);
        let (mut channel, token) =
            open_shell(&acquired, size(), None, None, &events).await.unwrap();
        let bytes = b"echo remains responsive\r\n".repeat(20_000);
        sender.send(Msg::Input(bytes.clone().into())).unwrap();
        let exchange = async {
            let mut received = Vec::with_capacity(bytes.len());
            while received.len() < bytes.len() {
                received.extend(fixture.data.recv().await.unwrap());
            }
            assert_eq!(received, bytes);
            sender.send(Msg::Input(vec![4].into())).unwrap();
        };
        let (result, ()) = tokio::join!(
            pump(&mut channel, token, size(), &terminal, &events, &mut input),
            exchange,
        );
        result.unwrap();
        fixture.forget(&acquired.session).await;
    });
}

mod keepalive;
mod max_sessions;
mod sftp;

#[test]
fn shell_only_gateways_receive_terminal_input_on_their_first_channel() {
    check(async {
        for mode in [Mode::SingleSessionGateway, Mode::DisconnectOnExec] {
            let mut fixture = Fixture::new(mode).await;
            let (acquired, mut shell, _) =
                connect_shell(&fixture.route, size(), None, None, &Events::default())
                    .await
                    .unwrap();
            assert!(shell.identity_input.is_none());
            assert!(!shell.allows_auxiliary_channels);
            let (_scope, pane) = super::super::pane_connection::PaneConnectionScope::new(
                &acquired.session,
                shell.allows_auxiliary_channels,
            );
            assert!(!pane.allows_auxiliary_channels());
            assert!(super::super::completion::Connection::from_pane(&pane).is_none());
            assert!(pane.open_sftp().await.is_err());
            assert!(pane.capture(b"must not execute").await.is_err());
            assert!(super::super::pool::cached(&acquired.key).await.is_none());
            if mode == Mode::DisconnectOnExec {
                assert_eq!(fixture.data.recv().await.unwrap(), b"forbidden-exec");
            }
            shell.data_bytes(b"pwd\r".to_vec()).await.unwrap();
            assert_eq!(fixture.data.recv().await.unwrap(), b"pwd\r");
            loop {
                let message = shell.next_message().await.expect("gateway closed the shell");
                if matches!(message, ChannelMsg::Data { data } if &data[..] == b"pwd\r") {
                    break;
                }
            }
            shell.finish().await.unwrap();
            fixture.forget(&acquired.session).await;
        }
    });
}

#[test]
fn ordinary_shells_with_an_extra_channel_still_learn_the_host_icon() {
    check(async {
        for mode in [Mode::BrokenPosixQuoting, Mode::RejectIntegration] {
            let fixture = Fixture::new(mode).await;
            let (icons, mut received) = mpsc::unbounded_channel();
            let events = Events { icons: Some(icons), ..Default::default() };
            let (acquired, mut shell, _) =
                connect_shell(&fixture.route, size(), None, None, &events).await.unwrap();
            assert!(shell.identity_input.is_none());
            assert!(Arc::ptr_eq(&fixture.connect().await.session, &acquired.session));
            let profiles = fixture._directory.path().join("ssh_profiles.json");
            let probe = super::super::remote_os::learn_while_connected(
                &profiles,
                &fixture.route.destination.original,
                &acquired.session,
                shell.allows_auxiliary_channels,
                &events,
            );
            tokio::select! {
                never = probe => match never {},
                icon = received.recv() => assert_eq!(icon, Some(Some("debian".to_owned()))),
            }
            shell.finish().await.unwrap();
            fixture.forget(&acquired.session).await;
        }
    });
}

#[test]
fn concurrent_cold_panes_keep_their_channels_and_publish_only_a_ready_transport() {
    check(async {
        let mut fixture = Fixture::new(Mode::HangFirstConnection).await;
        let events = Events::default();
        let mut opening = Box::pin(connect_shell(&fixture.route, size(), None, None, &events));
        tokio::select! {
            _ = &mut opening => panic!("first PTY is still pending"),
            event = fixture.data.recv() => assert_eq!(event.unwrap(), b"channel-pending"),
        }
        let key = fixture.route.pool_key();
        assert!(super::super::pool::cached(&key).await.is_none());
        let (second, mut second_shell, _) =
            connect_shell(&fixture.route, size(), None, None, &events).await.unwrap();
        assert!(Arc::ptr_eq(&fixture.connect().await.session, &second.session));
        fixture.channel_gate.add_permits(1);
        let (first, mut first_shell, _) = opening.await.unwrap();
        assert!(!Arc::ptr_eq(&first.session, &second.session));
        assert!(Arc::ptr_eq(&fixture.connect().await.session, &second.session));
        first_shell.data_bytes(b"first".to_vec()).await.unwrap();
        assert_eq!(fixture.data.recv().await.unwrap(), b"first");
        second_shell.data_bytes(b"second".to_vec()).await.unwrap();
        assert_eq!(fixture.data.recv().await.unwrap(), b"second");
        first_shell.finish().await.unwrap();
        second_shell.finish().await.unwrap();
        fixture.forget(&second.session).await;
    });
}
