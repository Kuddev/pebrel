use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

use super::*;

#[derive(Default)]
struct Connection {
    requests: AtomicUsize,
    closed: AtomicBool,
}

struct Listener {
    connection: Arc<Connection>,
    slot: Option<Arc<Reservation<Self>>>,
}

fn destination() -> SshDestination {
    let mut destination = SshDestination::parse("fixture@host.test").unwrap();
    destination.remote_forwards.push(RemoteForwardSpec {
        bind_address: "127.0.0.1".into(),
        bind_port: 7000,
        target_host: "target.test".into(),
        target_port: 3000,
    });
    destination
}

async fn open(
    registry: &Registry<Listener>,
    route: &str,
    destination: &SshDestination,
    connection: &Arc<Connection>,
) -> Vec<Arc<Listener>> {
    registry
        .acquire(
            route,
            destination,
            |owner| owner.connection.closed.load(Ordering::Relaxed),
            |_, slot| async move {
                connection.requests.fetch_add(1, Ordering::Relaxed);
                tokio::task::yield_now().await;
                Some(Listener { connection: connection.clone(), slot })
            },
        )
        .await
}

#[test]
fn dedicated_panes_retain_only_the_fixed_listener_until_last_release() {
    tokio::runtime::Builder::new_current_thread().build().unwrap().block_on(async {
        let registry = Registry::new();
        let mut destination = destination();
        let mut dynamic = destination.remote_forwards[0].clone();
        dynamic.bind_port = 0;
        destination.remote_forwards.push(dynamic);
        let a = Arc::new(Connection::default());
        let b = Arc::new(Connection::default());
        let (first, second) = tokio::join!(
            biased;
            open(&registry, "route", &destination, &a),
            open(&registry, "route", &destination, &b),
        );
        assert!(Arc::ptr_eq(&first[0], &second[0]));
        assert!(!Arc::ptr_eq(&first[1], &second[1]));
        assert!(Arc::ptr_eq(&second[1].connection, &b));
        assert_eq!(a.requests.load(Ordering::Relaxed), 2);
        assert_eq!(b.requests.load(Ordering::Relaxed), 1);
        let owner = Arc::downgrade(&a);
        let allocated = Arc::downgrade(&first[1]);
        drop((first, a));
        assert!(allocated.upgrade().is_none());
        assert!(owner.upgrade().is_some());
        drop(second);
        assert!(owner.upgrade().is_none());
        let next = open(&registry, "route", &destination, &b).await;
        assert!(Arc::ptr_eq(&next[0].connection, &b));
        assert_eq!(b.requests.load(Ordering::Relaxed), 3);
    });
}

#[test]
fn only_matching_live_routes_can_join_a_listener() {
    tokio::runtime::Builder::new_current_thread().build().unwrap().block_on(async {
        let registry = Registry::new();
        let destination = destination();
        let a = Arc::new(Connection::default());
        let b = Arc::new(Connection::default());
        let first = open(&registry, "route", &destination, &a).await;
        let other = open(&registry, "jump", &destination, &b).await;
        assert!(!Arc::ptr_eq(&first[0], &other[0]));
        let mut alias = destination.clone();
        alias.original = "another".into();
        let mut user = destination.clone();
        user.user = "different".into();
        let mut config = destination.clone();
        config.remote_forwards[0].target_port += 1;
        let mut added = destination.clone();
        let mut dynamic = added.remote_forwards[0].clone();
        dynamic.bind_port = 0;
        added.remote_forwards.push(dynamic);
        for changed in [alias, user, config, added] {
            let other = open(&registry, "route", &changed, &b).await;
            assert!(!Arc::ptr_eq(&first[0], &other[0]));
        }
        a.closed.store(true, Ordering::Relaxed);
        let replacement = open(&registry, "route", &destination, &b).await;
        assert!(Arc::ptr_eq(&replacement[0].connection, &b));
    });
}

#[test]
fn a_partial_rejection_retries_only_the_missing_rule() {
    tokio::runtime::Builder::new_current_thread().build().unwrap().block_on(async {
        let registry = Registry::new();
        let mut destination = destination();
        let mut extra = destination.remote_forwards[0].clone();
        extra.bind_port += 1;
        destination.remote_forwards.push(extra);
        let a = Arc::new(Connection::default());
        let b = Arc::new(Connection::default());
        let first = registry
            .acquire(
                "route",
                &destination,
                |_| false,
                |spec, slot| {
                    let connection = a.clone();
                    async move { (spec.bind_port == 7000).then_some(Listener { connection, slot }) }
                },
            )
            .await;
        let second = open(&registry, "route", &destination, &b).await;
        assert_eq!(first.len(), 1);
        assert!(Arc::ptr_eq(&first[0], &second[0]));
        assert!(Arc::ptr_eq(&second[1].connection, &b));
        assert_eq!(b.requests.load(Ordering::Relaxed), 1);
    });
}

#[test]
fn rejection_and_cleanup_wake_waiters_without_sharing_failure_or_rebinding_early() {
    tokio::runtime::Builder::new_current_thread().build().unwrap().block_on(async {
        let registry = Registry::<Listener>::new();
        let destination = destination();
        let b = Arc::new(Connection::default());
        let failed = registry.acquire(
            "route",
            &destination,
            |_| false,
            |_, _| async {
                tokio::task::yield_now().await;
                None
            },
        );
        let (failed, live) =
            tokio::join!(biased; failed, open(&registry, "route", &destination, &b));
        assert!(failed.is_empty());
        let cancelling = live[0].slot.clone().unwrap();
        drop(live);
        let reopen = open(&registry, "route", &destination, &b);
        tokio::pin!(reopen);
        tokio::select! {
            biased;
            _ = &mut reopen => panic!("rebound before cancellation finished"),
            _ = tokio::task::yield_now() => {},
        }
        assert_eq!(b.requests.load(Ordering::Relaxed), 1);
        drop(cancelling);
        assert_eq!(reopen.await.len(), 1);
        assert_eq!(b.requests.load(Ordering::Relaxed), 2);
    });
}
