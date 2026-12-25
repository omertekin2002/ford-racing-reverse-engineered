//! Tyres, wheels on the ground, suspension, camber, anti-roll, steering, grip, aerodynamics, slipstream, wheel force
//! and surface rumble (`car-tyres-suspension.md`). Owner: sim-tyres.
//!
//! | when | what |
//! |---|---|
//! | ground query of every substep | [`surface_bump`] |
//! | ground response | [`wheels_on_ground`]: contact, suspension state, tyre force |
//! | integrator | [`spring_stage`], [`wheel_stage`], [`travel_limits`], then [`angular_damping`] |
//! | car model, every substep | [`grip_factors`] (humans) |
//! | car model, once per tick | [`slide_flags`], [`camber`], [`anti_roll`], [`steer`], [`wheel_offsets`], [`skid_state`], [`slipstream_and_aero`] |
//! | after the model step of a human in a running race | [`wheel_force`] |
//! | once per pass of the main loop | [`surface_rumble`] |
//! | when a car is made | [`ai_grip`] |

mod aero;
mod feedback;
mod force;
mod steering;
mod suspension;

pub(crate) use suspension::HUB_RAISE;
pub use aero::{angular_damping, slipstream_and_aero};
pub(crate) use feedback::may_vibrate;
pub use feedback::{surface_rumble, surface_rumble_on, wheel_force};
pub use force::{ai_grip, grip_factors, skid_state, surface_bump, wheels_on_ground};
pub use steering::{ackermann, front_angle, slide_flags, steer};
pub use suspension::{anti_roll, camber, spring_stage, travel_limits, wheel_offsets, wheel_stage};

use crate::world::records::{Setup, SurfaceType, Tyre};
use crate::world::{Body, Car, CarId, Clock, Model, Records, Slot, TyreId, Wheel, World};
use fr3_base::{Real, r};

/// Degrees to radians as the exe stores it (0x57d80c).
const RADIANS: f32 = 0.017_453_292;
/// Radians to degrees (0x57bd98).
const DEGREES: f32 = 57.295_78;
/// TRACK_TERRAIN_TYPE that selects the off-road grip numbers.
const OFFROAD: i32 = 1;

/// Everything of one car, borrowed apart so that the records can be read while the state changes.
struct Parts<'a> {
    car: &'a mut Car,
    model: &'a mut Model,
    body: &'a mut Body,
    slot: &'a mut Slot,
    clock: &'a Clock,
    db: &'a Records,
    setup: &'a Setup,
}

fn parts(w: &mut World, car: CarId) -> Parts<'_> {
    let slot = &mut w.slots[car.i()];
    let setup = slot.setup.expect("a car has a setup");
    Parts {
        car: &mut w.cars[car.i()],
        model: &mut w.models[car.i()],
        body: w.bodies[car.i()].as_mut().expect("a car has a body"),
        slot,
        clock: &w.clock,
        setup: &w.db.setups[setup.i()],
        db: &w.db,
    }
}

impl<'a> Parts<'a> {
    fn tyre_id(&self, wheel: usize) -> TyreId {
        self.slot.tyres[wheel].expect("a wheel has a tyre")
    }

    fn tyre(&self, wheel: usize) -> &'a Tyre {
        &self.db.tyres[self.tyre_id(wheel).i()]
    }

    /// The surface under a wheel.
    fn surface(&self, wheel: usize) -> &'a SurfaceType {
        &self.db.surfaces[self.body.points[wheel].surface as usize]
    }

    fn wheel(&self, wheel: usize) -> &Wheel {
        self.body.points[wheel].wheel.as_ref().expect(NO_WHEEL)
    }

    fn wheel_mut(&mut self, wheel: usize) -> &mut Wheel {
        self.body.points[wheel].wheel.as_mut().expect(NO_WHEEL)
    }

    /// Tick length over substep length, on the stack: the factor of forces that are made once per tick.
    fn tick_ratio(&self) -> Real {
        r(self.clock.model_dt) / self.clock.substep
    }
}

const NO_WHEEL: &str = "the first four points of a car are wheels";

/// Front (0) or rear (1) value of a setup pair for a wheel.
fn axle(wheel: usize) -> usize {
    wheel / 2
}

/// A table of a tyre, or that of the nearest ancestor that has one (0x522200 .. 0x522280).
fn inherited<T: ?Sized>(db: &Records, mut tyre: TyreId, table: impl Fn(&Tyre) -> Option<&T>) -> &T {
    loop {
        let t = &db.tyres[tyre.i()];
        match table(t) {
            Some(x) => return x,
            None => tyre = t.parent.expect("some ancestor of a tyre has the table"),
        }
    }
}

/// 0x5017a0: linear interpolation in a table, `x` in entries, limited to the ends. The result stays on the stack.
pub fn table_lerp(table: &[f32], x: f32) -> Real {
    let i = r(x).to_i32().clamp(0, table.len() as i32 - 2);
    let part = (r(x) - Real::int(i)).s();
    let i = i as usize;
    (r(table[i + 1]) - table[i]) * r(part).clamp(0.0, 1.0) + table[i]
}
