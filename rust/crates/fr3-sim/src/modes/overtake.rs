//! OVERTAKE (`modes-special.md` 2). Owner: sim-modes-special.

use super::Mode;
use crate::world::World;

/// The rules.
pub struct Overtake;

impl Mode for Overtake {
    fn init(&self, w: &mut World) {
        let _ = w;
        todo!("sim-modes-special: 0x4f2d10")
    }

    fn result(&self, w: &mut World) {
        let _ = w;
        todo!("sim-modes-special")
    }
}
