//! DRIVING_SKILLS (`modes-special.md` 6). Owner: sim-modes-special.

use super::Mode;
use crate::world::World;

/// The rules.
pub struct Skills;

impl Mode for Skills {
    fn init(&self, w: &mut World) {
        let _ = w;
        todo!("sim-modes-special: 0x4f5af0")
    }

    fn result(&self, w: &mut World) {
        let _ = w;
        todo!("sim-modes-special")
    }
}
