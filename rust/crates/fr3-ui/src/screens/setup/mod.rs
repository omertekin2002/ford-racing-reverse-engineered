//! Mode, car, track, race options, loading (`ui-race-setup.md`). Task: ui-race-setup.
//!
//! | module | file | values that it leaves |
//! |---|---|---|
//! | COLLECTION_MODE, MULTIPLAYER_MODE | [`cmode`] | [`MODE`]: 1..=11 |
//! | CAR_SELECT, COMPETITION_CAR_SELECT, NET_CAR_SELECT | [`car`] | [`CAR`] and in split screen [`CAR_2`]: index of the car. Its livery is the letter in [`fr3_career::profile::Profile::liveries`] of the player |
//! | TRACK_SELECT | [`track`] | [`TRACK`]: index of the track |
//! | RACE_OPTIONS | [`ropt`] | [`LAPS`], [`OPPONENTS`] (-1 is none), [`FIELD`] (1 mixed, 2 the player's car), [`LEVEL`] 1..=3 |
//! | LOADING_ATTRACT_MODE, LOADING_RACE | [`loading`] | they do not end |
//!
//! What the pages remember (focus, options, page of the grid) lives as long as [`crate::Ui`], as in the original.

pub mod car;
pub mod cmode;
pub mod grid;
pub mod loading;
pub mod ropt;
#[cfg(test)]
mod tests;
pub mod track;
pub mod turntable;

use crate::Module;
use crate::engine::Screen;
use fr3_career::unlock::Item;

/// Car of player 1.
pub const CAR: i32 = 2;
/// Car of player 2.
pub const CAR_2: i32 = 3;
/// Mode 1..=11.
pub const MODE: i32 = 6;
/// Difficulty 1..=3.
pub const LEVEL: i32 = 0x1c;
/// Laps; also set in modes that show N/A.
pub const LAPS: i32 = 0x34;
/// Opponents, -1 at least.
pub const OPPONENTS: i32 = 0x35;
/// 1 MIX, 2 MATCH.
pub const FIELD: i32 = 0x36;
/// Track.
pub const TRACK: i32 = 0x44;

/// Split screen, as [`crate::FlowView::flow`].
const SPLIT_SCREEN: i32 = 3;

/// The screen of a module of this group.
pub fn screen(module: Module) -> Option<Box<dyn Screen>> {
    match module {
        Module::CollectionMode | Module::MultiplayerMode => Some(Box::<cmode::ModeSelect>::default()),
        Module::CarSelect | Module::CompetitionCarSelect | Module::NetCarSelect => {
            Some(Box::<car::CarSelect>::default())
        }
        Module::TrackSelect => Some(Box::<track::TrackSelect>::default()),
        Module::RaceOptions => Some(Box::<ropt::RaceOptions>::default()),
        Module::LoadingAttractMode | Module::LoadingRace => Some(Box::new(loading::Loading)),
        _ => None,
    }
}

/// 0x4988f0 for the profile in use.
fn unlocked(h: &crate::engine::Handle, item: Item, index: usize) -> bool {
    let career = &*h.cx.career;
    career.current.is_some_and(|slot| career.unlocks.has(slot, item, index))
}

/// What the end of an exit animation leads to on the pages with a grid.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum AfterExit {
    /// The second page opens (0x4aa330, 0x4c4db0).
    #[default]
    Open,
    /// The module ends, once the last picture has left too (0x4aa8b0, 0x4c51e0).
    Leave {
        /// The exit animation is over (0x591ae4, 0x591fcc).
        page: bool,
        /// So is the way of the last picture (0x591ae5, 0x591fd0).
        pictures: bool,
    },
}
