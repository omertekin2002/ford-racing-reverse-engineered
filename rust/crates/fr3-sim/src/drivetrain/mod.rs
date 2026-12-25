//! Pedals, clutch, engine, turbo, gearbox, differential, brakes, wheel spin, launch, boost (`car-drivetrain.md`). Owner:
//! sim-drivetrain.
//!
//! | file | what |
//! |---|---|
//! | `pedals` | from the controls to throttle, brake, handbrake, gear and clutch; what the input handlers do to the word of controls |
//! | `engine` | stall, air, turbo, fuel, torque, clutch |
//! | `gearbox` | ratio, load, automatic gears |
//! | `wheels` | differential, brakes, wheel spin, traction control and ABS |
//! | `launch` | grid, GO, super start, boost |
//! | `effects` | backfire and dump valve, vibration of the engine and of skidding |

mod effects;
mod engine;
mod gearbox;
mod launch;
mod pedals;
mod wheels;

pub use effects::{engine_rumble, exhaust_sounds};
pub use engine::{air, clutch, fuel, stall, torque, torque_curve};
pub use gearbox::{driven_contact, gearbox};
pub use launch::{assign_super_starts, hold_grid, release_grid, set_super_start, super_start_and_boost};
pub use pedals::{close_clutch, handbrake_off, handbrake_on, is_automatic, open_clutch, pedals};
pub use wheels::{brakes, differential, traction_control, wheel_spin};

use crate::world::car::control;
use crate::world::model::input;
use crate::world::records::{Brakes, CarRecord, Engine, Setup, Tyre};
use crate::world::{Body, Car, CarId, Clock, Gearbox, Model, Records, Slot, Wheel, World};
use crate::{collision, replay, tyres};
use fr3_base::mem::Cell16;
use fr3_base::{Real, Vec3, r};

/// 2 pi (0x57d708).
const TURN: f32 = 6.283_185_5;
/// 1 / (2 pi) (0x57d4f0).
const INVERSE_TURN: f32 = 0.159_154_94;
/// 1 / 60 (0x57d704).
const PER_MINUTE: f32 = 0.016_666_668;
/// System state while the race runs; the cars settle in state 5.
const RUNNING: i32 = 6;

/// Kinds of [`Gearbox::drive`].
mod drive {
    pub const FRONT: i32 = 1;
    pub const REAR: i32 = 2;
    pub const ALL: i32 = 3;
}

/// Everything of one car, borrowed apart so that the records can be read while the state changes.
struct Parts<'a> {
    car: &'a mut Car,
    model: &'a mut Model,
    body: &'a mut Body,
    slot: &'a mut Slot,
    clock: &'a Clock,
    db: &'a Records,
}

const NO_RECORD: &str = "a car has all its records";
const NO_WHEEL: &str = "the first four points of a car are wheels";

fn parts(w: &mut World, car: CarId) -> Parts<'_> {
    let i = car.i();
    Parts {
        car: &mut w.cars[i],
        model: &mut w.models[i],
        body: w.bodies[i].as_mut().expect("a car has a body"),
        slot: &mut w.slots[i],
        clock: &w.clock,
        db: &w.db,
    }
}

impl<'a> Parts<'a> {
    fn engine(&self) -> &'a Engine {
        &self.db.engines[self.slot.engine.expect(NO_RECORD).i()]
    }

    fn gearbox(&self) -> &'a Gearbox {
        &self.db.gearboxes[self.slot.gearbox.expect(NO_RECORD).i()]
    }

    fn setup(&self) -> &'a Setup {
        &self.db.setups[self.slot.setup.expect(NO_RECORD).i()]
    }

    fn brakes(&self) -> &'a Brakes {
        &self.db.brakes[self.slot.brakes.expect(NO_RECORD).i()]
    }

    /// Tyre of the front (0) or rear (1) axle: that of the right front and of the left rear wheel (0x8f2560, 0x8f2564).
    fn tyre(&self, axle: usize) -> &'a Tyre {
        &self.db.tyres[self.slot.tyres[axle + 1].expect(NO_RECORD).i()]
    }

    fn wheel(&self, i: usize) -> &Wheel {
        self.body.points[i].wheel.as_ref().expect(NO_WHEEL)
    }

    fn wheel_mut(&mut self, i: usize) -> &mut Wheel {
        self.body.points[i].wheel.as_mut().expect(NO_WHEEL)
    }

    /// Mean speed of two wheels, on the stack.
    fn mean_rpm(&self, i: usize, j: usize) -> Real {
        (r(self.wheel(i).rpm) + self.wheel(j).rpm) * 0.5f32
    }

    /// A force `k` along `direction` at the centre of gravity.
    fn push(&mut self, direction: Vec3, k: f32) {
        self.body.add_force(self.body.cg_world, direction, k);
    }
}

