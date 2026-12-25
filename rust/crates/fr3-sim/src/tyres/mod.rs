//! Tyres, wheels on the ground, suspension, camber, anti-roll, steering, grip, aerodynamics, slipstream, reset of an
//! overturned car's wheels (`car-tyres-suspension.md`). Owner: sim-tyres.

use crate::world::{CarId, World};

/// 0x502760, wheel part: contact test, suspension state and tyre force (0x4ff9d0) of the four wheels. Runs after
/// the body points of the car.
pub fn wheels_on_ground(w: &mut World, car: CarId) {
    let _ = (w, car);
    todo!("sim-tyres: 0x502760")
}

/// 0x5077f0: bump height of a wheel on its surface, added to the ground point by the ground query.
pub fn surface_bump(w: &mut World, car: CarId, wheel: usize) {
    let _ = (w, car, wheel);
    todo!("sim-tyres: 0x5077f0")
}

/// 0x500990 and 0x4fed90: springs of a wheel for one integrator stage: evaluate stage `s`, write stage `n`, step
/// `h`. Called by the car integrator.
pub fn wheel_stage(w: &mut World, car: CarId, s: usize, n: usize, h: f32) {
    let _ = (w, car, s, n, h);
    todo!("sim-tyres: 0x500990")
}

/// 0x500990: spring, damper and deflection of all wheels before stage `s`.
pub fn spring_stage(w: &mut World, car: CarId, s: usize, h: f32) {
    let _ = (w, car, s, h);
    todo!("sim-tyres: 0x500990")
}

/// 0x4ff553: travel limits after the integration. Moves the body and starts the bottom-out rumble.
pub fn travel_limits(w: &mut World, car: CarId) {
    let _ = (w, car);
    todo!("sim-tyres: 0x4ff553")
}

/// 0x4fdbf0: angular damping for the next substep.
pub fn angular_damping(w: &mut World, car: CarId) {
    let _ = (w, car);
    todo!("sim-tyres: 0x4fdbf0")
}

/// 0x511d30: grip numbers of a human car, every substep.
pub fn grip_factors(w: &mut World, car: CarId) {
    let _ = (w, car);
    todo!("sim-tyres: 0x511d30")
}

/// 0x4de8b0: grip numbers of an AI car, once.
pub fn ai_grip(w: &mut World, car: CarId) {
    let _ = (w, car);
    todo!("sim-tyres: 0x4de8b0")
}

/// 0x50cef0, first part: counter-steer and slide flags.
pub fn slide_flags(w: &mut World, car: CarId) {
    let _ = (w, car);
    todo!("sim-tyres: 0x50cef0")
}

/// 0x50e940: camber and camber thrust.
pub fn camber(w: &mut World, car: CarId) {
    let _ = (w, car);
    todo!("sim-tyres: 0x50e940")
}

/// 0x50f100: anti-roll bars and anti-dive.
pub fn anti_roll(w: &mut World, car: CarId) {
    let _ = (w, car);
    todo!("sim-tyres: 0x50f100")
}

/// 0x50f320: front wheel angle, then 0x50f870: Ackermann.
pub fn steer(w: &mut World, car: CarId) {
    let _ = (w, car);
    todo!("sim-tyres: 0x50f320")
}

/// 0x5101d0: lateral offsets of the contact points.
pub fn wheel_offsets(w: &mut World, car: CarId) {
    let _ = (w, car);
    todo!("sim-tyres: 0x5101d0")
}

/// 0x510b50: skid state for effects and sound.
pub fn skid_state(w: &mut World, car: CarId) {
    let _ = (w, car);
    todo!("sim-tyres: 0x510b50")
}

/// 0x511290: slipstream (event 12) and aerodynamic forces.
pub fn slipstream_and_aero(w: &mut World, car: CarId) {
    let _ = (w, car);
    todo!("sim-tyres: 0x511290")
}

/// 0x512900: spoiler geometry from the setup angles, at creation.
pub fn init_aerofoils(w: &mut World, car: CarId) {
    let _ = (w, car);
    todo!("sim-tyres: 0x512900")
}

/// Linear interpolation in a table of ten values, `x` in entries (0x5017a0).
pub fn lerp10(table: &[f32; 10], x: f32) -> f32 {
    let _ = (table, x);
    todo!("sim-tyres: 0x5017a0")
}
