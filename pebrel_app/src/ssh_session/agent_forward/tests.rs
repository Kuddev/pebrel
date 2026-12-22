use super::*;

#[test]
fn only_a_live_shell_grants_forwarding_and_old_channels_stay_revoked() {
    let gate = Gate::default();
    assert!(gate.active().is_none());
    let owner = gate.enable();
    let old = gate.active().unwrap();
    assert!(old.has_changed().is_ok());
    drop(owner);
    assert!(gate.active().is_none());
    let replacement = gate.enable();
    assert!(gate.active().is_some());
    assert!(old.has_changed().is_err());
    drop(replacement);
    assert!(gate.active().is_none());
}

#[test]
fn relay_keeps_request_order_and_blocks_agent_management() {
    tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap().block_on(async {
        tokio::time::timeout(Duration::from_secs(3), async {
            // Deliberately tiny pipes split the frame header and body across reads.
            let (mut caller, remote) = tokio::io::duplex(3);
            let (mut fixture, local) = tokio::io::duplex(3);
            let task = tokio::spawn(relay(remote, local));
            let mut received = Vec::new();
            for request in [&[17, 0][..], &[19], &[22], &[27, 0], &[255]] {
                write_frame(&mut caller, request).await.unwrap();
                read_frame(&mut caller, &mut received).await.unwrap();
                assert_eq!(received, [5]);
            }
            for (request, response) in [(&[11][..], &[12, 0, 0, 0, 0][..]), (&[13, 42], &[5])] {
                write_frame(&mut caller, request).await.unwrap();
                read_frame(&mut fixture, &mut received).await.unwrap();
                assert_eq!(received, request);
                write_frame(&mut fixture, response).await.unwrap();
                read_frame(&mut caller, &mut received).await.unwrap();
                assert_eq!(received, response);
            }
            caller.shutdown().await.unwrap();
            assert_eq!(task.await.unwrap().unwrap_err().kind(), io::ErrorKind::UnexpectedEof);
        })
        .await
        .unwrap();
    });
}

#[test]
fn shell_drop_cancels_an_active_agent_request_without_waiting_for_a_reply() {
    tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap().block_on(async {
        tokio::time::timeout(Duration::from_secs(3), async {
            let gate = Gate::default();
            let owner = gate.enable();
            let (mut caller, remote) = tokio::io::duplex(32);
            let (mut fixture, local) = tokio::io::duplex(32);
            let task = tokio::spawn(relay_scoped(gate.active().unwrap(), remote, local));
            write_frame(&mut caller, &[11]).await.unwrap();
            let mut frame = Vec::new();
            read_frame(&mut fixture, &mut frame).await.unwrap();
            assert_eq!(frame, [11]);
            drop(owner);
            task.await.unwrap().unwrap();
            assert_eq!(fixture.read(&mut [0]).await.unwrap(), 0);
            assert_eq!(caller.read(&mut [0]).await.unwrap(), 0);
        })
        .await
        .unwrap();
    });
}

#[test]
fn a_request_at_the_idle_boundary_gets_a_fresh_reply_budget() {
    tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap().block_on(async {
        tokio::time::pause();
        let (mut caller, remote) = tokio::io::duplex(32);
        let (mut fixture, local) = tokio::io::duplex(32);
        let task = tokio::spawn(relay(remote, local));
        tokio::task::yield_now().await;
        tokio::time::advance(IDLE_TIMEOUT - Duration::from_secs(1)).await;
        write_frame(&mut caller, &[13, 42]).await.unwrap();
        let mut frame = Vec::new();
        read_frame(&mut fixture, &mut frame).await.unwrap();
        assert_eq!(frame, [13, 42]);
        tokio::time::advance(Duration::from_secs(3)).await;
        tokio::task::yield_now().await;
        write_frame(&mut fixture, &[5]).await.unwrap();
        read_frame(&mut caller, &mut frame).await.unwrap();
        assert_eq!(frame, [5]);
        tokio::time::advance(IDLE_TIMEOUT + Duration::from_secs(1)).await;
        assert_eq!(task.await.unwrap().unwrap_err().kind(), io::ErrorKind::TimedOut);
    });
}

#[test]
fn invalid_frame_lengths_are_rejected_before_allocating() {
    tokio::runtime::Builder::new_current_thread().build().unwrap().block_on(async {
        let mut frame = Vec::new();
        for n in [0, MAX_FRAME as u32 + 1, u32::MAX] {
            let bytes = n.to_be_bytes();
            let error = read_frame(&mut bytes.as_slice(), &mut frame).await.unwrap_err();
            assert_eq!(error.kind(), io::ErrorKind::InvalidData);
            assert_eq!(frame.capacity(), 0);
        }
    });
}
