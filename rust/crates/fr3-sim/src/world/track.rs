//! The track line (`track-progress.md` 1). Keeper: sim-track. Walls and ground mesh: [`crate::track::ground`].

use fr3_base::mem::{Cell16, Error, Loader, Original};
use fr3_base::original;

fn row<T: Original>(m: &Loader, at: u32, field: u32) -> Result<Vec<T>, Error> {
    m.array(m.ptr(at + field)?, m.get::<i32>(at + 0x94)? as usize)
}

original! {
    /// The loaded track line, 0xac bytes behind [0x8f9e30].
    pub struct TrackLine: 0xac {
        /// Centre points; y is the ground height.
        0x00 points: Vec<Cell16> = |m, at| row(m, at, 0x00),
        /// Unit vectors to the right.
        0x04 sides: Vec<Cell16> = |m, at| row(m, at, 0x04),
        /// Tangents (AI only).
        0x08 tangents: Vec<Cell16> = |m, at| row(m, at, 0x08),
        /// Lap fraction of each point: `(1 / n) * i`.
        0x24 u: Vec<f32> = |m, at| row(m, at, 0x24),
        /// Full road width.
        0x28 width: Vec<f32> = |m, at| row(m, at, 0x28),
        /// Offset of the racing line.
        0x2c line: Vec<f32> = |m, at| row(m, at, 0x2c),
        /// Signed radius of the racing line.
        0x30 radius: Vec<f32> = |m, at| row(m, at, 0x30),
        /// Camber angle, rad (0x529e10).
        0x34 camber: Vec<f32> = |m, at| row(m, at, 0x34),
        /// length / n.
        0x40 spacing: f32,
        /// n as a number.
        0x44 count: f32,
        /// Length of a lap from the file, m; not the sum of the segments.
        0x48 length: f32,
        0x4c inverse_length: f32,
        /// Number of points.
        0x94 n: i32,
    }
}
