//! Shake of an eye or a look-at point (`camera.md` 3.8). The pictures of the shipped cameras show only that of the TV cameras, but the bonnet view
//! draws random numbers for one that moves nothing.

use crate::world::camera::Shake;
use fr3_base::rng::Lcg;
use fr3_base::{Mat, Vec3, r, vec3};

/// 0x4d4a50, 0x4d7950: lets `offset` follow the target; `axes`: those of the camera in the tick before.
pub(super) fn update(s: &mut Shake, axes: &Mat, dt: f32, rng: &mut Lcg) {
    if s.time > s.interval {
        choose_target(s, axes, rng);
    }
    let rate = r(dt) * s.rate * s.multiplier;
    s.time = (r(dt) + s.time).s();
    let step = s.target.zip(s.offset, |to, now| ((r(to) - now) * rate).s());
    s.offset = s.offset.plus(step);
}

/// 0x4d4b10, 0x4d7a50.
fn choose_target(s: &mut Shake, axes: &Mat, rng: &mut Lcg) {
    let positive = rng.draw() % 2 != 0;
    let (x, y) = (rng.unit().s(), rng.unit().s());
    let target = axes.rotate(vec3(x, y, 0.0).unit().times(s.amplitude));
    s.target = if positive { target } else { target.negated() };
    s.time = 0.0;
}

/// 0x4d2e00: at rest, and switched on.
pub(super) fn reset(s: &mut Shake) {
    (s.time, s.multiplier) = (0.0, 1.0);
    (s.target, s.offset) = (Vec3::ZERO, Vec3::ZERO);
}
