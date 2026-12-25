//! The "+1" and "-1" that fly over the screen in DRIVING_SKILLS and SECONDS_OUT (`modes-special.md` 7.1). Owner: sim-modes-special.

use crate::world::modes::Flying;
use fr3_base::num::clamp;
use fr3_base::r;

/// Between two that are started at once, s.
const APART: f32 = 0.4;
/// Middle of the screen, and its left edge.
const PATH: [f32; 2] = [0.5, 0.0];

/// 0x4f5810 and 0x4f6240: starts one in a ring of eight, behind those that still wait. `next`: its place in the ring.
pub(super) fn launch(ring: &mut [Flying; 8], next: &mut u32, delay: &mut f32) {
    ring[*next as usize] = Flying {
        active: 1,
        time: -*delay,
        x: PATH,
    };
    *next = (*next + 1) % 8;
    *delay = (r(*delay) + APART).s();
}

/// 0x4f58a0 and 0x4f62c0, once per tick: they fly for a second. The clocks of the finished ones run on.
pub(super) fn update(rings: &mut [&mut [Flying; 8]], delay: &mut f32, dt: f32) {
    *delay = clamp((r(*delay) - dt).s(), 0.0, f32::MAX);
    for f in rings.iter_mut().flat_map(|ring| ring.iter_mut()) {
        f.time = (r(f.time) + dt).s();
        if f.time >= 1.0 {
            f.active = 0;
        }
    }
}
