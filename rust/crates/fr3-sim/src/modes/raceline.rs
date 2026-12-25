//! RACELINE (`modes-special.md` 4). Owner: sim-modes-special.

use super::Mode;
use crate::world::World;

/// The rules.
pub struct Raceline;

impl Mode for Raceline {
    fn init(&self, w: &mut World) {
        let _ = w;
        todo!("sim-modes-special: 0x4f3630")
    }

    fn result(&self, w: &mut World) {
        let _ = w;
        todo!("sim-modes-special")
    }
}