impl Setup {
    /// GEARING_ARRAY by gear: -1 reverse, 0 the final drive, 1 ...
    fn ratio(&self, gear: i32) -> f32 {
        self.ratios[(gear + 1) as usize]
    }

    /// Number of the highest gear.
    fn top_gear(&self) -> i32 {
        i32::from(self.gear_rows) - 2
    }
}

fn record(w: &World, car: CarId) -> &CarRecord {
    &w.db.cars[w.cars[car.i()].record.expect(NO_RECORD).i()]
}

fn is_ai(c: &Car) -> bool {
    matches!(c.control, control::AI_ACTIVE | control::AI_INACTIVE)
}

impl Clock {
    /// 0x512120: step length that the model code reads.
    fn set_model_dt(&mut self, dt: f32) {
        self.model_dt = dt.clamp(0.0, 0.1);
    }
}

/// 0x50c910: the car model, all cars in model list order; `k` = substep. Pedals, engine and gearbox run once per tick (k = 0), brakes and wheel
/// spin in every substep.
pub fn model_step(w: &mut World, k: i32) {
    w.clock.set_model_dt(w.clock.tick_dt);
    for car in w.model_order.clone() {
        if w.body(car).active != 0 {
            step(w, car, k == 0);
        }
        publish(w, car);
        if w.cars[car.i()].control == control::PLAYER_ACTIVE && w.clock.system_state == RUNNING {
            engine_rumble(w, car);
            tyres::wheel_force(w, car);
        }
    }
}

fn step(w: &mut World, car: CarId, once: bool) {
    let i = car.i();
    if once {
        collision::overturned(w, car);
        replay::read_controls(w, car);
        pedals(w, car);
        replay::controls(w, car);
        tyres::slide_flags(w, car);
        super_start_and_boost(w, car);
    }
    if w.cars[i].control == control::PLAYER_ACTIVE {
        tyres::grip_factors(w, car);
    }
    mean_speed(&mut w.models[i]);
    if once {
        stall(&mut w.models[i]);
        air(w, car);
        fuel(w, car);
        torque(w, car);
        clutch(w, car);
        // here 0x4f0470 would call a function of the mode; no mode has one
        gearbox(w, car);
        tyres::camber(w, car);
        tyres::anti_roll(w, car);
        tyres::steer(w, car);
        differential(w, car);
    }
    w.clock.set_model_dt(w.clock.substep);
    brakes(w, car);
    w.clock.set_model_dt(w.clock.tick_dt);
    if once {
        tyres::wheel_offsets(w, car);
    }
    w.clock.set_model_dt(w.clock.substep);
    wheel_spin(w, car);
    w.clock.set_model_dt(w.clock.tick_dt);
    if once {
        tyres::skid_state(w, car);
        traction_control(w, car);
        tyres::slipstream_and_aero(w, car);
    }
}

/// 0x50cb47: running mean of the speed of the driven axle.
pub fn mean_speed(m: &mut Model) {
    let n = m.mean_count;
    m.mean_count = n + 1;
    let sum = (Real::int(n) * m.mean_speed).s();
    let sum = (r(m.axle_speed) + sum).s();
    m.mean_speed = (r(sum) / Real::int(n + 1)).s();
}

