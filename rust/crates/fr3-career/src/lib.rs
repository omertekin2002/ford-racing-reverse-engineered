//! Everything that outlives a race (`save-profile.md`, `progression.md`, `content-inventory.md`).
//!
//! | file | task | holds |
//! |---|---|---|
//! | [`content`], [`text`] | career-profile | cars, tracks, modes, cups, rewards, tables, classes, locations with the plugin's additions; names and texts |
//! | [`profile`], [`save`], [`records`] | career-profile | the three profiles, the AUTOSAVE file, lap records |
//! | [`unlock`], [`rewards`], [`cup`], [`challenge`], [`rating`] | career-progression | what is won and what it gives |
//! | [`details`], [`mod@cheat`] | career-progression | statistics, trophy cabinet, help boxes; the cheat |
//! | [`race_setup`] | career-profile | race files, opponents, liveries, grid order and places, time targets, tuning tables |
//!
//! After RACE_RESULTS the gameflow calls, by the module that closes (`race-flow.md` 4):
//!
//! | module | cup | challenge |
//! |---|---|---|
//! | 0x3a RACE_RESULTS | [`Career::record_cup_round`], [`Career::results_seen`] | [`Career::results_seen`]; without TRACK RECORDS as 0x16 |
//! | 0x44 | [`rewards::Chain::round`], then module 0x45 | |
//! | 0x16 TRACK RECORDS | | [`Career::challenge_is_better`]: module 0xa; else [`Career::finish_challenge`], [`rewards::Chain::challenge`] |
//! | 0x48 | [`Career::cup_is_better`]: module 0xa; else [`Career::store_cup_result`], [`rewards::Chain::competition`] | |
//! | 0xa opens | [`Career::award_cup`] stores | [`Career::award_challenge`] stores |
//! | 0xa DRIVER_RATING | [`rewards::Chain::competition`] | [`rewards::Chain::challenge`] |
//!
//! The other games have no rewards: quick race, split screen and collection call only [`Career::results_seen`] when RACE_RESULTS
//! closes, a network game [`Career::network_result`].
//!
//! [`Career`] is what `fr3-ui` and `fr3-play` hold. No IO: files come in and go out as bytes.
#![deny(missing_docs)]

pub mod challenge;
pub mod cheat;
pub mod content;
pub mod cup;
mod dat;
pub mod details;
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
    /// "Changed" (bit 1 of gameflow +0xc98): set by every changed option, by the cheat and by starting a cup again;
    /// cleared when a file is written. Leaving a page with it set asks for the autosave. Not saved.
    pub changed: bool,
    /// Screen mode, 1 normal, 2 wide, and offsets of a console's screen (0x8d9834..0x8d983c). Saved, without effect.
    pub screen: [i32; 3],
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
    /// Program start (0x4a0330): reads the databases and resets the three slots. The generator starts at 1; each slot
    /// draws its default records.
    pub fn new(files: content::Files, language: i32) -> Result<Self, String> {
        let content = content::Content::load(files, language)?;
        let empty = profile::Profile::new(&content);
        let mut career = Self {
            profiles: [empty.clone(), empty.clone(), empty],
            current: None,
            changed: false,
            screen: [1, 0, 0],
            unlocks: unlock::Unlocks::new(&content),
            records: Default::default(),
            cups: Default::default(),
            goals_done: rewards::GoalsDone::default(),
            rng: Lcg(1),
            content,
        };
        for slot in 0..3 {
            career.reset_profile(slot);
        }
        Ok(career)
    }

    /// The profile in use.
    pub fn profile(&self) -> Option<&profile::Profile> {
        self.current.map(|i| &self.profiles[i])
    }

    /// The profile in use, mutable.
    pub fn profile_mut(&mut self) -> Option<&mut profile::Profile> {
        self.current.map(|i| &mut self.profiles[i])
    }
}
