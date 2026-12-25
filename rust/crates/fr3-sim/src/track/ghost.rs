//! The ghost car of TIMEATTACK (`track-progress.md` 8). Owner: sim-track.

use crate::world::{CarId, World};
use fr3_api::draw::CarDraw;

/// 0x4e26d0 for every ghost, once per tick.
pub fn update(w: &mut World) {
    let _ = w;
    todo!("sim-track: 0x4e26d0")
}

/// 0x4e1930: the ghost of a human car.
pub fn create(w: &mut World, car: CarId) {
    let _ = (w, car);
    todo!("sim-track: 0x4e1930")
}

/// 0x4dcf40: the car crosses the line.
pub fn crossed_line(w: &mut World, car: CarId) {
    let _ = (w, car);
    todo!("sim-track: 0x4dcf40")
}

/// Pose, wheels and opacity for the renderer (0x4e2c30).
pub fn draw(w: &World) -> Vec<CarDraw> {
    let _ = w;
    todo!("sim-track: 0x4e2c30")
}
