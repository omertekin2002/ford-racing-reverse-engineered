//! One other computer of a session (0x2d4 bytes, netmac.c): the window of 32 datagrams under way, the order of the messages, resending.

use crate::wire::{Datagram, Header, NO_SLOT, PART, Window};
use fr3_base::r;
use std::collections::VecDeque;
use std::net::SocketAddrV4;

/// A datagram is sent again after this long, s; once a later one has arrived, after the second, then every 0.2 s (0x432610).
const RESEND: f32 = 1.0;
const RESEND_SOON: f32 = 0.1;
/// Two numbers of messages that are further apart than this lie on both sides of 255 | 0.
const HALF: i32 = 0x60;
/// Bytes that the game can hand over for one message (+0x274).
pub const OUTBOX: usize = 0x4000;

/// Stages of a computer (+4).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Stage {
    /// It has sent something, or it was asked to let this computer in.
    #[default]
    Known = 1,
    /// Member of the session.
    Joined = 2,
    /// To be taken off the list.
    Leaving = 3,
    /// Off the list, to be forgotten.
    Gone = 4,
}

/// A person at a computer; there is always one.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Player {
    /// Two words that nothing sets (+0x28, +0x34).
    pub words: [u32; 2],
    /// His name.
    pub name: String,
}

struct Sent {
    datagram: Datagram,
    /// +0x20.
    timer: f32,
    /// A later one has arrived (+0x28).
    overtaken: bool,
}

/// A computer.
#[derive(Default)]
pub struct Machine {
    /// Its number in the session (+0x104).
    pub id: i32,
    /// +4.
    pub stage: Stage,
    /// Its people (+0x2b8).
    pub players: Vec<Player>,
    /// Where it is (+0x124).
    pub address: Option<SocketAddrV4>,
    /// Time since something was sent to it (+0xc) and came from it (+0x10), s.
    pub quiet_out: f32,
    /// See `quiet_out`.
    pub quiet_in: f32,
    /// What the game wants to say in this pass (+0x27c).
    pub outbox: Vec<u8>,
    /// Number of the next message to it (+0x108).
    next_out: u8,
    /// Number and part of the next one from it (+0x10c, +0x110).
    next_in: (u8, u8),
    /// +0x144.
    window: Window,
    sent: [Option<Sent>; 32],
    arrived: [Option<Datagram>; 32],
    /// To be sent (+0x288).
    queue: VecDeque<Datagram>,
    /// Come in order (+0x294).
    ready: VecDeque<Datagram>,
    /// Come outside the window (+0x2a0).
    loose: VecDeque<Datagram>,
}

/// Sends one datagram; the bool says whether that worked.
pub type Send<'a> = &'a mut dyn FnMut(&[u8]) -> bool;

/// 0x431200 with 0x432b90: number `a` comes before `b`, or both are equal.
fn compare(a: u8, b: u8) -> std::cmp::Ordering {
    let (mut a, mut b) = (i32::from(a), i32::from(b));
    if (a - b).abs() > HALF {
        if a < b {
            a += 0x100;
        } else {
            b += 0x100;
        }
    }
    a.cmp(&b)
}

impl Machine {
    /// 0x4324a0.
    pub fn new() -> Self {
        Self {
            window: Window {
                released: 0xffff,
                ..Window::default()
            },
            ..Self::default()
        }
    }

    /// 0x430390: puts a message in the queue, in parts of 768 bytes. One that is not `reliable` goes outside the window.
    pub fn post(&mut self, system: bool, kind: u8, message: &[u8], reliable: bool) {
        let parts = message.len().div_ceil(PART).max(1);
        for i in 0..parts {
            let data = message.chunks(PART).nth(i).unwrap_or_default().to_vec();
            self.queue.push_back(Datagram {
                header: Header {
                    system,
                    // only a mark until it is sent
                    slot: reliable.into(),
                    length: data.len() as u16,
                    kind,
                    sequence: if reliable { self.next_out } else { 0 },
                    part: i as u8,
                    parts: parts as u8,
                    ..Header::default()
                },
                data,
            });
        }
        if reliable {
            self.next_out = self.next_out.wrapping_add(1);
        }
    }

    /// 0x430530: sends a message of the network layer at once and only once.
    pub fn send_now(&mut self, kind: u8, send: Send) {
        let header = Header {
            system: true,
            kind,
            parts: 1,
            ..Header::default()
        };
        self.transmit(
            Datagram {
                header,
                data: Vec::new(),
            },
            false,
            send,
        );
    }

    /// 0x430b00. The datagram back when all slots are under way.
    fn transmit(&mut self, mut datagram: Datagram, reliable: bool, send: Send) -> Option<Datagram> {
        let mut slot = NO_SLOT;
        if reliable {
            // 0x431340
            let taken = self.window.used | self.window.acknowledged;
            if taken == u32::MAX {
                return Some(datagram);
            }
            slot = taken.trailing_ones() as u16;
            self.window.used |= 1 << slot;
        }
        datagram.header.window = self.window;
        datagram.header.slot = slot;
        if send(&datagram.to_bytes()) {
            self.quiet_out = 0.0;
        }
        if reliable {
            self.sent[usize::from(slot)] = Some(Sent {
                datagram,
                timer: 0.0,
                overtaken: false,
            });
        }
        None
    }

    /// 0x431120: sends what waits, as far as there are slots. Returns how many datagrams still wait.
    pub fn flush(&mut self, send: Send) -> usize {
        while let Some(datagram) = self.queue.pop_front() {
            let reliable = datagram.header.slot == 1;
            if let Some(back) = self.transmit(datagram, reliable, send) {
                self.queue.push_front(back);
                break;
            }
        }
        self.queue.len()
    }

