//! Falling snow (`effects.md` 7).

use crate::world::effects::{Flake, Snow};
use fr3_base::mem::Field;
use fr3_base::num::sin_cos;
use fr3_base::rng::Lcg;
use fr3_base::{Real, Vec3, r, vec3};

/// Flakes of a player with density 1.
const FLAKES: usize = 600;
const TAU: f32 = std::f32::consts::TAU;

/// 1/16384: brings -0x4000..=0x3fff to -1..1.
fn both_ways(rng: &mut Lcg) -> Real {
    Real::int(rng.draw() as i32 - 0x4000) * 6.103_515_6e-5_f32
}

/// 0x46b140, at program start: flakes around the origin.
pub fn start(rng: &mut Lcg) -> Snow {
    let flakes = (0..FLAKES).map(|_| flake(rng).0).collect();
    Snow { flakes, ..Snow::zero() }
}

/// A flake as at program start, also the start of a spark (0x46b900): with its brightness.
pub(super) fn flake(rng: &mut Lcg) -> (Flake, f32) {
    let angle = (rng.unit() * TAU).s();
    let radius = (rng.unit() * 50.0f32 + 0.5f32).s();
    let height = ((rng.unit() + 0.3f32) * 9.0f32).s();
    let (sin, cos) = sin_cos(angle);
    let vx = (both_ways(rng) * 2.5f32).s();
    let vy = (-(5.0f32 + rng.unit() * 5.0f32)).s();
    let vz = (2.5f32 * both_ways(rng)).s();
    let bright = (rng.unit() * 0.35f32 + 0.6f32).s();
    let flake = Flake {
        position: vec3((r(radius) * sin).s(), height, (r(radius) * cos).s()),
        velocity: vec3(vx, vy, vz),
        floor: 0.0,
        age: 0.0,
        top_alpha: bright,
    };
    (flake, bright)
}

/// 0x46b450: number of flakes from the SNOW_DENSITY of the track.
pub fn set_density(snow: &mut Snow, density: f32) {
    snow.count = (r(density) * 600.0f32).to_i32();
}

/// 0x46b4a0 for one player, whose camera is at `eye`. Flakes that have fallen begin again ahead of the camera.
pub fn update(s: &mut Snow, rng: &mut Lcg, eye: Vec3, dt: f32) {
    if s.count <= 0 {
        return;
    }
    let mut v = eye.zip(s.previous_camera, |a, b| ((r(a) - b) * 45.0f32).s());
    v.y = ((r(eye.y) - s.previous_camera.y) * 45.0f32 * 0.15f32).s();
    s.camera_velocity = v;
    s.previous_camera = eye;
    let floor = if v.y < 0.0 {
        (r(eye.y) + -3.0f32 + r(v.y) * dt * 50.0f32 * 32.0f32).s()
    } else {
        eye.y
    };
    for f in &mut s.flakes[..s.count as usize] {
        f.age = (r(f.age) + dt).s();
        f.position = f.position.plus(f.velocity.times(r(dt)));
        if f.position.y >= f.floor {
            continue;
        }
        let (sin, cos) = sin_cos((rng.unit() * TAU).s());
        let radius = rng.unit() * 50.0f32 + 0.2f32;
        let height = rng.unit() + 0.3f32;
        let vx = (both_ways(rng) * 2.1f32).s();
        let vy = (-(rng.unit() * 8.5f32 + 7.5f32)).s();
        let vz = (both_ways(rng) * 2.1f32).s();
        f.position = vec3(
            (r((radius * sin).s()) + eye.x + v.x).s(),
            (height * 9.0f32 + eye.y + v.y).s(),
            (radius * cos + eye.z + v.z).s(),
        );
        f.velocity = vec3(vx, vy, vz);
        f.age = 0.0;
        f.floor = floor;
    }
}
