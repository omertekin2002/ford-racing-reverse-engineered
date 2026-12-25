//! Shuffle Challenge: the 28 challenges, their themes and race files (`progression.md` 4). Task: career-progression.

/// A challenge, CHALLENGE database entry of a car.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Challenge {
    /// Car index, which is also the challenge's index in the unlock lists.
    pub car: usize,
    /// Theme 1..=7.
    pub theme: u8,
    /// Its race file in `DATA/ASCII/GAMEPLAY`, e.g. `OLD_1`.
    pub race_file: String,
}
