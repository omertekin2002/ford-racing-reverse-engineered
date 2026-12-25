//! Datagrams of the network layer (`multiplayer.md` 8.2): 24 bytes of header, then up to 768 bytes of a message.

/// Most bytes of a message in one datagram.
pub const PART: usize = 0x300;
/// Length of the header.
pub const HEADER: usize = 0x18;
/// Slot of a datagram that is sent once and not acknowledged.
pub const NO_SLOT: u16 = 0xfff;
/// UTF-16 units of a name, the last one 0.
pub const NAME: usize = 16;
/// Length of a name in bytes.
pub const NAME_BYTES: usize = 2 * NAME;

/// Types of the messages of the network layer itself (0x431730).
pub mod kind {
    /// A computer leaves: u32 its number.
    pub const LEAVE: u8 = 1;
    /// A computer wants to join: its [`super::RECORD`].
    pub const JOIN: u8 = 2;
    /// It may: all records, its own number, the attributes.
    pub const ACCEPTED: u8 = 3;
    /// It may not: no free place.
    pub const FULL: u8 = 4;
    /// The host closes the session.
    pub const CLOSED: u8 = 5;
    /// Another computer has joined: its record.
    pub const JOINED: u8 = 6;
    /// The attributes of the session.
    pub const ATTRIBUTES: u8 = 7;
    /// Is there a session? To port 4097 of all computers.
    pub const SEARCH: u8 = 8;
    /// The answer.
    pub const FOUND: u8 = 9;
    /// How many places are free and taken.
    pub const PLACES: u8 = 14;
    /// Nothing else to say.
    pub const ALIVE: u8 = 15;
}

/// Length of the record of a computer in messages 2, 3 and 6: unused word, number, players, then up to four of 0x28 bytes: two words and a name.
pub const RECORD: usize = 0xac;
/// Records in message 3.
pub const RECORDS: usize = 8;
/// Length of message 3 without the attributes: the records, their number, the number of the computer that joins.
pub const ACCEPTED: usize = RECORDS * RECORD + 8;
/// Length of the answer to a search.
pub const FOUND: usize = 0x5c;

/// The four sets of slots, seen by the sender (+0 .. +0xc).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Window {
    /// Slots of the other side whose datagram has come.
    pub received: u32,
    /// Slots of the other side that it may use again.
    pub released: u32,
    /// Own slots under way.
    pub used: u32,
    /// Own slots whose arrival is known.
    pub acknowledged: u32,
}

/// A header.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Header {
    /// +0.
    pub window: Window,
    /// A message of the network layer, not of the game (+0x10, bit 0).
    pub system: bool,
    /// Slot 0..=31, or [`NO_SLOT`] (+0x10, the other bits).
    pub slot: u16,
    /// Bytes behind the header (+0x12).
    pub length: u16,
    /// [`kind`] (+0x14).
    pub kind: u8,
    /// Number of the message (+0x15).
    pub sequence: u8,
    /// Part of the message (+0x16).
    pub part: u8,
    /// Its parts (+0x17).
    pub parts: u8,
}

/// A datagram.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Datagram {
    /// Its header.
    pub header: Header,
    /// The message or its part.
    pub data: Vec<u8>,
}

impl Datagram {
    /// The bytes on the wire.
    pub fn to_bytes(&self) -> Vec<u8> {
        let h = &self.header;
        let mut out = Vec::with_capacity(HEADER + self.data.len());
        let w = h.window;
        out.extend(
            [w.received, w.released, w.used, w.acknowledged]
                .iter()
                .flat_map(|v| v.to_le_bytes()),
        );
        out.extend((h.slot << 1 | u16::from(h.system)).to_le_bytes());
        out.extend(h.length.to_le_bytes());
        out.extend([h.kind, h.sequence, h.part, h.parts]);
        out.extend(&self.data);
        out
    }

    /// `None` for what cannot be a datagram of the game. (The original does not test: it takes what its buffer held before for the missing bytes.)
    pub fn from_bytes(bytes: &[u8]) -> Option<Self> {
        let (head, data) = bytes.split_at_checked(HEADER)?;
        let word = |at: usize| u32_at(head, at);
        let flags = u16::from_le_bytes([head[0x10], head[0x11]]);
        let length = u16::from_le_bytes([head[0x12], head[0x13]]);
        let header = Header {
            window: Window {
                received: word(0),
                released: word(4),
                used: word(8),
                acknowledged: word(12),
            },
            system: flags & 1 != 0,
            slot: flags >> 1,
            length,
            kind: head[0x14],
            sequence: head[0x15],
            part: head[0x16],
            parts: head[0x17],
        };
        // the slot is an index, and 15 bits hold more than there are
        let slot = header.slot < 32 || header.slot == NO_SLOT;
        let data = data.get(..length.into())?.to_vec();
        (slot && data.len() <= PART).then_some(Self { header, data })
    }
}

/// A little-endian word. 0 where the bytes end.
pub fn u32_at(bytes: &[u8], at: usize) -> u32 {
    let word = bytes.get(at..at + 4).map(|b| b.try_into().expect("4 bytes"));
    u32::from_le_bytes(word.unwrap_or_default())
}

/// See [`u32_at`].
pub fn i32_at(bytes: &[u8], at: usize) -> i32 {
    u32_at(bytes, at) as i32
}

/// See [`u32_at`].
pub fn f32_at(bytes: &[u8], at: usize) -> f32 {
    f32::from_bits(u32_at(bytes, at))
}

/// Writes a word into a buffer.
pub fn put(bytes: &mut [u8], at: usize, value: u32) {
    bytes[at..at + 4].copy_from_slice(&value.to_le_bytes());
}

/// 0x401bd0 with 16 units: writes a name and its 0; what stood behind stays.
pub fn put_name(bytes: &mut [u8], at: usize, name: &str) {
    let units = cut(name).encode_utf16().chain([0]).collect::<Vec<_>>();
    for (i, unit) in units.into_iter().enumerate() {
        bytes[at + 2 * i..at + 2 * i + 2].copy_from_slice(&unit.to_le_bytes());
    }
}

/// Reads a name.
pub fn name_at(bytes: &[u8], at: usize) -> String {
    let field = bytes.get(at..at + NAME_BYTES).unwrap_or_default();
    let units = field
        .as_chunks::<2>()
        .0
        .iter()
        .map(|b| u16::from_le_bytes([b[0], b[1]]));
    let units: Vec<u16> = units.take_while(|&u| u != 0).take(NAME - 1).collect();
    String::from_utf16_lossy(&units)
}

/// A name has 15 units at most.
pub fn cut(name: &str) -> String {
    let mut left = NAME - 1;
    let fits = |c: &char| {
        let fits = c.len_utf16() <= left;
        left = if fits { left - c.len_utf16() } else { 0 };
        fits
    };
    name.chars().take_while(fits).collect()
}
