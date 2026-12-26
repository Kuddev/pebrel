//! A stalled address must not consume the whole SSH connection deadline.
use std::future::Future;
use std::io;
use std::net::SocketAddr;
use std::time::Duration;

use tokio::net::{TcpSocket, TcpStream};

mod interface;

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum SourceBinding {
    Address(String),
    Interface(String),
}

const ATTEMPT_DELAY: Duration = Duration::from_millis(250);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum AddressFamily {
    Any,
    Ipv4,
    Ipv6,
}

pub(crate) async fn connect(host: &str, port: u16) -> io::Result<TcpStream> {
    connect_with_family(host, port, AddressFamily::Any, None).await
}

pub(crate) async fn connect_with_family(
    host: &str,
    port: u16,
    family: AddressFamily,
    binding: Option<&SourceBinding>,
) -> io::Result<TcpStream> {
    let addresses = tokio::net::lookup_host((host, port)).await?;
    let mut addresses = select_addresses(addresses, family);
    let bind = match binding {
        None => return connect_resolved(addresses, TcpStream::connect).await,
        Some(SourceBinding::Interface(name)) => {
            return connect_resolved(addresses, |peer| {
                let socket = interface::socket(name, peer.is_ipv4());
                async move { socket?.connect(peer).await }
            })
            .await;
        },
        Some(SourceBinding::Address(address)) => address.as_str(),
    };

    // Resolve once within the same connection deadline. Do not let a stalled
    // or incompatible local address silently fall back to the default route.
    let sources: Vec<_> = tokio::net::lookup_host((bind, 0)).await?.collect();
    addresses.retain(|peer| sources.iter().any(|src| src.is_ipv4() == peer.is_ipv4()));
    if addresses.is_empty() {
        return Err(io::Error::new(
            io::ErrorKind::AddrNotAvailable,
            "no compatible SSH BindAddress",
        ));
    }
    connect_resolved(addresses, |peer| {
        let bound = bind_source(peer, &sources);
        async move { bound?.connect(peer).await }
    })
    .await
}

fn bind_source(peer: SocketAddr, sources: &[SocketAddr]) -> io::Result<TcpSocket> {
    let mut error = io::Error::from(io::ErrorKind::AddrNotAvailable);
    for &source in sources.iter().filter(|s| s.is_ipv4() == peer.is_ipv4()) {
        let socket = if source.is_ipv4() { TcpSocket::new_v4()? } else { TcpSocket::new_v6()? };
        match socket.bind(source) {
            Ok(()) => return Ok(socket),
            Err(err) => error = err,
        }
    }
    Err(error)
}

fn select_addresses(
    addresses: impl Iterator<Item = SocketAddr>,
    family: AddressFamily,
) -> Vec<SocketAddr> {
    match family {
        AddressFamily::Ipv4 => return addresses.filter(SocketAddr::is_ipv4).collect(),
        AddressFamily::Ipv6 => return addresses.filter(SocketAddr::is_ipv6).collect(),
        AddressFamily::Any => {},
    }
    let mut addresses = addresses.peekable();
    let first_v6 = addresses.peek().is_some_and(SocketAddr::is_ipv6);
    let (mut preferred, mut other): (std::collections::VecDeque<_>, _) =
        addresses.partition(|address| address.is_ipv6() == first_v6);
    let mut ordered = Vec::with_capacity(preferred.len() + other.len());
    while !preferred.is_empty() || !other.is_empty() {
        if let Some(address) = preferred.pop_front() {
            ordered.push(address);
        }
        if let Some(address) = other.pop_front() {
            ordered.push(address);
        }
    }
    ordered
}

