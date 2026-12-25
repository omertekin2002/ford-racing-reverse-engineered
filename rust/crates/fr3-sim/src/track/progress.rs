//! Car updates around the line (`track-progress.md` 3, 4). Owner: sim-track.

use crate::world::{CarId, World};

/// 0x4dfe50 for list 3, every substep: clocks, mode callback, flames, limits, boost, progress, lateral, triggers,
/// ghost samples, wheel effects.
pub fn update_cars(w: &mut World) {
    let _ = w;
    todo!("sim-track: 0x4dfe50")
}

/// 0x4d2770: moves the progress of a car along its segment.
pub fn progress(w: &mut World, car: CarId) {
    let _ = (w, car);
    todo!("sim-track: 0x4d2770")
}

/// 0x4e0350: distance from the racing line.
pub fn lateral(w: &mut World, car: CarId) {
    let _ = (w, car);
    todo!("sim-track: 0x4e0350")
}

/// 0x4e8b10: metres from car `a` forward to car `b`, 0..length.
pub fn distance_ahead(w: &World, a: CarId, b: CarId) -> f32 {
    let _ = (w, a, b);
    todo!("sim-track: 0x4e8b10")
}

/// 0x4e8a40: metres right of the road centre.
pub fn offset_from_centre(w: &World, car: CarId) -> f32 {
    let _ = (w, car);
    todo!("sim-track: 0x4e8a40")
}
