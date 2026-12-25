//! Recording and playing of races (`race-flow.md` 9). Owner: sim-core.

use crate::world::{CarId, World};

/// The bit stream of a race (0x484 bytes of header, 0x20000 of data in the original).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Recording {
    /// The bits, first bit in the lowest bit of the first byte.
    pub data: Vec<u8>,
    /// Number of frame-table entries.
    pub ticks: u32,
}

/// 0x4f92a0: sets tick and substep length from the frame table; writes the row when recording, reads it when
/// playing.
pub fn select_rate(w: &mut World) {
    let _ = w;
    todo!("sim-core: 0x4f92a0")
}

/// 0x514260 and 0x5246b0: buttons and quantised controls of a human car, per substep.
pub fn controls(w: &mut World, car: CarId) {
    let _ = (w, car);
    todo!("sim-core: 0x514260")
}
