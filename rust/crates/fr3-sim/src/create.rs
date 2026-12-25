//! Making a race: from the race record and the track to a [`World`] in race state 2, 0x49f610 (`race-flow.md` 3, 6).
//! Owner: sim-core. Each area initialises its own state through the function named here.

use crate::core;
use crate::data::CarModel;
use crate::drivetrain;
use crate::track::ground::Geometry;
use crate::track::line;
use crate::world::race::{RaceRecord, Trigger};
use crate::world::{BodyId, CarId, PlayerSettings, Records, TrackLine, World};
use fr3_base::num::wrap01;
use fr3_base::rng::Lcg;
use fr3_base::{Vec3, r, vec3};
use std::sync::Arc;

/// Everything that a race is made from.
#[derive(Clone, Debug)]
pub struct Setup {
    /// Track, mode, laps, participants with grid places.
    pub race: RaceRecord,
    /// Of the track's record: DEFAULT_TRACK_SURFACE, TRACK_GROUP_TYPE and TRACK_TERRAIN_TYPE ([`crate::world::Flow`]).
    pub default_surface: u8,
    /// See `default_surface`.
    pub location: i32,
    /// See `default_surface`.
    pub terrain: i32,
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
///
/// What the areas ask of it, besides their own functions:
/// - `flow.default_surface`, `location` and `terrain` from the setup; `recording.new_race()`; `physics.pool_times` zero.
/// - per car, in list order (0x4de200): the entity's pose on the grid (0x4dea40), then [`CarModel::measure`] for its body record, `core::init_slot`, `core::create_body`,
///   the model (0x50c800: `drivetrain`, then [`put_on_track`]), `tyres::ai_grip` for an AI car.
/// - the line: `data::track_line`; the grid: `track::grid::start_progress` of the metres in the setup, then `track::grid::put` **before** the body and the model
///   are made; 0x50c800 calls 0x50b1f0 with that progress, `track::progress::offset_from_centre` and the forward axis of the car's matrix.
/// - triggers (0x49f590): `track::triggers::create` for the finish line first, then for the gates of the race record, which go to the head of the list (0x525e50);
///   `track::triggers::start` after the mode's `init`. The gates need the shapes of the cone models (`MARKER_CONE`, `LEADERCONE`).
/// - time attack: `track::ghost::create` after each human car (0x4de2f4).
/// - `core::settle` at the end (0x4f9eb0), with race state 2.
pub fn create_race(setup: Setup) -> World {
    let _ = setup;
    todo!("sim-core: 0x49f610")
}

/// 0x5127b0 and 0x512810 -> 0x50b1f0: puts a car on the track at a total progress of `laps`, `lateral` metres from the centre, along the road at `speed`.
pub fn place_car(w: &mut World, car: CarId, laps: f32, lateral: f32, speed: f32) {
    let along = line::forward(&w.line, wrap01(laps));
    let velocity = (speed != 0.0).then(|| along.times(r(speed)));
    put_on_track(w, car, laps, lateral, Some(along), velocity);
}

/// 0x50b1f0: puts a car on the track at a total progress of `laps`, `lateral` metres from the centre.
///
/// It looks to `direction` (a unit vector; the callers take it from the road in different ways) or to +z, and stands on the ground there, half a metre above it. With
/// a `velocity` gear, engine and wheels run at that speed.
pub fn put_on_track(
    w: &mut World,
    car: CarId,
    laps: f32,
    lateral: f32,
    direction: Option<Vec3>,
    velocity: Option<Vec3>,
) {
    let id = BodyId::new(car.i());
    drivetrain::reset(w, car);
    let u = wrap01(laps);
    let node = line::node(&w.line, u);
    let c = &mut w.cars[car.i()];
    (c.progress, c.previous_progress) = (laps, laps);
    (c.u, c.previous_u) = (u, u);
    c.node = node as i16;
    let slot = &mut w.slots[car.i()];
    slot.list_lap_fraction = u;
    slot.node = node as i32;
    slot.lap_fraction = laps;
    let position = line::at_offset(&w.line, u, lateral);
    core::set_position(w, id, position, 0.0, true);
    core::align_to_ground(w, id, direction.unwrap_or(vec3(0.0, 0.0, 1.0)));
    if let Some(v) = velocity {
        drivetrain::match_speed(w, car, v);
    }
    core::reset_points(w, id);
    drivetrain::publish(w, car);
}
