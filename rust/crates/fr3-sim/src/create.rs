//! Making a race: from the race record and the track to a [`World`] in race state 2, 0x49f610 (`race-flow.md` 3, 6).
//! Owner: sim-core. Each area initialises its own state through the function named here.

use crate::data::CarModel;
use crate::track::ground::Geometry;
use crate::world::race::{RaceRecord, Trigger};
use crate::world::{CarId, PlayerSettings, Records, TrackLine, World};
use fr3_base::rng::Lcg;
use std::sync::Arc;

/// Everything that a race is made from.
#[derive(Clone, Debug)]
pub struct Setup {
    /// Track, mode, laps, participants with grid places.
    pub race: RaceRecord,
    /// Database records, with links between them.
    pub db: Records,
    /// Line of the track.
    pub line: TrackLine,
    /// Walls and ground.
    pub geometry: Arc<Geometry>,
    /// Measures of each participant's car model, by grid index.
    pub models: Vec<CarModel>,
    /// Gate triggers of the mode; the finish line is added by the race.
    pub triggers: Vec<Trigger>,
    /// Tokens of SECONDS_OUT: type, lap fraction, metres to the right.
    pub tokens: Vec<(i32, f32, f32)>,
    /// Props of the track file.
    pub props: Vec<crate::data::PropModel>,
    /// Cameras: CAMERAS.DAT, the track's and GENERIC_CAR's.
    pub cameras: crate::data::CameraSet,
    /// Emitters, leaf boxes, snow density and texture colours.
    pub effects: crate::data::EffectSet,
    /// The numbers of GAMEDATA.DAT for the three levels, the level and the tuning value.
    pub difficulty: [crate::world::race::Difficulty; 3],
    /// 1..=3.
    pub level: i32,
    /// `fr3_career::race_setup::Race::tuning`.
    pub tuning: f32,
    /// `fr3_career::race_setup::Race::targets`.
    pub targets: Vec<f32>,
    /// Profile settings of the two players.
    pub settings: [PlayerSettings; 2],
    /// 1 quick race, 2 single player, 3 split screen, 6 network, and the single player type.
    pub flow: (i32, i32),
    /// State of the game generator.
    pub rng: Lcg,
    /// The attract demo.
    pub demo: bool,
    /// A replay to be played.
    pub replay: Option<crate::replay::Recording>,
}

/// Creates the session and settles the cars. The race starts in state 6 with the physics frozen; a demo in state 2.
pub fn create_race(setup: Setup) -> World {
    let _ = setup;
    todo!("sim-core: 0x49f610")
}

/// 0x5127b0 -> 0x50b1f0: puts a car on the track line at lap fraction `u`, `lateral` metres from the centre, along the
/// line, at `speed`.
pub fn place_car(w: &mut World, car: CarId, u: f32, lateral: f32, speed: f32) {
    let _ = (w, car, u, lateral, speed);
    todo!("sim-core: 0x50b1f0")
}
