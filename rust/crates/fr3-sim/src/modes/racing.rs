//! RACING and RACING_BOOST (`modes-standard.md` 6, 7). Owner: sim-modes.

use super::Mode;
use crate::world::World;

/// The rules.
pub struct Racing;

impl Mode for Racing {
    fn init(&self, w: &mut World) {
        let _ = w;
        todo!("sim-modes: 0x4f3df0")
    }

    fn result(&self, w: &mut World) {
        let _ = w;
        todo!("sim-modes")
    }
}
