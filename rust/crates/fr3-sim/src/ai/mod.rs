//! The AI driver (`ai-driver.md`). Owner: sim-ai.
//!
//! | when | what |
//! |---|---|
//! | car made | [`init_skill`], [`new_driver`] |
//! | car update, every substep | [`car_limits`]: engine power, cornering and braking limit |
//! | driver update, every substep, after all cars | [`update_drivers`]: situation (`gaps`), behaviour (`think`, `traffic`, `recover`), extras of OVERTAKE and RELAY (`rivals`), controls (`steer`) |
//! | once per tick | [`catch_up`] |
//! | after the finish | [`hand_over_all`] |
//!
//! Nothing here draws a random number: rivals differ by skill, phase of the weave, car and gaps.

mod boost;
mod gaps;
mod limits;
mod recover;
mod rivals;
mod steer;
mod think;
mod traffic;

pub use limits::{braking_limit, car_limits, catch_up, corner_grip, init_skill};
pub use steer::corner_speed;

use crate::world::car::control;
use crate::world::race::Difficulty;
use crate::world::{BodyRecord, Car, CarId, Driver, World};
use fr3_base::num::wrap01;
use fr3_base::{Real, Vec3, r};

/// Values of [`Car::behaviour`]; 2, 3, 5, 6 and 12 are not used by the original.
pub mod behaviour {
    /// Turning round on the road.
    pub const NONE: i32 = 0;
    /// Moving into or holding a gap to pass a car.
    pub const PASS: i32 = 1;
    /// Beside a car.
    pub const ALONGSIDE: i32 = 4;
    /// Slowed by a car in front.
    pub const FOLLOW: i32 = 7;
    /// On the racing line, the ordinary state.
    pub const RACING_LINE: i32 = 8;
    /// Waiting for the start.
    pub const GRID: i32 = 9;
    /// Coming back to the road.
    pub const OFF_ROAD: i32 = 10;
    /// Backing off from a wall.
    pub const REVERSE: i32 = 11;
    /// Full braking behind a car, or while rolling the wrong way.
    pub const TUCK_IN: i32 = 13;
    /// Turning with the handbrake.
    pub const SPIN_TURN: i32 = 14;
}

/// How [`Plan::direction`] is found.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Steer {
    /// It is final (1).
    Direction,
    /// Towards [`Plan::offset`] at the look-ahead distance (2).
    Offset,
    /// Towards [`Plan::offset`], [`Plan::look`] metres ahead (3).
    OffsetAt,
    /// It has to be made a unit vector (4).
    Normalise,
}

/// How acceleration and brake are found.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Pedals {
    /// They are final (1, 2).
    Final,
    /// From [`Plan::speed`] and the corners ahead (3).
    Speed,
}

/// Where the thinking goes on (plan +0x28; stage 2, the grid, is always the first).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Stage {
    /// 1.
    Done,
    /// 3.
    Recover,
    /// 4.
    Drive,
}

/// What a behaviour wants: 0x38 bytes on the stack of 0x4e6c20. (+0x20, a factor of all radii, is always 1.)
#[derive(Clone, Copy, Debug)]
struct Plan {
    /// Where the front wheels shall point, world axes. +0x00.
    direction: Vec3,
    /// Not above 0, m/s2. +0x10.
    brake: f32,
    /// +0x14.
    speed: f32,
    /// +0x18.
    acceleration: f32,
    /// Metres right of the racing line. +0x1c.
    offset: f32,
    /// +0x24.
    look: f32,
    stage: Stage,
    /// [`behaviour`]. +0x2c.
    behaviour: i32,
    /// +0x30.
    steer: Option<Steer>,
    /// +0x34.
    pedals: Option<Pedals>,
}

/// What the driver sees: 0x6c bytes on the stack of 0x4e6c20.
#[derive(Clone, Copy, Debug, Default)]
struct View {
    /// The car that is reached first. +0x18.
    target: Option<CarId>,
    /// Cosine of the angle to the road. +0x1c.
    heading: f32,
    /// Closing speed to the target. +0x20.
    closing: f32,
    /// The chosen gap, metres right of the road's centre. +0x24, +0x28.
    gap: (f32, f32),
    /// Half the road width. +0x2c.
    half_width: f32,
    /// Metres to the target. +0x30.
    distance: f32,
    /// Metres right of the road's centre. +0x34.
    lateral: f32,
    /// Where to go in the gap. +0x38.
    gap_target: f32,
    /// Seconds to the target. +0x40.
    time: f32,
    /// Radius of the two arcs into the gap. +0x44.
    radius: f32,
    /// Seconds left after them. +0x48.
    spare: f32,
    /// The car is inside the gap. +0x60.
    in_gap: bool,
    /// A gap was found. +0x64.
    found: bool,
    /// The target is beside. +0x68.
    beside: bool,
}

/// 0x4e6370: the memory of a new driver. `player` is -1 for an AI car.
pub fn new_driver(car: CarId, player: i32, grid_index: i32) -> Driver {
    Driver {
        car: Some(car),
        reverse_timer: 0.0,
        player,
        grid_index,
        turn: 2,
        gap: -1,
        committed_gap: -1,
    }
}

/// 0x4e66f0 for every driver in list order, every substep. A later car sees what an earlier one has just decided.
pub fn update_drivers(w: &mut World) {
    if w.clock.time_scale <= 0.0 {
        return;
    }
    for car in w.driver_order.clone() {
        if w.cars[car.i()].control == control::AI_ACTIVE {
            drive(w, car);
        }
    }
}

