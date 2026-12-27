//! Sockets. The session knows only the two traits, so that tests can put a network of their own under it.

use std::io;
use std::net::{Ipv4Addr, SocketAddrV4, UdpSocket};

/// Port of the race (0x433100). The registry's `Port Number` is not used for it.
pub const GAME_PORT: u16 = 2300;
/// Port for the search of sessions in the LAN.
pub const SEARCH_PORT: u16 = 4097;
/// Bytes that a receiver takes of a datagram (0x43389f). A longer one is an error.
pub const LONGEST: usize = 0x318;

/// An open UDP port. Nothing waits.
pub trait Socket {
    /// Sends a datagram; false when that failed.
    fn send(&mut self, data: &[u8], to: SocketAddrV4) -> bool;
    /// The next datagram that has come, or `None`: also after an error, as the original.
    fn receive(&mut self) -> Option<(Vec<u8>, SocketAddrV4)>;
}

/// The network of this computer.
pub trait Network {
    /// Opens a port, 0 = any free one.
    fn open(&mut self, port: u16) -> io::Result<Box<dyn Socket>>;
    /// A socket that only talks to one address.
    fn connect(&mut self, to: SocketAddrV4) -> io::Result<Box<dyn Socket>>;
    /// Where to ask all computers of the LAN (0x7512f0).
    fn broadcast(&self) -> Ipv4Addr;
    /// The address of a computer from a number or a name (inet_addr, then gethostbyname).
    fn resolve(&mut self, name: &str) -> Option<Ipv4Addr>;
}

/// The operating system's UDP.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Udp {
    /// Address of the interface to use; unspecified = all.
    pub address: Ipv4Addr,
    /// Where LAN SEARCH may ask. `None`: what the original does. It asks x.x.x.255 without having asked the system for the right to do so
    /// (SO_BROADCAST; setsockopt is not among the exe's imports), the system refuses, and nobody is found.
    pub broadcast: Option<Ipv4Addr>,
}

impl Default for Udp {
    /// All interfaces.
    fn default() -> Self {
        Self {
            address: Ipv4Addr::UNSPECIFIED,
            broadcast: None,
        }
    }
}

struct Port(UdpSocket);

impl Socket for Port {
    fn send(&mut self, data: &[u8], to: SocketAddrV4) -> bool {
        self.0.send_to(data, to).is_ok_and(|n| n == data.len())
    }
    fn receive(&mut self) -> Option<(Vec<u8>, SocketAddrV4)> {
        // one more, to tell what is too long
        let mut buffer = [0; LONGEST + 1];
        let (length, from) = self.0.recv_from(&mut buffer).ok()?;
        let std::net::SocketAddr::V4(from) = from else {
            return None;
        };
        (1..=LONGEST)
            .contains(&length)
            .then(|| (buffer[..length].to_vec(), from))
    }
}

struct Connected(UdpSocket, SocketAddrV4);

impl Socket for Connected {
    fn send(&mut self, data: &[u8], _: SocketAddrV4) -> bool {
        self.0.send(data).is_ok_and(|n| n == data.len())
    }
    fn receive(&mut self) -> Option<(Vec<u8>, SocketAddrV4)> {
        let mut buffer = [0; LONGEST + 1];
        let length = self.0.recv(&mut buffer).ok()?;
        (1..=LONGEST)
            .contains(&length)
            .then(|| (buffer[..length].to_vec(), self.1))
    }
}

impl Network for Udp {
    fn open(&mut self, port: u16) -> io::Result<Box<dyn Socket>> {
        let socket = UdpSocket::bind((self.address, port))?;
        socket.set_nonblocking(true)?;
        socket.set_broadcast(self.broadcast.is_some())?;
        Ok(Box::new(Port(socket)))
    }
    fn connect(&mut self, to: SocketAddrV4) -> io::Result<Box<dyn Socket>> {
        let socket = UdpSocket::bind((Ipv4Addr::UNSPECIFIED, 0))?;
        socket.connect(to)?;
        socket.set_nonblocking(true)?;
        Ok(Box::new(Connected(socket, to)))
    }
    fn broadcast(&self) -> Ipv4Addr {
        self.broadcast.unwrap_or(Ipv4Addr::BROADCAST)
    }
    fn resolve(&mut self, name: &str) -> Option<Ipv4Addr> {
        use std::net::{SocketAddr, ToSocketAddrs};
        let found = (name, 0).to_socket_addrs().ok()?;
        found.into_iter().find_map(|a| match a {
            SocketAddr::V4(a) => Some(*a.ip()),
            SocketAddr::V6(_) => None,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// LAN SEARCH of the original: the system refuses its question to all, so nobody hears it. The search goes on as if it had been sent.
    #[test]
    fn nobody_may_ask_all_unasked() {
        let mut network = Udp {
            address: Ipv4Addr::UNSPECIFIED,
            broadcast: None,
        };
        let mut socket = network.open(0).unwrap();
        let everybody = SocketAddrV4::new(network.broadcast(), SEARCH_PORT);
        assert!(!socket.send(&[0; 16], everybody));
    }
}
