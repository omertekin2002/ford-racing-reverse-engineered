//! What the network pages see of the network game, and what they ask of it (`multiplayer.md` 8.1).

/// The network game as its pages show it. The gameflow makes it anew for each pass.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct NetView {
    /// 0x59133c: the session, from the wish to join it until it is closed.
    pub session: Option<NetSession>,
    /// 0x591344: the search, also when it is over.
    pub search: Option<NetSearch>,
}

/// A session.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct NetSession {
    /// 0x591358: this computer has made it.
    pub host: bool,
    /// 0x58f68c is 5: a host has it from the beginning, a client once he was let in.
    pub connected: bool,
    /// See [`NetSettings`]; the others are of no use here.
    pub settings: NetSettings,
    /// Free and taken places, free and taken private places.
    pub places: [i32; 4],
    /// Everybody in it, in the order of the session's own list.
    pub drivers: Vec<NetDriver>,
}

/// What the host can set (attributes 0, 1, 3 and 4 of a session).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct NetSettings {
    /// Number of the track in the content list.
    pub track: usize,
    /// Class 1..=5.
    pub class: i32,
    /// Cars touch each other.
    pub collisions: bool,
    /// 1..=9.
    pub laps: i32,
}

/// Somebody in a session.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct NetDriver {
    /// His name.
    pub name: String,
    /// 1 SELECT CAR, 2 RACING, 3 READY, 4 SETTINGS, 5 WAITING.
    pub status: i32,
    /// Number of his car in the content list, and its livery letter.
    pub car: Option<(usize, u8)>,
}

/// A search for sessions.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct NetSearch {
    /// State 5: it is over.
    pub done: bool,
    /// What it has found, the last answer first. A typed address counts as one.
    pub found: Vec<NetFound>,
}

/// A session that a search has found.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct NetFound {
    /// Its name.
    pub name: String,
    /// What it plays.
    pub settings: NetSettings,
    /// Attribute 9: a race runs.
    pub running: bool,
    /// See [`NetSession::places`].
    pub places: [i32; 4],
}

/// What a page asks of the network game.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum NetAction {
    /// Make a session with six public places (0x4b9c58).
    Create(NetSettings),
    /// Give the session of this computer other settings (0x4b9b6a).
    Change(NetSettings),
    /// Leave the session, or close it (0x430a20).
    Leave,
    /// The search in hand begins, when it has not begun yet (0x433fe0).
    Search,
    /// The search in hand is forgotten (0x4930e0).
    Forget,
    /// A search that knows its answer: this address (0x4d14e6).
    Address(String),
    /// Join a session that the search has found (0x493120).
    Join(usize),
}
