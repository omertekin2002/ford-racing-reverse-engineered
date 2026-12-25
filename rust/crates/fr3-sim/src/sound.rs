//! Border to `fr3-audio`: the continuous state that is heard. One-shots are in [`crate::world::Output`]. Owner: sim-core.

use crate::world::World;
use fr3_api::sound::RaceSound;

/// State of all cars and listeners after a tick, for the car sounds 0x4948d0 and the ambience.
pub fn race_sound(w: &World) -> RaceSound {
    let _ = w;
    todo!("sim-core: 0x4948d0")
}