async fn connect_resolved<T, F, Fut>(addresses: Vec<SocketAddr>, connect: F) -> io::Result<T>
where
    T: Send + 'static,
    F: Fn(SocketAddr) -> Fut,
    Fut: Future<Output = io::Result<T>> + Send + 'static,
{
    let mut error = io::Error::new(io::ErrorKind::AddrNotAvailable, "no TCP addresses resolved");
    let mut addresses = addresses.into_iter().peekable();
    let mut pending = tokio::task::JoinSet::new();
    let mut next_at = tokio::time::Instant::now();
    loop {
        if pending.is_empty() {
            let Some(address) = addresses.next() else { return Err(error) };
            pending.spawn(connect(address));
            next_at = tokio::time::Instant::now() + ATTEMPT_DELAY;
        }
        let completed = if addresses.peek().is_some() {
            tokio::time::timeout_at(next_at, pending.join_next()).await
        } else {
            Ok(pending.join_next().await)
        };
        match completed {
            Ok(Some(Ok(Ok(stream)))) => return Ok(stream),
            Ok(Some(Ok(Err(next)))) => error = next,
            Ok(Some(Err(next))) => error = io::Error::other(next),
            Ok(None) => {},
            Err(_) => {
                if let Some(address) = addresses.next() {
                    pending.spawn(connect(address));
                    next_at = tokio::time::Instant::now() + ATTEMPT_DELAY;
                }
            },
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::{
        Arc,
        atomic::{AtomicUsize, Ordering},
    };

    fn runtime() -> tokio::runtime::Runtime {
        tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .start_paused(true)
            .build()
            .unwrap()
    }

    #[test]
    fn later_address_connects_while_the_first_stalls_and_loser_is_cancelled() {
        struct Active(Arc<AtomicUsize>);
        impl Drop for Active {
            fn drop(&mut self) {
                self.0.fetch_sub(1, Ordering::SeqCst);
            }
        }
        runtime().block_on(async {
            let active = Arc::new(AtomicUsize::new(0));
            let connector = |address: SocketAddr| {
                let active = active.clone();
                async move {
                    active.fetch_add(1, Ordering::SeqCst);
                    let _active = Active(active);
                    if address.port() == 1 {
                        std::future::pending::<()>().await;
                    }
                    Ok(address.port())
                }
            };
            let start = tokio::time::Instant::now();
            let addresses = vec!["[::1]:1".parse().unwrap(), "127.0.0.1:2".parse().unwrap()];
            let connected = tokio::time::timeout(
                Duration::from_secs(1),
                connect_resolved(addresses, connector),
            )
            .await
            .unwrap()
            .unwrap();
            assert_eq!(connected, 2);
            assert_eq!(start.elapsed(), ATTEMPT_DELAY);
            tokio::task::yield_now().await;
            assert_eq!(active.load(Ordering::SeqCst), 0);
        });
    }

    #[test]
    fn failures_and_empty_dns_results_finish_without_waiting_for_stagger() {
        runtime().block_on(async {
            let addresses = vec!["[::1]:1".parse().unwrap(), "127.0.0.1:2".parse().unwrap()];
            let start = tokio::time::Instant::now();
            let error = connect_resolved(addresses, |_| async {
                Err::<(), _>(io::Error::from(io::ErrorKind::ConnectionRefused))
            })
            .await
            .unwrap_err();
            assert_eq!(error.kind(), io::ErrorKind::ConnectionRefused);
            assert_eq!(start.elapsed(), Duration::ZERO);
            let error = connect_resolved(Vec::new(), |_| async { Ok(()) }).await.unwrap_err();
            assert_eq!(error.kind(), io::ErrorKind::AddrNotAvailable);
        });
    }

    #[test]
    fn alternates_families_without_changing_the_resolvers_preference() {
        let addresses: Vec<SocketAddr> = ["[::1]:1", "[::1]:2", "127.0.0.1:3", "127.0.0.1:4"]
            .map(|value| value.parse().unwrap())
            .into();
        assert_eq!(
            select_addresses(addresses.into_iter(), AddressFamily::Any)
                .iter()
                .map(SocketAddr::port)
                .collect::<Vec<_>>(),
            [1, 3, 2, 4]
        );
    }

    #[test]
    fn explicit_family_keeps_resolver_order_without_cross_family_fallback() {
        let addresses: [SocketAddr; 4] = ["[::1]:1", "127.0.0.1:2", "127.0.0.1:3", "[::1]:4"]
            .map(|value| value.parse().unwrap());
        let [first_v6, first_v4, second_v4, second_v6] = addresses;
        assert_eq!(
            select_addresses(addresses.into_iter(), AddressFamily::Ipv4),
            [first_v4, second_v4]
        );
        assert_eq!(
            select_addresses(addresses.into_iter(), AddressFamily::Ipv6),
            [first_v6, second_v6]
        );
        assert!(select_addresses([first_v4].into_iter(), AddressFamily::Ipv6).is_empty());
    }

    #[test]
    fn local_bind_is_required_and_never_retried_unbound() {
        tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap().block_on(
            async {
                let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
                let port = listener.local_addr().unwrap().port();
                let wrong_family = SourceBinding::Address("::1".into());
                let mismatch =
                    connect_with_family("127.0.0.1", port, AddressFamily::Any, Some(&wrong_family))
                        .await;
                assert_eq!(mismatch.unwrap_err().kind(), io::ErrorKind::AddrNotAvailable);
                // Linux routes the whole loopback /8. Other platforms may require the alias
                // to be explicitly assigned, so there use the standard loopback address.
                let source = if cfg!(target_os = "linux") { "127.0.0.2" } else { "127.0.0.1" };
                let binding = SourceBinding::Address(source.into());
                let stream =
                    connect_with_family("localhost", port, AddressFamily::Any, Some(&binding))
                        .await
                        .unwrap();
                let (_, peer) = listener.accept().await.unwrap();
                assert_eq!(peer.ip().to_string(), source);
                assert_eq!(stream.local_addr().unwrap(), peer);
            },
        );
    }

    #[test]
    fn resolved_localhost_connects_to_a_real_ipv4_listener() {
        tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap().block_on(
            async {
                use tokio::io::{AsyncReadExt, AsyncWriteExt};
                let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
                let port = listener.local_addr().unwrap().port();
                let mut client =
                    tokio::time::timeout(Duration::from_secs(3), connect("localhost", port))
                        .await
                        .unwrap()
                        .unwrap();
                let (mut server, _) = listener.accept().await.unwrap();
                client.write_all(b"route").await.unwrap();
                let mut bytes = [0; 5];
                server.read_exact(&mut bytes).await.unwrap();
                assert_eq!(&bytes, b"route");
            },
        );
    }
}
