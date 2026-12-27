//! Bind only the requested local socket; no interface scans or route changes.
use std::io;
use tokio::net::TcpSocket;

pub(super) fn socket(name: &str, ipv4: bool) -> io::Result<TcpSocket> {
    if name.is_empty() || name.contains('\0') {
        return Err(io::Error::new(io::ErrorKind::InvalidInput, "invalid SSH BindInterface"));
    }
    let socket = if ipv4 { TcpSocket::new_v4()? } else { TcpSocket::new_v6()? };
    select(&socket, name, ipv4)?;
    Ok(socket)
}

#[cfg(target_os = "linux")]
fn select(socket: &TcpSocket, name: &str, _: bool) -> io::Result<()> {
    if name.len() >= libc::IFNAMSIZ {
        return Err(io::Error::new(io::ErrorKind::InvalidInput, "SSH BindInterface too long"));
    }
    socket.bind_device(Some(name.as_bytes()))
}

#[cfg(target_os = "macos")]
fn select(socket: &TcpSocket, name: &str, ipv4: bool) -> io::Result<()> {
    use std::os::fd::AsRawFd;
    let name = std::ffi::CString::new(name)?;
    // SAFETY: the name is NUL-terminated; the socket and index outlive the call.
    let index = unsafe { libc::if_nametoindex(name.as_ptr()) };
    if index == 0 {
        return Err(io::Error::last_os_error());
    }
    let (level, option) = if ipv4 {
        (libc::IPPROTO_IP, libc::IP_BOUND_IF)
    } else {
        (libc::IPPROTO_IPV6, libc::IPV6_BOUND_IF)
    };
    let status = unsafe {
        libc::setsockopt(
            socket.as_raw_fd(),
            level,
            option,
            std::ptr::from_ref(&index).cast(),
            std::mem::size_of_val(&index) as libc::socklen_t,
        )
    };
    if status != 0 {
        return Err(io::Error::last_os_error());
    }
    Ok(())
}

#[cfg(windows)]
fn select(socket: &TcpSocket, name: &str, ipv4: bool) -> io::Result<()> {
    use std::os::windows::io::AsRawSocket;
    use windows_sys::Win32::NetworkManagement::IpHelper::{
        ConvertInterfaceAliasToLuid, ConvertInterfaceLuidToIndex, ConvertInterfaceNameToLuidW,
    };
    use windows_sys::Win32::NetworkManagement::Ndis::NET_LUID_LH;
    use windows_sys::Win32::Networking::WinSock::{
        IP_UNICAST_IF, IPPROTO_IP, IPPROTO_IPV6, IPV6_UNICAST_IF, SOCKET_ERROR, WSAGetLastError,
        setsockopt,
    };

    let name: Vec<u16> = name.encode_utf16().chain([0]).collect();
    let mut luid = NET_LUID_LH { Value: 0 };
    let mut index = 0;
    // SAFETY: the incoming name contains no embedded NUL, and each out pointer
    // refers to a live SDK value. An unknown name must not become index 0.
    unsafe {
        if ConvertInterfaceAliasToLuid(name.as_ptr(), &mut luid) != 0
            && ConvertInterfaceNameToLuidW(name.as_ptr(), &mut luid) != 0
        {
            return Err(io::Error::new(
                io::ErrorKind::AddrNotAvailable,
                "unknown SSH BindInterface",
            ));
        }
        let result = ConvertInterfaceLuidToIndex(&luid, &mut index);
        if result != 0 {
            return Err(io::Error::from_raw_os_error(result as i32));
        }
    }
    if index == 0 {
        return Err(io::ErrorKind::AddrNotAvailable.into());
    }
    // Winsock requires network byte order only for the IPv4 interface option.
    let (level, option, value) = if ipv4 {
        (IPPROTO_IP, IP_UNICAST_IF, index.to_be_bytes())
    } else {
        (IPPROTO_IPV6, IPV6_UNICAST_IF, index.to_ne_bytes())
    };
    // SAFETY: the socket is live and the option buffer is exactly one DWORD.
    unsafe {
        if setsockopt(
            socket.as_raw_socket() as _,
            level,
            option,
            value.as_ptr(),
            value.len() as i32,
        ) == SOCKET_ERROR
        {
            return Err(io::Error::from_raw_os_error(WSAGetLastError()));
        }
    }
    Ok(())
}

#[cfg(not(any(target_os = "linux", target_os = "macos", windows)))]
fn select(_: &TcpSocket, _: &str, _: bool) -> io::Result<()> {
    Err(io::ErrorKind::Unsupported.into())
}

#[cfg(test)]
mod tests {
    use super::super::{AddressFamily, SourceBinding, connect_with_family};
    use super::*;

    #[cfg(windows)]
    fn loopback() -> String {
        use windows_sys::Win32::NetworkManagement::IpHelper::{
            ConvertInterfaceIndexToLuid, ConvertInterfaceLuidToAlias,
        };
        use windows_sys::Win32::NetworkManagement::Ndis::NET_LUID_LH;
        let mut luid = NET_LUID_LH { Value: 0 };
        let mut alias = [0; 257];
        // SAFETY: index 1 is the Windows loopback. Query its localized alias.
        unsafe {
            assert_eq!(ConvertInterfaceIndexToLuid(1, &mut luid), 0);
            assert_eq!(ConvertInterfaceLuidToAlias(&luid, alias.as_mut_ptr(), alias.len()), 0);
        }
        String::from_utf16(&alias[..alias.iter().position(|c| *c == 0).unwrap()]).unwrap()
    }

    #[cfg(any(target_os = "macos", target_os = "linux"))]
    fn loopback() -> String {
        if cfg!(target_os = "macos") { "lo0".into() } else { "lo".into() }
    }

    #[test]
    #[cfg(any(target_os = "linux", target_os = "macos", windows))]
    fn named_loopback_works_but_an_invalid_interface_never_falls_back() {
        tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap().block_on(
            async {
                let name = loopback();
                let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
                let port = listener.local_addr().unwrap().port();
                for bad in ["", "pebrel-no-such-interface", "lo\0ignored"] {
                    let binding = SourceBinding::Interface(bad.into());
                    assert!(
                        connect_with_family("127.0.0.1", port, AddressFamily::Ipv4, Some(&binding))
                            .await
                            .is_err()
                    );
                }
                let binding = SourceBinding::Interface(name.clone());
                let stream =
                    connect_with_family("127.0.0.1", port, AddressFamily::Ipv4, Some(&binding))
                        .await
                        .unwrap();
                let (_, peer) = listener.accept().await.unwrap();
                assert_eq!(peer, stream.local_addr().unwrap());
                let _v6 = socket(&name, false).unwrap();
            },
        );
    }
}
