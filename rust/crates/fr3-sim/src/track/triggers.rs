//! Triggers (`track-progress.md` 5). Owner: sim-track.

use crate::world::{CarId, TriggerId, World};

/// 0x4ef7a0: tests the next trigger of a car and sends event 8 or 13.
pub fn check(w: &mut World, car: CarId) {
    let _ = (w, car);
    todo!("sim-track: 0x4ef7a0")
}

/// 0x4ef490: adds a trigger in order of `u`.
pub fn create(w: &mut World, kind: i32, u: f32, offset: f32, radius: f32) -> TriggerId {
    let _ = (w, kind, u, offset, radius);
    todo!("sim-track: 0x4ef490")
}
