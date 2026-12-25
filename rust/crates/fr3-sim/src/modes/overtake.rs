//! OVERTAKE (`modes-special.md` 2). Owner: sim-modes-special.

use super::Mode;
use crate::world::{CarId, World};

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

/// 0x4f3480, at the end of the fade of an overtaken car: it goes in front of the others again.
pub fn recycle(w: &mut World, car: CarId) {
    let _ = (w, car);
    todo!("sim-modes-special: 0x4f3480")
}

/// 0x4f0d20, the same when no more cars are needed: it is out.
pub fn out(w: &mut World, car: CarId) {
    let _ = (w, car);
    todo!("sim-modes-special: 0x4f0d20")
}
