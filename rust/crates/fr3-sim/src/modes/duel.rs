//! DUEL (`modes-standard.md` 9). Owner: sim-modes.

use super::Mode;
use crate::world::World;

/// The rules.
pub struct Duel;

impl Mode for Duel {
    fn init(&self, w: &mut World) {
        let _ = w;
        todo!("sim-modes: 0x4f2270")
    }

    fn result(&self, w: &mut World) {
        let _ = w;
        todo!("sim-modes")
    }
}