/// 0x4e6c20: one decision of a driver, up to the pedals of his car.
fn drive(w: &mut World, car: CarId) {
    use crate::world::modes::mode;
    let mut view = View::default();
    let mut plan = Plan {
        direction: Vec3::ZERO,
        brake: 0.0,
        speed: w.session.ai_speed,
        acceleration: 0.0,
        offset: 0.0,
        look: 0.0,
        stage: Stage::Recover,
        behaviour: behaviour::NONE,
        steer: None,
        pedals: None,
    };
    think::think(w, car, &mut view, &mut plan);
    w.cars[car.i()].behaviour = plan.behaviour;
    match w.mode() {
        mode::OVERTAKE => rivals::block(w, car, &mut plan),
        mode::RELAY => rivals::relay(w, car, &view, &mut plan),
        _ => {}
    }
    steer::apply(w, car, &mut plan);
    steer::write_pedals(w, car, &plan);
}

/// 0x4e6210: after the finish the AI drives the humans' cars. (The original also empties the input queue here.)
pub fn hand_over_all(w: &mut World) {
    for car in w.car_order.clone() {
        hand_over(w, car);
    }
}

/// 0x4e6270: gives a human's car to the AI at once.
pub fn hand_over(w: &mut World, car: CarId) {
    let c = &mut w.cars[car.i()];
    let player = w.drivers[car.i()].player;
    if !matches!(c.control, control::PLAYER_ACTIVE | control::PLAYER_INACTIVE) || player == -1 {
        return;
    }
    c.control = control::AI_ACTIVE;
    release_controls(w, car);
}

/// 0x50c760: lets go of all controls of a car. The force of a steering wheel ends; the player's device stays silent as long as his car is
/// not his (0x498510), which `fr3-input` sees by [`Car::control`].
pub fn release_controls(w: &mut World, car: CarId) {
    let m = &mut w.models[car.i()];
    m.input = 1;
    m.swapped = 0;
    m.axis = 0.0;
    (m.accelerate_ramp, m.brake_ramp) = (0.0, 0.0);
    (m.ai_throttle, m.ai_brake) = (0.0, 0.0);
    (m.throttle, m.brake, m.handbrake) = (0.0, 0.0, 0.0);
    m.clutch = 1.0;
    m.steer = 0.0;
    // 0x524170: the input record of the car
    let record = &mut w.recording.inputs[car.i()];
    *record = crate::replay::InputRecord {
        input: 1,
        controller: record.controller,
        ..Default::default()
    };
    if let Some(force) = usize::try_from(w.drivers[car.i()].player)
        .ok()
        .and_then(|player| w.output.wheel_force.get_mut(player))
    {
        *force = 0.0;
    }
}

/// The row of GAMEDATA.DAT for the level of the race.
fn level(w: &World) -> &Difficulty {
    &w.session.difficulty[w.session.level as usize - 1]
}

/// Body record of a car: its `dimensions` x and z are the width and the length.
fn body_record(w: &World, car: CarId) -> &BodyRecord {
    const NO_RECORD: &str = "a car has a record with a body";
    let record = w.cars[car.i()].record.expect(NO_RECORD);
    &w.db.bodies[w.db.cars[record.i()].body.expect(NO_RECORD).i()]
}

fn width(w: &World, car: CarId) -> f32 {
    body_record(w, car).dimensions.x
}

fn length(w: &World, car: CarId) -> f32 {
    body_record(w, car).dimensions.z
}

/// 0x4e8a40 on the stack: metres right of the road's centre.
fn lateral(c: &Car) -> Real {
    r(c.line_distance) + c.line_offset
}

/// 0x4e89e0: cosine of the angle between a car and the road at its node.
fn heading(w: &World, car: CarId) -> Real {
    let c = &w.cars[car.i()];
    c.matrix.forward.dot(*w.line.tangents[c.node as usize])
}

/// Full road width at the node of a car.
fn road(w: &World, car: CarId) -> f32 {
    w.line.width[w.cars[car.i()].node as usize]
}

/// Lap fraction `metres` ahead of `u`.
fn ahead(w: &World, u: f32, metres: impl Into<Real>) -> f32 {
    wrap01((metres.into() * w.line.inverse_length + u).s())
}

/// Offset of the racing line at the node that holds the place `metres` ahead of a car, but at least 1 m.
fn node_offset_ahead(w: &World, car: CarId, metres: f32) -> f32 {
    let u = ahead(w, w.cars[car.i()].u, metres.max(1.0));
    w.line.line[crate::track::line::node(&w.line, u)]
}

/// 0x4e8950: seconds and metres that braking from speed `from` to `to` takes with `rate` m/s2. Nothing when there is no need to brake.
fn braking(from: f32, to: f32, rate: f32) -> (f32, f32) {
    let change = (r(to) - from).s();
    if change >= 0.0 {
        return (0.0, 0.0);
    }
    let time = if rate > 0.0 { (r(change).abs() / rate).s() } else { 0.0 };
    (time, ((r(from) + to) * time * 0.5f32).s())
}

/// Clamps a stored value to 0..=1.
fn unit(x: f32) -> f32 {
    x.clamp(0.0, 1.0)
}

/// `x` within `lo..=hi`; the lower end wins when they are exchanged.
fn within(x: f32, lo: f32, hi: f32) -> f32 {
    if x < lo {
        lo
    } else if x > hi {
        hi
    } else {
        x
    }
}