/// 0x512ad0: pose, speed, rpm, gear and wheel data to the car and its slot.
pub fn publish(w: &mut World, car: CarId) {
    let p = parts(w, car);
    let state = &p.body.state;
    let (attitude, velocity) = (state.attitude[0], *state.velocity[0]);
    p.car.matrix = attitude;
    p.car.matrix.pos = *state.position[0];
    p.car.velocity = velocity;
    p.car.rpm = p.model.rpm;
    p.car.steer_angle = p.model.steer_angle;
    let climb = velocity.dot(attitude.up).s();
    let speed = velocity.plus_scaled(attitude.up, -r(climb)).length().s();
    p.car.speed = speed;
    p.slot.value_23c = 100.0;
    for i in 0..4 {
        let wheel = p.wheel(i);
        let (camber, steer, rpm) = (wheel.camber, wheel.steer_angle, wheel.rpm);
        p.slot.wheel_camber[i] = camber;
        p.slot.wheel_steer[i] = steer;
        p.slot.wheel_travel[i] = p.body.points[i].position[0].y;
        p.slot.wheel_rpm[i] = rpm;
    }
    p.slot.speed = speed;
    p.slot.rpm = p.model.rpm;
    p.slot.gear = p.model.gear.into();
}

/// 0x50b8d0: the model as on the grid, and the body without forces and rotation. The drift counters of the HUD, the overturned car's fader and the
/// mean speed stay.
pub fn reset(w: &mut World, car: CarId) {
    let gearbox = record(w, car).gearbox.expect(NO_RECORD);
    let gear_time = w.db.gearboxes[gearbox.i()].clutch_speed;
    let m = &mut w.models[car.i()];
    *m = Model {
        input: input::ALWAYS,
        value_054: 5.0,
        gear_time,
        running: 1,
        flags: m.flags | 0x0f,
        power: 1.0,
        multiplier_150: 1.0,
        // what the original leaves alone
        pressure_step: m.pressure_step,
        reset_fader: m.reset_fader,
        drift: m.drift,
        wheelspin: m.wheelspin,
        air_time: m.air_time,
        mean_speed: m.mean_speed,
        mean_count: m.mean_count,
        surface_rumble: m.surface_rumble,
        limiter_rumble: m.limiter_rumble,
        skid_rumble: m.skid_rumble,
        ..fr3_base::mem::Field::zero()
    };
    let s = &mut w.body_mut(car).state;
    s.acceleration[0] = Cell16::default();
    s.force[0] = Cell16::default();
    s.angular_velocity[0] = Cell16::default();
    s.angular_momentum[0] = Cell16::default();
    s.torque[0] = Cell16::default();
}

/// 0x50c270: velocity of the body (all stages), gear, rpm and wheel speeds for a car that is placed at speed.
///
/// The gear is the highest one in which the engine turns faster than at its greatest power. When no gear does, it is first gear with the engine speed
/// of second.
pub fn match_speed(w: &mut World, car: CarId, velocity: Vec3) {
    let record = record(w, car);
    let engine = &w.db.engines[record.engine.expect(NO_RECORD).i()];
    let setup = &w.db.setups[record.setup.expect(NO_RECORD).i()];
    let front = w.db.gearboxes[record.gearbox.expect(NO_RECORD).i()].drive == drive::FRONT;
    let inverse_radius = record.tyres.map(|t| w.db.tyres[t.expect(NO_RECORD).i()].inverse_radius);
    let body = w.bodies[car.i()].as_mut().expect("a car has a body");
    let along = velocity.dot(body.state.attitude[0].forward).s();
    for v in &mut body.state.velocity {
        **v = velocity;
    }
    let rpm = |axle: usize| (r(inverse_radius[axle]) * INVERSE_TURN * along * 60.0f32).s();
    for (i, point) in body.points[..4].iter_mut().enumerate() {
        point.wheel.as_mut().expect(NO_WHEEL).rpm = rpm(i / 2);
    }
    let axle_rpm = rpm(usize::from(!front));
    let last = setup.ratio(0);
    let (mut engine_rpm, mut gear) = (0.0f32, -1);
    if axle_rpm < 0.0 {
        engine_rpm = (r(axle_rpm).abs() * (r(last) * last).s()).s();
    } else {
        gear = setup.top_gear();
        while gear > 1 {
            let turns = r(last) * setup.ratio(gear) * axle_rpm;
            engine_rpm = turns.s();
            if turns > engine.peak_rpm {
                break;
            }
            gear -= 1;
        }
    }
    let m = &mut w.models[car.i()];
    m.gear = gear as i8;
    m.rpm = engine_rpm;
    m.gearbox_rpm = engine_rpm;
    m.ratio = (r(setup.ratio(gear)) * last).s();
    m.axle_rpm = axle_rpm;
}