    /// 0x432610.
    pub fn resend(&mut self, dt: f32, send: Send) {
        for i in 0..32 {
            let Some(sent) = &mut self.sent[i] else { continue };
            sent.timer = (r(dt) + sent.timer).s();
            if !sent.overtaken && sent.timer > RESEND {
                sent.timer = 0.0;
            } else if sent.overtaken && sent.timer > RESEND_SOON {
                sent.timer = -RESEND_SOON;
            } else {
                continue;
            }
            sent.datagram.header.window = self.window;
            if send(&sent.datagram.to_bytes()) {
                self.quiet_out = 0.0;
            }
        }
    }

    /// A datagram has come from the computer: 0x4314b0 with its header, then it is kept by its slot. It is acknowledged only when the next one comes.
    pub fn arrive(&mut self, datagram: Datagram) {
        self.quiet_in = 0.0;
        self.acknowledge(&datagram.header.window);
        if datagram.header.slot == NO_SLOT {
            self.loose.push_back(datagram);
        } else {
            self.arrived[usize::from(datagram.header.slot)].get_or_insert(datagram);
        }
    }

    /// 0x4314b0.
    fn acknowledge(&mut self, theirs: &Window) {
        for i in 0..32 {
            let bit = 1 << i;
            let own = &mut self.window;
            if theirs.used & bit != 0 && own.received & bit == 0 {
                if self.arrived[i].is_some() {
                    own.received |= bit;
                    own.released &= !bit;
                }
            } else if theirs.acknowledged & bit != 0 && own.received & bit != 0 {
                let done = |d: &Datagram| {
                    let (sequence, part) = self.next_in;
                    let order = compare(d.header.sequence, sequence);
                    order.then(d.header.part.cmp(&part)).is_lt()
                };
                if self.arrived[i].as_ref().is_some_and(done) {
                    own.received &= !bit;
                    own.released |= bit;
                    self.arrived[i] = None;
                }
            }
            if theirs.received & bit != 0 && own.used & bit != 0 {
                own.used &= !bit;
                own.acknowledged |= bit;
                if let Some(sent) = self.sent[i].take() {
                    self.overtake(&sent.datagram.header);
                }
            } else if theirs.released & bit != 0 && own.acknowledged & bit != 0 {
                own.acknowledged &= !bit;
            }
        }
    }

    /// 0x432b90: what was sent before an arrived datagram and has not arrived is probably lost.
    fn overtake(&mut self, arrived: &Header) {
        for sent in self.sent.iter_mut().flatten() {
            let h = &sent.datagram.header;
            let order = compare(h.sequence, arrived.sequence);
            if order.then(h.part.cmp(&arrived.part)).is_lt() {
                sent.overtaken = true;
            }
        }
    }

    /// 0x431630: hands on what has come and is next.
    pub fn put_in_order(&mut self) {
        let next = |d: &&Datagram, (sequence, part)| d.header.sequence == sequence && d.header.part == part;
        while let Some(d) = self.arrived.iter().flatten().find(|d| next(d, self.next_in)) {
            let last = d.header.part + 1 >= d.header.parts;
            self.ready.push_back(d.clone());
            self.next_in = if last {
                (self.next_in.0.wrapping_add(1), 0)
            } else {
                (self.next_in.0, self.next_in.1 + 1)
            };
        }
    }

    /// The part of 0x4305b0 for one computer: its next whole message, written into `buffer` behind the first header. Returns the length with the header. With
    /// `system_only` a message of the game stays, and all behind it.
    pub fn next_message(&mut self, system_only: bool, buffer: &mut [u8]) -> Option<(Header, usize)> {
        if let Some(first) = self.ready.front().map(|d| d.header) {
            let same = self.ready.iter().take_while(|d| d.header.sequence == first.sequence);
            let count = same.count();
            if (!system_only || first.system) && usize::from(first.parts) == count {
                let parts: Vec<_> = self.ready.drain(..count).collect();
                return Some((first, write(&parts, buffer)));
            }
        }
        let first = self.loose.front().map(|d| d.header)?;
        if system_only && !first.system {
            return None;
        }
        let datagram = self.loose.pop_front()?;
        Some((first, write(&[datagram], buffer)))
    }

    /// 0x4927b0: a message of the game for this pass. What does not fit is lost.
    pub fn say(&mut self, message: &[u8]) {
        if self.outbox.len() + message.len() <= OUTBOX {
            self.outbox.extend(message);
        }
    }

    /// 0x492870: the messages of the pass go as one.
    pub fn close_outbox(&mut self) {
        let message = std::mem::take(&mut self.outbox);
        if !message.is_empty() && self.stage != Stage::Gone {
            self.post(false, 0, &message, true);
        }
    }
}

/// The first datagram with its header, then the contents of the others. A message that is longer than the original's buffer is cut.
fn write(parts: &[Datagram], buffer: &mut [u8]) -> usize {
    let mut at = 0;
    let mut add = |bytes: &[u8]| {
        let bytes = &bytes[..bytes.len().min(buffer.len() - at)];
        buffer[at..at + bytes.len()].copy_from_slice(bytes);
        at += bytes.len();
    };
    for (i, part) in parts.iter().enumerate() {
        if i == 0 {
            add(&part.to_bytes());
        } else {
            add(&part.data);
        }
    }
    at
}
