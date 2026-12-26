//! The interfaces of this computer for the network game, and which of them the original plays on (0x4330c0, 0x433120).

use std::net::Ipv4Addr;

/// The address of the interface to play on: the one that the registry names, if this computer has it, else the last one that is not loopback.
/// `wanted` is the registry's `Interface`, a number or the name of a computer. All interfaces when the computer has none.
pub fn choose(wanted: Option<&str>, own: &[Ipv4Addr], resolve: impl FnOnce(&str) -> Option<Ipv4Addr>) -> Ipv4Addr {
    let wanted = wanted.filter(|w| !w.is_empty()).and_then(resolve);
    let own_one = wanted.filter(|w| own.contains(w));
    own_one.or(own.last().copied()).unwrap_or(Ipv4Addr::UNSPECIFIED)
}

/// Addresses that are not loopback, in the order in which the system lists them (SIO_GET_INTERFACE_LIST).
#[cfg(windows)]
pub fn own() -> Vec<Ipv4Addr> {
    use std::os::windows::io::AsRawSocket;
    use windows_sys::Win32::Networking::WinSock::{IFF_LOOPBACK, INTERFACE_INFO, SOCKET, WSAIoctl};
    const SIO_GET_INTERFACE_LIST: u32 = 0x4004_747f;
    // SAFETY: a structure of numbers
    let mut list: [INTERFACE_INFO; 64] = unsafe { std::mem::zeroed() };
    let mut bytes = 0;
    let Ok(socket) = std::net::UdpSocket::bind((Ipv4Addr::UNSPECIFIED, 0)) else {
        return Vec::new();
    };
    // SAFETY: the socket is open, the list is as long as said and outlives the call, which is over when it returns
    let result = unsafe {
        WSAIoctl(
            socket.as_raw_socket() as SOCKET,
            SIO_GET_INTERFACE_LIST,
            std::ptr::null(),
            0,
            list.as_mut_ptr().cast(),
            size_of_val(&list) as u32,
            &mut bytes,
            std::ptr::null_mut(),
            None,
        )
    };
    if result != 0 {
        return Vec::new();
    }
    let found = &list[..bytes as usize / size_of::<INTERFACE_INFO>()];
    let outside = found.iter().filter(|i| i.iiFlags & IFF_LOOPBACK == 0);
    outside
        .map(|i| {
            // SAFETY: the list has addresses of IPv4 only, and any four bytes are a number
            let address = unsafe { i.iiAddress.AddressIn.sin_addr.S_un.S_addr };
            Ipv4Addr::from(address.to_ne_bytes())
        })
        .collect()
}

/// Addresses that are not loopback, in the order in which the system lists them.
#[cfg(not(windows))]
pub fn own() -> Vec<Ipv4Addr> {
    let all = if_addrs::get_if_addrs().unwrap_or_default();
    let outside = all.into_iter().filter(|i| !i.is_loopback());
    outside
        .filter_map(|i| match i.ip() {
            std::net::IpAddr::V4(address) => Some(address),
            std::net::IpAddr::V6(_) => None,
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_named_one_or_the_last() {
        let [a, b, c] = [1, 2, 3].map(|n| Ipv4Addr::new(10, 0, 0, n));
        let number = |name: &str| name.parse().ok();
        assert_eq!(choose(Some("10.0.0.1"), &[a, b], number), a);
        assert_eq!(choose(Some("10.0.0.3"), &[a, b], number), b);
        assert_eq!(choose(Some("HERE"), &[a, b, c], |_| Some(b)), b);
        assert_eq!(choose(Some("nobody"), &[a, b, c], |_| None), c);
        assert_eq!(choose(None, &[a, b, c], |_| Some(a)), c);
        assert_eq!(choose(Some(""), &[a, b, c], |_| Some(a)), c);
        assert_eq!(choose(None, &[], number), Ipv4Addr::UNSPECIFIED);
    }

    #[test]
    fn loopback_is_no_interface() {
        assert!(own().iter().all(|a| !a.is_loopback()));
    }
}
