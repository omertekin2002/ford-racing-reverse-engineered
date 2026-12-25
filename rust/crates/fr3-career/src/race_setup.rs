//! From the choices of the menus to a race that can be loaded (`modes-standard.md` 2, 3, `multiplayer.md` 2). Task:
//! career-progression.

use crate::Career;

/// A participant (0x6c bytes in the original); the field names of `fr3_sim::world::race::Participant`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Entrant {
    /// Car index.
    pub car: usize,
    /// Livery number, 0 = chosen when the race is made.
    pub livery: u8,
    /// 0, 1, or -1 for an AI.
    pub player: i32,
    /// 1 AI_ACTIVE, 2 AI_INACTIVE, 5 PLAYER_ACTIVE, 6 PLAYER_INACTIVE.
    pub control: i32,
    /// RELAY team.
    pub team: i32,
    /// Place in the grid, 0 = last.
    pub grid_index: i32,
    /// Start position, m along the line, and m to the right.
    pub start: [f32; 2],
}

/// A race record (0x48 bytes in the original) with everything that is decided before loading.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Race {
    /// Track index.
    pub track: usize,
    /// 1..=11.
    pub mode: i32,
    /// Laps.
    pub laps: i32,
    /// 1..=3.
    pub level: i32,
    /// In list order: the original's participant list from its head.
    pub entrants: Vec<Entrant>,
    /// The mode's value of the tuning tables for track, class and level (0x4ec300).
    pub tuning: f32,
    /// Targets and factors of the mode from TIME.DAT, DIFFMULT and TUNING, in the order in which its init reads them.
    pub targets: Vec<f32>,
}

/// Kinds of field (0x526350).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FieldType {
    /// 1 MIX.
    Mixed,
    /// 2 MATCH.
    Match,
}

/// Fills in opponents, liveries, grid and tables (0x526350, 0x526fa0, 0x5261b0, 0x5262c0). Draws from `career.rng`.
pub fn prepare(career: &mut Career, race: &mut Race, opponents: i32, field: FieldType) {
    let _ = (career, race, opponents, field);
    todo!("career-progression: 0x49f3a0")
}

/// Reads a race file of `DATA/ASCII/GAMEPLAY` (0x49a4c0: `QRACE_1` ..; `AM_1` ..; challenges).
pub fn read_race_file(career: &Career, text: &[u8]) -> Result<Race, String> {
    let _ = (career, text);
    todo!("career-progression")
}
