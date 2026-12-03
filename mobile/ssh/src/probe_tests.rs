//! Loopback protocol checks: no user credential or external server is involved.
use std::sync::Arc;
use std::time::Duration;

use russh::server::{self, Msg};
use russh::{Channel, ChannelId};
use tokio::net::TcpListener;
use tokio::sync::{Notify, mpsc};
use zeroize::Zeroizing;

use crate::session::{self, Failure, Open, Options, Session, runtime};

struct Peer {
    executed: mpsc::UnboundedSender<String>,
}

impl server::Handler for Peer {
    type Error = russh::Error;

    async fn auth_none(&mut self, _: &str) -> Result<server::Auth, Self::Error> {
        Ok(server::Auth::Accept)
    }

    async fn channel_open_session(
        &mut self,
        _: Channel<Msg>,
        reply: server::ChannelOpenHandle,
        _: &mut server::Session,
    ) -> Result<(), Self::Error> {
        reply.accept().await;
        Ok(())
    }

    async fn exec_request(
        &mut self,
        channel: ChannelId,
        command: &[u8],
        session: &mut server::Session,
    ) -> Result<(), Self::Error> {
        session.channel_success(channel)?;
        let _ = self.executed.send(String::from_utf8(command.to_vec()).unwrap());
        // Hold both the terminal and discovery open. The protocol loop still answers pings.
        Ok(())
    }

    async fn data(
        &mut self,
        channel: ChannelId,
        bytes: &[u8],
        session: &mut server::Session,
    ) -> Result<(), Self::Error> {
        session.data(channel, bytes.to_vec())?;
        Ok(())
    }
}

struct Fixture {
    id: i64,
    owner: Arc<Session>,
    executed: mpsc::UnboundedReceiver<String>,
    blackhole: Arc<Notify>,
    blocked: Arc<Notify>,
    server: tokio::task::JoinHandle<()>,
    proxy: tokio::task::JoinHandle<()>,
}

impl Fixture {
    async fn new() -> Self {
        // Fixed synthetic seed exists only in this test process, never in a credential file.
        let key = russh::keys::PrivateKey::from(
            russh::keys::ssh_key::private::Ed25519Keypair::from_seed(&[7; 32]),
        );
        let fingerprint = key.fingerprint(russh::keys::ssh_key::HashAlg::Sha256).to_string();
        let config = Arc::new(server::Config {
            keys: vec![key],
            auth_rejection_time: Duration::ZERO,
            auth_rejection_time_initial: Some(Duration::ZERO),
            ..Default::default()
        });
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let server_address = listener.local_addr().unwrap();
        let (executed_tx, executed) = mpsc::unbounded_channel();
        let server = tokio::spawn(async move {
            let (socket, _) = listener.accept().await.unwrap();
            let running =
                server::run_stream(config, socket, Peer { executed: executed_tx }).await.unwrap();
            let _ = running.await;
        });
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = listener.local_addr().unwrap();
        let blackhole = Arc::new(Notify::new());
        let halt = blackhole.clone();
        let blocked = Arc::new(Notify::new());
        let stopped = blocked.clone();
        let proxy = tokio::spawn(async move {
            let (mut client, _) = listener.accept().await.unwrap();
            let mut peer = tokio::net::TcpStream::connect(server_address).await.unwrap();
            tokio::select! {
                _ = tokio::io::copy_bidirectional(&mut client, &mut peer) => return,
                _ = halt.notified() => {},
            }
            stopped.notify_one();
            // Keep both sockets open but carry no traffic, as after losing a mobile route.
            std::future::pending::<()>().await;
            drop((client, peer));
        });
        let id = session::start(Options {
            host: "127.0.0.1".into(),
            port: address.port(),
            user: "fixture".into(),
            password: Zeroizing::new(Vec::new()),
            private_key: Zeroizing::new(Vec::new()),
            fingerprint,
        })
        .unwrap();
        let owner = session::get(id).unwrap();
        loop {
            let event = owner.event().await.unwrap();
            if event == "connected" {
                break;
            }
            assert!(event.starts_with("stage:"), "Unexpected connection result: {event}");
        }
        owner.open(Open::Exec("terminal".into())).await.unwrap();
        Self { id, owner, executed, blackhole, blocked, server, proxy }
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        session::close(self.id);
        self.proxy.abort();
        self.server.abort();
    }
}

#[test]
fn real_ssh_ping_answers_while_discovery_is_still_running() {
    runtime().block_on(async {
        tokio::time::timeout(Duration::from_secs(15), async {
            let mut peer = Fixture::new().await;
            assert_eq!(peer.executed.recv().await.unwrap(), "terminal");
            let owner = peer.owner.clone();
            let discovery = tokio::spawn(async move { owner.query("slow-discovery".into()).await });
            assert_eq!(peer.executed.recv().await.unwrap(), "slow-discovery");
            tokio::time::timeout(Duration::from_secs(2), peer.owner.probe())
                .await
                .expect("A slow exec blocked protocol liveness")
                .unwrap();
            assert!(!discovery.is_finished());
            peer.owner.write(b"same terminal".to_vec()).await.unwrap();
            assert_eq!(peer.owner.read(false, 64).await.unwrap(), b"same terminal");
            assert!(!peer.owner.cancel.is_cancelled());
            discovery.abort();
        })
        .await
        .unwrap();
    });
}

#[test]
fn a_lost_route_times_out_and_a_closed_connection_cannot_acknowledge() {
    runtime().block_on(async {
        tokio::time::timeout(Duration::from_secs(15), async {
            let peer = Fixture::new().await;
            peer.owner.probe().await.unwrap();
            peer.blackhole.notify_one();
            peer.blocked.notified().await;
            assert_eq!(peer.owner.probe().await.unwrap_err(), Failure("TIMEOUT"));
            peer.owner.close();
            assert_eq!(peer.owner.probe().await.unwrap_err(), Failure("CLOSED"));
        })
        .await
        .unwrap();
    });
}
