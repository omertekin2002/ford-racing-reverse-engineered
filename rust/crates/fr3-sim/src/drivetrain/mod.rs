//! Pedals, clutch, engine, turbo, gearbox, differential, brakes, wheel spin, launch, boost (`car-drivetrain.md`). Owner:
//! sim-drivetrain.

use crate::world::{CarId, World};

/// 0x50c910: the car model, all cars in model list order; `k` = substep. Calls [`crate::tyres`] where the original
/// does (`car-drivetrain.md` 1) and [`crate::collision::overturned`], and publishes with [`publish`].
pub fn model_step(w: &mut World, k: i32) {
    let _ = (w, k);
    todo!("sim-drivetrain: 0x50c910")
}

/// 0x512ad0: pose, speed, rpm, gear and wheel data to the car and its slot.
pub fn publish(w: &mut World, car: CarId) {
    let _ = (w, car);
    todo!("sim-drivetrain: 0x512ad0")
}

/// 0x50b8d0: resets the model.
pub fn reset(w: &mut World, car: CarId) {
    let _ = (w, car);
    todo!("sim-drivetrain: 0x50b8d0")
}

/// 0x50c270: gear, rpm and wheel speeds for a car that is placed at speed.
pub fn match_speed(w: &mut World, car: CarId) {
    let _ = (w, car);
    todo!("sim-drivetrain: 0x50c270")
}

/// 0x512ce0: arms super start type 0..=4 of a car.
pub fn set_super_start(w: &mut World, car: CarId, kind: i32) {
    let _ = (w, car, kind);
    todo!("sim-drivetrain: 0x512ce0")
}

/// 0x5126d0: automatic gears: the profile's setting, or an AI car.
pub fn is_automatic(w: &World, car: CarId) -> bool {
    let _ = (w, car);
    todo!("sim-drivetrain: 0x5126d0")
}

/// 0x5121a0: contact of the driven wheels: 1 a wheel spins, 2 both are airborne, 3 they grip.
pub fn driven_contact(w: &World, car: CarId) -> i32 {
    let _ = (w, car);
    todo!("sim-drivetrain: 0x5121a0")
}

/// 0x4dd3e0: backfire and dump-valve timers and sounds, once per tick.
pub fn exhaust_sounds(w: &mut World, car: CarId) {
    let _ = (w, car);
    todo!("sim-drivetrain: 0x4dd3e0")
}
