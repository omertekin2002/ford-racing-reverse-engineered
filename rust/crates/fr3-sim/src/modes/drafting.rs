//! DRAFTING (`modes-special.md` 3). Owner: sim-modes-special.

use super::Mode;
use crate::world::World;

/// The rules.
pub struct Drafting;

impl Mode for Drafting {
    fn init(&self, w: &mut World) {
        let _ = w;
        todo!("sim-modes-special: 0x4f1970")
    }

    fn result(&self, w: &mut World) {
        let _ = w;
        todo!("sim-modes-special")
    }
}
