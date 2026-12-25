//! Everything that outlives a race (`save-profile.md`, `progression.md`, `content-inventory.md`).
//!
//! | file | task | holds |
//! |---|---|---|
//! | [`content`] | career-progression | cars, tracks, modes, locations, classes, liveries, challenge and cup lists with the plugin's additions |
//! | [`profile`], [`save`], [`records`] | career-profile | the three profiles, the AUTOSAVE file, lap records |
//! | [`unlock`], [`rewards`], [`cup`], [`challenge`], [`rating`] | career-progression | what is won and what it gives |
//! | [`race_setup`] | career-progression | race files, opponents, liveries, grid order and places, time targets, tuning tables |
//!
//! [`Career`] is what `fr3-ui` and `fr3-play` hold. No IO: files come in and go out as bytes.
#![deny(missing_docs)]

pub mod challenge;
pub mod content;
pub mod cup;
mod dat;
pub mod profile;
pub mod race_setup;
pub mod rating;
pub mod records;
pub mod rewards;
pub mod save;
pub mod text;
pub mod unlock;

use fr3_base::rng::Lcg;

/// The state behind all menus.
#[derive(Clone, Debug)]
pub struct Career {
    /// Lists of the databases.
    pub content: content::Content,
    /// The three profiles.
    pub profiles: [profile::Profile; 3],
    /// The one in use (0x8d9830).
    pub current: Option<usize>,
    /// Unlock bits of all profiles.
    pub unlocks: unlock::Unlocks,
    /// Lap records per profile.
    pub records: [records::RecordTable; 3],
    /// Cup in progress per profile (0x8f9c20).
    pub cups: [cup::CupProgress; 3],
    /// Goals that already gave their reward; not saved.
    pub goals_done: rewards::GoalsDone,
    /// The game generator (0x592620). It fills the default records, chooses opponents and goes on in the race: hand it to
    /// `World::rng.game` at the start of a race and take it back at the end.
    pub rng: Lcg,
}

impl Career {
    /// The profile in use.
    pub fn profile(&self) -> Option<&profile::Profile> {
        self.current.map(|i| &self.profiles[i])
    }

    /// The profile in use, mutable.
    pub fn profile_mut(&mut self) -> Option<&mut profile::Profile> {
        self.current.map(|i| &mut self.profiles[i])
    }
}
