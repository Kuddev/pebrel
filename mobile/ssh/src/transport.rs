//! russh protocol ownership, explicit request acknowledgements and byte streams.
use std::sync::Arc;
use std::time::Duration;

use russh::{Channel, ChannelMsg, client};
use tokio::net::{TcpStream, lookup_host};
use tokio::sync::{mpsc, oneshot};
use tokio::time::timeout;
use zeroize::{Zeroize, Zeroizing};

use crate::session::{Command, Failure, Open, Options, Result, Session, Worker};

struct HostVerifier {
    owner: Arc<Session>,
    known: String,
    events: mpsc::Sender<String>,
}

impl client::Handler for HostVerifier {
    type Error = russh::Error;

    async fn check_server_key(
        &mut self,
        key: &russh::keys::ssh_key::PublicKey,
    ) -> std::result::Result<bool, Self::Error> {
        let fingerprint = key.fingerprint(russh::keys::ssh_key::HashAlg::Sha256).to_string();
        if !self.known.is_empty() {
            if self.known == fingerprint {
                return Ok(true);
            }
            *self.owner.identity_failure.lock().unwrap() = Some(Failure("HOST_KEY_CHANGED"));
            return Ok(false);
        }
        let (reply, wait) = oneshot::channel();
        *self.owner.trust.lock().unwrap() = Some(reply);
        let answer = tokio::select! {
            biased;
            _ = self.owner.cancel.cancelled() => Err(Failure("CLOSED")),
            result = timeout(Duration::from_secs(60), async {
                self.events.send(format!("verify:{fingerprint}")).await.map_err(|_| Failure("CLOSED"))?;
                wait.await.map_err(|_| Failure("CLOSED"))
            }) => result.map_err(|_| Failure("TIMEOUT")).and_then(|r| r),
        };
        let failure = match answer {
            Ok(true) => return Ok(true),
            Ok(false) => Failure("TRUST_REJECTED"),
            Err(error) => error,
        };
        *self.owner.identity_failure.lock().unwrap() = Some(failure);
        Ok(false)
    }
}

pub(crate) async fn run(owner: Arc<Session>, mut worker: Worker, options: Options) {
    let result = tokio::select! {
        biased;
        _ = owner.cancel.cancelled() => Err(Failure("CLOSED")),
        result = operate(&owner, &mut worker, options) => result,
    };
    // russh spawns its protocol reader during KEX. Dropping its Handle alone does
    // not stop it; shutdown also covers cancellation before connect_stream returns.
    owner.shutdown_socket();
    worker.outcome.send_replace(Some(result));
    if let Err(error) = result {
        let _ = worker.events.try_send(format!("error:{}", error.0));
    }
    // Dropping Worker closes output queues; readers can drain already received data.
}

