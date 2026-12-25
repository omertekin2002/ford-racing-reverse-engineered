//! LAN SEARCH (netmat.c): one question to all computers of the LAN, one second for the answers.

use crate::session::{Attributes, Offer};
use crate::socket::{Network, SEARCH_PORT, Socket};
use crate::wire::{self, Datagram, Header, NO_SLOT, kind};
use fr3_base::r;
use std::io;
use std::net::SocketAddrV4;

/// A search lasts this long, s (0x434347).
const TIME: f32 = 1.0;
/// Sessions that the original has room for; the next one makes it crash.
const MOST_FOUND: usize = 15;

/// A session that has answered.
#[derive(Clone, Debug, PartialEq)]
pub struct Found {
    /// Where its race port is.
    pub address: SocketAddrV4,
    /// Its name, attributes and places.
    pub offer: Offer,
}

/// A search (0x178 bytes).
pub struct Search {
    /// Port 4097, while the search runs.
    answers: Option<Box<dyn Socket>>,
    time: f32,
    found: Vec<Found>,
}

impl Search {
    /// 0x433fe0: asks. Fails when another program has the port 4097: the original then stops with "Unable to start a network session search".
    pub fn start(network: &mut dyn Network) -> io::Result<Self> {
        let answers = network.open(SEARCH_PORT)?;
        let mut questions = network.open(0)?;
        let question = Datagram {
            header: Header {
                system: true,
                slot: NO_SLOT,
                kind: kind::SEARCH,
                parts: 1,
                ..Header::default()
            },
            data: Vec::new(),
        };
        questions.send(
            &question.to_bytes(),
            SocketAddrV4::new(network.broadcast(), SEARCH_PORT),
        );
        Ok(Self {
            answers: Some(answers),
            time: 0.0,
            found: Vec::new(),
        })
    }

    /// 0x4341b0, once per pass of the main loop.
    pub fn update(&mut self, dt: f32) {
        let Some(answers) = &mut self.answers else { return };
        self.time = (r(self.time) + dt).s();
        while let Some((data, from)) = answers.receive() {
            let answer = Datagram::from_bytes(&data).filter(|d| d.header.kind == kind::FOUND);
            if let Some(answer) = answer.filter(|_| self.found.len() < MOST_FOUND) {
                self.found.insert(0, read(&answer.data, from));
            }
        }
        if self.time > TIME {
            self.answers = None;
        }
    }

    /// The time is over.
    pub fn is_done(&self) -> bool {
        self.answers.is_none()
    }

    /// The sessions, the one that answered last first.
    pub fn found(&self) -> &[Found] {
        &self.found
    }
}

fn read(answer: &[u8], from: SocketAddrV4) -> Found {
    let attributes: Attributes = std::array::from_fn(|i| wire::i32_at(answer, 0x24 + 4 * i));
    Found {
        address: SocketAddrV4::new(*from.ip(), wire::u32_at(answer, 0) as u16),
        offer: Offer {
            name: wire::name_at(answer, 4),
            attributes,
            places: std::array::from_fn(|i| wire::i32_at(answer, 0x4c + 4 * i)),
        },
    }
}
