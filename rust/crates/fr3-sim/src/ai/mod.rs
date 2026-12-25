//! The AI driver (`ai-driver.md`). Owner: sim-ai.

use crate::world::{CarId, World};

/// 0x4e66f0 for every driver in list order, every substep.
pub fn update_drivers(w: &mut World) {
    let _ = w;
    todo!("sim-ai: 0x4e66f0")
}

/// 0x4e0cd0: power, cornering and braking limits of an AI car, every substep. Called by the car update.
pub fn car_limits(w: &mut World, car: CarId) {
    let _ = (w, car);
    todo!("sim-ai: 0x4e0cd0")
}

/// 0x4e10e0: catch-up of all cars, once per tick.
pub fn catch_up(w: &mut World) {
    let _ = w;
    todo!("sim-ai: 0x4e10e0")
}

/// 0x4df860: skill of a car, at creation.
pub fn init_skill(w: &mut World, car: CarId) {
    let _ = (w, car);
    todo!("sim-ai: 0x4df860")
}

/// 0x4e8660: greatest speed for a radius at a node, with the cornering limit `g` and the car's grip modifier.
pub fn corner_speed(w: &World, car: CarId, node: usize, radius: f32, g: f32) -> f32 {
    let _ = (w, car, node, radius, g);
    todo!("sim-ai: 0x4e8660")
}

/// 0x4e6270: gives a human's car to the AI.
pub fn hand_over(w: &mut World, car: CarId) {
    let _ = (w, car);
    todo!("sim-ai: 0x4e6270")
}