async fn operate(owner: &Arc<Session>, worker: &mut Worker, mut options: Options) -> Result<i32> {
    worker.events.send("stage:NETWORK".into()).await.map_err(|_| Failure("CLOSED"))?;
    let mut client = connect(owner, &worker.events, &options).await?;
    worker.events.send("stage:AUTHENTICATING".into()).await.map_err(|_| Failure("CLOSED"))?;
    let password =
        Zeroizing::new(String::from_utf8(options.password.to_vec()).map_err(|_| Failure("AUTH"))?);
    options.password.zeroize();
    let auth = timeout(Duration::from_secs(15), async {
        if !options.private_key.is_empty() {
            let text = std::str::from_utf8(&options.private_key).map_err(|_| Failure("KEY"))?;
            let key = russh::keys::decode_secret_key(
                text,
                (!password.is_empty()).then_some(password.as_str()),
            )
            .map_err(|_| Failure("KEY"))?;
            options.private_key.zeroize();
            let hash = if key.algorithm().is_rsa() {
                client
                    .best_supported_rsa_hash()
                    .await?
                    .unwrap_or(Some(russh::keys::HashAlg::Sha512))
            } else {
                None
            };
            // 用户明确选择密钥时不再尝试密码，避免失败后改变认证语义。
            let key = russh::keys::PrivateKeyWithHashAlg::new(Arc::new(key), hash);
            return if client.authenticate_publickey(&options.user, key).await?.success() {
                Ok(())
            } else {
                Err(Failure("AUTH"))
            };
        }
        if client.authenticate_none(&options.user).await?.success() {
            return Ok(());
        }
        if !password.is_empty()
            && client.authenticate_password(&options.user, password.to_string()).await?.success()
        {
            Ok(())
        } else {
            Err(Failure("AUTH"))
        }
    })
    .await
    .map_err(|_| Failure("TIMEOUT"))?;
    drop(password);
    auth?;
    worker.events.send("connected".into()).await.map_err(|_| Failure("CLOSED"))?;
    let (mode, reply) = loop {
        match worker.commands.recv().await.ok_or(Failure("CLOSED"))? {
            Command::Open(mode, reply) => break (mode, reply),
            Command::Resize(_) => {},
        }
    };
    let shell = matches!(mode, Open::Shell(_) | Open::PtyExec(..));
    let opened = timeout(Duration::from_secs(15), open_channel(&client, mode))
        .await
        .map_err(|_| Failure("TIMEOUT"))
        .and_then(|r| r);
    let (channel, early) = match opened {
        Ok(opened) => {
            let _ = reply.send(Ok(()));
            opened
        },
        Err(error) => {
            let _ = reply.send(Err(error));
            return Err(error);
        },
    };
    let (mut reader, writer) = channel.split();
    let Worker { stdout, stderr, commands, input, sftp, queries, probes, .. } = worker;
    let receive = async {
        let mut status = -1;
        for message in early {
            if forward(message, shell, stdout, stderr, &mut status).await? {
                return Ok(status);
            }
        }
        loop {
            let message = reader.wait().await.ok_or(Failure("NETWORK"))?;
            if forward(message, shell, stdout, stderr, &mut status).await? {
                return Ok(status);
            }
        }
    };
    let transmit = async {
        loop {
            tokio::select! {
                bytes = input.recv() => writer.data_bytes(bytes.ok_or(Failure("CLOSED"))?).await?,
                command = commands.recv() => match command.ok_or(Failure("CLOSED"))? {
                    Command::Resize(size) if shell => {
                        writer.window_change(size.columns, size.rows, size.width, size.height).await?;
                    }
                    Command::Resize(_) => {}
                    Command::Open(_, reply) => { let _ = reply.send(Err(Failure("CHANNEL"))); }
                }
            }
        }
        #[allow(unreachable_code)]
        Ok::<i32, Failure>(-1)
    };
    // 文件请求与终端收发是独立 future；同一已认证连接另开子通道，不等待传输才处理按键。
    let files = crate::sftp::serve(&client, sftp);
    // 查询与终端、文件传输各有独立通道；探测输出不能混入 PTY 或阻塞键盘。
    let discovery = async {
        while let Some((command, mut reply)) = queries.recv().await {
            if !reply.is_closed() {
                let result = query(&client, command, &mut reply).await;
                let _ = reply.send(result);
            }
        }
        std::future::pending::<Result<i32>>().await
    };
    // A protocol round trip does not wait for shell startup, tmux or discovery exec channels.
    let liveness = async {
        while let Some(mut reply) = probes.recv().await {
            if !reply.is_closed() {
                let result = tokio::select! {
                    biased;
                    _ = reply.closed() => Err(Failure("CLOSED")),
                    result = client.send_ping() => result.map_err(Failure::from).and_then(|()| {
                        // russh also releases a pending ping when its protocol task exits.
                        if client.is_closed() { Err(Failure("NETWORK")) } else { Ok(()) }
                    }),
                };
                let _ = reply.send(result);
            }
        }
        std::future::pending::<Result<i32>>().await
    };
    let result = tokio::select! { result = receive => result, result = transmit => result,
    result = files => result, result = discovery => result, result = liveness => result };
    let _ = timeout(
        Duration::from_secs(1),
        client.disconnect(russh::Disconnect::ByApplication, "", ""),
    )
    .await;
    result
}

async fn query(
    client: &client::Handle<HostVerifier>,
    command: String,
    reply: &mut oneshot::Sender<Result<String>>,
) -> Result<String> {
    let mut channel = timeout(Duration::from_secs(4), client.channel_open_session())
        .await
        .map_err(|_| Failure("TIMEOUT"))??;
    let receive = async {
        channel.exec(true, command.into_bytes()).await?;
        let mut early = Vec::new();
        acknowledged(&mut channel, &mut early).await?;
        let mut output = Vec::new();
        let mut bytes = 0;
        let mut status = -1;
        let mut early = early.into_iter();
        loop {
            let message = match early.next() {
                Some(message) => message,
                None => channel.wait().await.ok_or(Failure("CHANNEL"))?,
            };
            // stderr 也计入预算，避免远端错误输出无限占用查询资源。
            bytes += message_size(&message);
            if bytes > 64 * 1024 {
                return Err(Failure("QUERY_LIMIT"));
            }
            match message {
                ChannelMsg::Data { data } => output.extend_from_slice(&data),
                ChannelMsg::ExitStatus { exit_status } => status = exit_status as i32,
                ChannelMsg::Close => break,
                _ => {},
            }
        }
        let stdout = String::from_utf8(output).map_err(|_| Failure("QUERY_ENCODING"))?;
        Ok(format!("{status}\n{stdout}"))
    };
    let result = tokio::select! {
        biased;
        _ = reply.closed() => Err(Failure("CLOSED")),
        result = timeout(Duration::from_secs(4), receive) =>
            result.map_err(|_| Failure("TIMEOUT")).and_then(|result| result),
    };
    let _ = timeout(Duration::from_secs(1), async {
        if result.is_err() {
            let _ = channel.signal(russh::Sig::TERM).await;
        }
        channel.close().await
    })
    .await;
    result
}

