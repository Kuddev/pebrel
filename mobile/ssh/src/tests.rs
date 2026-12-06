use std::time::Duration;

use crate::session::{self, Failure, Open, Session, runtime};

#[test]
fn cancellation_wakes_trust_events_reads_and_queued_open() {
    runtime().block_on(async {
        let (owner, _worker) = Session::new();
        let read_owner = owner.clone();
        let read = tokio::spawn(async move { read_owner.read(false, 1024).await });
        let open_owner = owner.clone();
        let open = tokio::spawn(async move { open_owner.open(Open::Exec("true".into())).await });
        let event_owner = owner.clone();
        let event = tokio::spawn(async move { event_owner.event().await });
        let files_owner = owner.clone();
        let probe_owner = owner.clone();
        let probe = tokio::spawn(async move { probe_owner.probe().await });
        let query_owner = owner.clone();
        let query = tokio::spawn(async move { query_owner.query("uname -s".into()).await });
        let files = tokio::spawn(async move {
            files_owner.sftp(crate::sftp::Request::List { path: ".".into(), cursor: None }).await
        });
        owner.close();
        tokio::time::timeout(Duration::from_secs(2), async {
            assert_eq!(read.await.unwrap().unwrap_err(), Failure("CLOSED"));
            assert_eq!(open.await.unwrap().unwrap_err(), Failure("CLOSED"));
            assert_eq!(event.await.unwrap().unwrap_err(), Failure("CLOSED"));
            assert_eq!(files.await.unwrap().unwrap_err(), Failure("CLOSED"));
            assert_eq!(query.await.unwrap().unwrap_err(), Failure("CLOSED"));
            assert_eq!(probe.await.unwrap().unwrap_err(), Failure("CLOSED"));
        })
        .await
        .unwrap();
    });
}

#[test]
fn sftp_requests_have_explicit_operations_and_bounded_utf8_paths_and_chunks() {
    use crate::sftp::parse;
    assert!(parse(r#"{"op":"list","path":"/项目/图片"}"#).is_ok());
    assert!(
        parse(r#"{"op":"rename","path":"/one","destination":"/two","revision":"123"}"#).is_ok()
    );
    assert!(parse(r#"{"op":"remove","path":"/one","revision":"123","recursive":true}"#).is_err());
    assert!(parse(r#"{"op":"list","path":"/one\u0000other"}"#).is_err());
    assert!(parse(&format!(r#"{{"op":"list","path":"{}"}}"#, "x".repeat(4097))).is_err());
    assert!(
        parse(&format!(
            r#"{{"op":"write","transfer":1,"offset":0,"data":"{}"}}"#,
            "x".repeat(50000)
        ))
        .is_err()
    );
}

#[test]
fn partial_reads_preserve_bytes_and_drain_before_exit() {
    runtime().block_on(async {
        let (owner, worker) = Session::new();
        worker.stdout.send(b"abcdef".to_vec()).await.unwrap();
        worker.stderr.send(b"error".to_vec()).await.unwrap();
        worker.outcome.send_replace(Some(Ok(7)));
        drop(worker);
        assert_eq!(owner.read(false, 2).await.unwrap(), b"ab");
        assert_eq!(owner.read(false, 8).await.unwrap(), b"cdef");
        assert_eq!(owner.read(true, 8).await.unwrap(), b"error");
        assert!(owner.read(false, 8).await.unwrap().is_empty());
        assert_eq!(owner.exit().await.unwrap(), 7);
    });
}

#[test]
fn closed_handle_is_rejected_without_accessing_memory() {
    session::close(-1);
    assert!(matches!(session::get(-1), Err(Failure("CLOSED"))));
    runtime().block_on(async {
        let (owner, _worker) = Session::new();
        assert_eq!(owner.query("x".repeat(8193)).await.unwrap_err(), Failure("INVALID_INPUT"));
        assert_eq!(owner.query("x\0y".into()).await.unwrap_err(), Failure("INVALID_INPUT"));
    });
}

#[test]
fn transport_failure_does_not_turn_into_successful_eof() {
    runtime().block_on(async {
        let (owner, worker) = Session::new();
        worker.stdout.send(b"last output".to_vec()).await.unwrap();
        worker.outcome.send_replace(Some(Err(Failure("NETWORK"))));
        drop(worker);
        assert_eq!(owner.read(false, 32).await.unwrap(), b"last output");
        assert_eq!(owner.read(false, 32).await.unwrap_err(), Failure("NETWORK"));
    });
}

#[test]
fn cancelling_key_exchange_closes_the_actual_socket() {
    use tokio::io::AsyncReadExt;
    use zeroize::Zeroizing;

    runtime().block_on(async {
        tokio::time::timeout(Duration::from_secs(5), async {
            let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
            let id = session::start(session::Options {
                host: "127.0.0.1".into(),
                port: listener.local_addr().unwrap().port(),
                user: "fixture".into(),
                password: Zeroizing::new(Vec::new()),
                private_key: Zeroizing::new(Vec::new()),
                fingerprint: String::new(),
            })
            .unwrap();
            let (mut peer, _) = listener.accept().await.unwrap();
            let mut bytes = [0u8; 256];
            // Receive the client's banner but never send a server banner. This
            // leaves connect_stream pending, before a russh Handle is returned.
            assert!(peer.read(&mut bytes).await.unwrap() > 0);
            session::close(id);
            assert!(matches!(session::get(id), Err(Failure("CLOSED"))));
            loop {
                match peer.read(&mut bytes).await {
                    Ok(0) => break,
                    Ok(_) => continue,
                    Err(error) if error.kind() == std::io::ErrorKind::ConnectionReset => break,
                    Err(error) => panic!("Unexpected loopback read failure: {error}"),
                }
            }
        })
        .await
        .expect("Cancellation left the KEX socket open");
    });
}

#[test]
fn liveness_bypasses_a_full_discovery_queue_and_keeps_the_terminal_open() {
    runtime().block_on(async {
        let (owner, mut worker) = Session::new();
        let query_owner = owner.clone();
        let query = tokio::spawn(async move { query_owner.query("slow-discovery".into()).await });
        while worker.queries.is_empty() {
            tokio::task::yield_now().await;
        }
        let probe_owner = owner.clone();
        let probe = tokio::spawn(async move { probe_owner.probe().await });
        // Do not consume discovery. The native health check must reach its own worker.
        let reply = tokio::time::timeout(Duration::from_secs(1), worker.probes.recv())
            .await
            .expect("Liveness queued behind discovery")
            .unwrap();
        reply.send(Ok(())).unwrap();
        assert_eq!(probe.await.unwrap(), Ok(()));
        assert!(!owner.cancel.is_cancelled());
        worker.stdout.send(b"shell still connected".to_vec()).await.unwrap();
        assert_eq!(owner.read(false, 64).await.unwrap(), b"shell still connected");
        let (_, reply) = worker.queries.recv().await.unwrap();
        reply.send(Ok("0\nfinished".into())).unwrap();
        assert_eq!(query.await.unwrap().unwrap(), "0\nfinished");
    });
}

#[test]
fn a_failed_probe_preserves_the_error_for_the_connection_owner() {
    runtime().block_on(async {
        let (owner, mut worker) = Session::new();
        let probe_owner = owner.clone();
        let probe = tokio::spawn(async move { probe_owner.probe().await });
        let reply = worker.probes.recv().await.unwrap();
        reply.send(Err(Failure("NETWORK"))).unwrap();
        assert_eq!(probe.await.unwrap(), Err(Failure("NETWORK")));
    });
}
