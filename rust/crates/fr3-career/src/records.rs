//! Lap records (`save-profile.md` 4). Task: career-profile.

/// One place of a table, 20 bytes in the original.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Record {
    /// The row holds a time.
    pub used: bool,
    /// Set by a player.
    pub player: bool,
    /// Set in the last race.
    pub new: bool,
    /// Milliseconds.
    pub time: i32,
    /// Text id of the car's name.
    pub car: i32,
    /// Three letters.
    pub name: String,
}

/// Five places for 8 classes on every track.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct RecordTable {
    /// Index `track * 8 + class`.
    pub places: Vec<[Record; 5]>,
}

impl RecordTable {
    /// The five places of a class on a track (0x5328b0 looks one up).
    pub fn table(&self, track: usize, class: usize) -> &[Record; 5] {
        &self.places[track * 8 + class]
    }

    /// Offers a time (0x5327d0). Returns whether it entered the table.
    pub fn insert(&mut self, track: usize, class: usize, time_ms: i32, car: i32, name: &str) -> bool {
        let _ = (track, class, time_ms, car, name);
        todo!("career-profile: 0x5327d0")
    }
}