async fn connect(
    owner: &Arc<Session>,
    events: &mpsc::Sender<String>,
    options: &Options,
) -> Result<client::Handle<HostVerifier>> {
    let addresses =
        timeout(Duration::from_secs(15), lookup_host((options.host.as_str(), options.port)))
            .await
            .map_err(|_| Failure("TIMEOUT"))?
            .map_err(|_| Failure("UNKNOWN_HOST"))?
            .collect::<Vec<_>>();
    if addresses.is_empty() {
        return Err(Failure("UNKNOWN_HOST"));
    }
    let socket = timeout(Duration::from_secs(15), TcpStream::connect(addresses.as_slice()))
        .await
        .map_err(|_| Failure("TIMEOUT"))?
        .map_err(|e| {
            Failure(if e.kind() == std::io::ErrorKind::ConnectionRefused {
                "REFUSED"
            } else {
                "NETWORK"
            })
        })?;
    socket.set_nodelay(true).map_err(|_| Failure("NETWORK"))?;
    let socket = socket.into_std().map_err(|_| Failure("NETWORK"))?;
    *owner.socket.lock().unwrap() = Some(socket.try_clone().map_err(|_| Failure("NETWORK"))?);
    if owner.cancel.is_cancelled() {
        owner.shutdown_socket();
        return Err(Failure("CLOSED"));
    }
    let socket = TcpStream::from_std(socket).map_err(|_| Failure("NETWORK"))?;
    let config = Arc::new(client::Config {
        window_size: 4 * 1024 * 1024,
        maximum_packet_size: 32 * 1024,
        channel_buffer_size: 16,
        keepalive_interval: Some(Duration::from_secs(30)),
        keepalive_max: 3,
        nodelay: true,
        ..Default::default()
    });
    let handler = HostVerifier {
        owner: owner.clone(),
        known: options.fingerprint.clone(),
        events: events.clone(),
    };
    timeout(Duration::from_secs(90), client::connect_stream(config, socket, handler))
        .await
        .map_err(|_| Failure("TIMEOUT"))?
        .map_err(|error| owner.identity_failure.lock().unwrap().unwrap_or_else(|| error.into()))
}

async fn open_channel(
    client: &client::Handle<HostVerifier>,
    mode: Open,
) -> Result<(Channel<client::Msg>, Vec<ChannelMsg>)> {
    let mut channel = client.channel_open_session().await?;
    let mut early = Vec::new();
    let (size, command) = match mode {
        Open::Shell(size) => (Some(size), None),
        Open::PtyExec(size, command) => (Some(size), Some(command)),
        Open::Exec(command) => (None, Some(command)),
    };
    if let Some(size) = size {
        channel
            .request_pty(
                true,
                "xterm-256color",
                size.columns,
                size.rows,
                size.width,
                size.height,
                &[],
            )
            .await?;
        acknowledged(&mut channel, &mut early).await?;
    }
    match command {
        Some(command) => channel.exec(true, command.into_bytes()).await?,
        None => channel.request_shell(true).await?,
    }
    acknowledged(&mut channel, &mut early).await?;
    Ok((channel, early))
}

async fn acknowledged(
    channel: &mut Channel<client::Msg>,
    early: &mut Vec<ChannelMsg>,
) -> Result<()> {
    let mut bytes = early.iter().map(message_size).sum::<usize>();
    loop {
        match channel.wait().await {
            Some(ChannelMsg::Success) => return Ok(()),
            Some(ChannelMsg::Failure | ChannelMsg::Close) | None => return Err(Failure("CHANNEL")),
            Some(
                message @ (ChannelMsg::Data { .. }
                | ChannelMsg::ExtendedData { .. }
                | ChannelMsg::ExitStatus { .. }
                | ChannelMsg::Eof),
            ) => {
                bytes += message_size(&message);
                if bytes > 128 * 1024 || early.len() >= 64 {
                    return Err(Failure("CHANNEL"));
                }
                early.push(message);
            },
            _ => {},
        }
    }
}

fn message_size(message: &ChannelMsg) -> usize {
    match message {
        ChannelMsg::Data { data } | ChannelMsg::ExtendedData { data, .. } => data.len(),
        _ => 0,
    }
}

async fn forward(
    message: ChannelMsg,
    shell: bool,
    stdout: &mpsc::Sender<Vec<u8>>,
    stderr: &mpsc::Sender<Vec<u8>>,
    status: &mut i32,
) -> Result<bool> {
    let (bytes, destination) = match message {
        ChannelMsg::Data { data } => (data, stdout),
        ChannelMsg::ExtendedData { data, .. } => (data, if shell { stdout } else { stderr }),
        ChannelMsg::ExitStatus { exit_status } => {
            *status = exit_status as i32;
            return Ok(false);
        },
        ChannelMsg::Close => return Ok(true),
        _ => return Ok(false),
    };
    for chunk in bytes.chunks(16 * 1024) {
        destination.send(chunk.to_vec()).await.map_err(|_| Failure("CLOSED"))?;
    }
    Ok(false)
}
