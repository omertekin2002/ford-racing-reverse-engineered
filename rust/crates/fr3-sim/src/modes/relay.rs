//! RELAY (`modes-special.md` 5). Owner: sim-modes-special.

use super::Mode;
use crate::world::World;

/// The rules.
pub struct Relay;

impl Mode for Relay {
    fn init(&self, w: &mut World) {
        let _ = w;
        todo!("sim-modes-special: 0x4f4430")
    }

    fn result(&self, w: &mut World) {
        let _ = w;
        todo!("sim-modes-special")
    }
}
