//! The 15 faders: opacity of cars over time (`race-flow.md` 12). Owner: sim-modes.

use crate::world::race::FadeDone;
use crate::world::{CarId, World};

/// 0x4f7520, once per tick.
pub fn update(w: &mut World) {
    let _ = w;
    todo!("sim-modes: 0x4f7520")
}

/// 0x4f7310: starts a fader. `kind` 1 pulse, 2 in, 3 hold, 4 out. `range` = from, to.
pub fn create(w: &mut World, car: CarId, kind: i32, duration: f32, count: i32, range: [f32; 2], done: FadeDone) {
    let _ = (w, car, kind, duration, count, range, done);
    todo!("sim-modes: 0x4f7310")
}

/// 0x4f7370: ends the fader of a car.
pub fn cancel(w: &mut World, car: CarId) {
    let _ = (w, car);
    todo!("sim-modes: 0x4f7370")
}
