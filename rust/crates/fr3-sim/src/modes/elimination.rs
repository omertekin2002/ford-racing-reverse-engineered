//! ELIMINATION (`modes-standard.md` 8). Owner: sim-modes.

use super::Mode;
use crate::world::World;

/// The rules.
pub struct Elimination;

impl Mode for Elimination {
    fn init(&self, w: &mut World) {
        let _ = w;
        todo!("sim-modes: 0x4f2710")
    }

    fn result(&self, w: &mut World) {
        let _ = w;
        todo!("sim-modes")
    }
}
