//! TIMEATTACK (`modes-standard.md` 10). Owner: sim-modes.

use super::Mode;
use crate::world::World;

/// The rules.
pub struct TimeAttack;

impl Mode for TimeAttack {
    fn init(&self, w: &mut World) {
        let _ = w;
        todo!("sim-modes: 0x4f64d0")
    }

    fn result(&self, w: &mut World) {
        let _ = w;
        todo!("sim-modes")
    }
}
