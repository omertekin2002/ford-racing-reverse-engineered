//! Colours of what the wheels throw up (`effects.md` 4.2).

use crate::world::effects::Effects;
use fr3_base::rng::Lcg16;
use fr3_base::{Real, r};

/// The bytes of an ARGB colour changed by `f` (0 red, 1 green, 2 blue; value); A stays.
fn each(argb: u32, mut f: impl FnMut(usize, u8) -> Real) -> u32 {
    let [a, red, green, blue] = argb.to_be_bytes();
    let mut byte = |i, c| f(i, c).to_i32() as u8;
    u32::from_be_bytes([a, byte(0, red), byte(1, green), byte(2, blue)])
}

/// 0x40ed40.
pub fn scale(argb: u32, k: f32) -> u32 {
    each(argb, |_, c| r((r(c.into()) * k).s()).clamp(0.0, 255.0))
}

/// 0x519d30: lighter or darker by up to a fifth.
pub fn jitter(argb: u32, rng: &mut Lcg16) -> u32 {
    scale(argb, (rng.unit() * 0.4f32 + 0.8f32).s())
}

/// 0x517c33: the texture's colour times the colour of the ground's vertices, whose A stays.
pub fn product(texture: u32, vertex: u32) -> u32 {
    let t = texture.to_be_bytes();
    each(vertex, |i, c| {
        Real::int(i32::from(t[i + 1]) * i32::from(c)) * 0.003_921_569_f32
    })
}

/// 0x5181d0: a colour in the light where the car is; `k` = share of the light.
pub fn lit(e: &Effects, car: usize, argb: u32, k: f32) -> u32 {
    let light = match super::light::on_car(e, car) {
        Some(l) => {
            let sum = |a: f32, b: f32| (r(a) + b).s();
            [
                sum(l.ambient.x, l.diffuse.x),
                sum(l.ambient.y, l.diffuse.y),
                sum(l.ambient.z, l.diffuse.z),
            ]
        }
        None => {
            let (a, d) = (e.sun.ambient.to_be_bytes(), e.sun.diffuse.to_be_bytes());
            [1, 2, 3].map(|i| ((r(a[i].into()) + f32::from(d[i])) * 0.003_921_569_f32).s())
        }
    };
    each(argb, |i, c| {
        let c = r(c.into());
        let bright = r((c * light[i]).s()).clamp(0.0, 255.0);
        (bright - c) * k + c
    })
}
