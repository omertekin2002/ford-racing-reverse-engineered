//! SECONDS_OUT (`modes-special.md` 7). Owner: sim-modes-special.

use super::Mode;
use crate::world::World;

/// The rules.
pub struct SecondsOut;

impl Mode for SecondsOut {
    fn init(&self, w: &mut World) {
        let _ = w;
        todo!("sim-modes-special: 0x4f5330")
    }

    fn result(&self, w: &mut World) {
        let _ = w;
        todo!("sim-modes-special")
    }
}
