//! Boost flame at the rear wheels and smoke of the exhausts (`effects.md` 4.4, 4.5).

use crate::world::{CarId, World};
use fr3_base::{Mat, r};

/// End colour of the flame, RGB.
const COOL: [u8; 3] = [0x4d, 0xa4, 0xc2];
/// Speed below which the exhausts smoke, m/s.
const SLOW: f32 = 10.0;

/// 0x4e06b0: the boost flame, in the update of a car.
pub fn flame(w: &mut World, car: CarId) {
    let i = car.i();
    let strength = w.cars[i].flame;
    let ids = w.cars[i].boost_emitters;
    let body = w.body(car);
    if strength <= 0.0 || body.active == 0 {
        for id in ids {
            if let Some(e) = w.effects.particles.emitter(id) {
                e.off();
            }
        }
        return;
    }
    let places = [2, 3].map(|wheel| body.state.position[0].plus(body.points[wheel].world));
    let rng = &mut w.rng.app;
    let start = (rng.unit() * 0.015f32 + 0.06f32).s();
    let end = (rng.unit() * 0.025f32 + 0.25f32).s();
    let alpha = |k: f32| (r(strength) * k).to_i32() as u8;
    let [red, green, blue] = COOL;
    let hot = u32::from_be_bytes([alpha(192.0), 255, 255, 255]);
    let cool = u32::from_be_bytes([alpha(32.0), red, green, blue]);
    for (id, place) in ids.into_iter().zip(places) {
        if let Some(e) = w.effects.particles.emitter(id) {
            e.on = 1;
            e.position = place;
            e.set_velocity(fr3_base::Vec3::ZERO);
            (e.start_size[0], e.end_size[0]) = (start, end);
            e.set_colour(0, hot, cool);
        }
    }
}

/// 0x4dca60: smoke of a slow car, once per picture.
pub fn smoke(w: &mut World, car: CarId) {
    let i = car.i();
    let c = &w.cars[i];
    let shown = w.body(car).active != 0
        && c.speed.abs() < SLOW
        && !c.hidden
        && super::parts::opacity_byte(w, car) > 128
        && c.visible != 0;
    let max = c
        .record
        .and_then(|c| w.db.cars[c.i()].engine)
        .map(|e| w.db.engines[e.i()].max_rpm);
    let q = (r(c.rpm) / max.unwrap_or(f32::MAX)).s();
    let idle = (1.0 - r(q)).s();
    let push = if w.models[i].sound_load > 0.5 {
        r(4.0)
    } else {
        r(q) * 4.0f32
    };
    let emitters = &mut w.effects.particles;
    for (id, point) in c.exhaust_emitters.iter().zip(&c.exhaust_points) {
        let Some(e) = emitters.emitter(*id) else { continue };
        if !shown {
            e.off();
            continue;
        }
        e.on = 1;
        let a = point.angles;
        let place = Mat::from_angles(a.x, a.y, a.z, point.position).then(&c.matrix);
        e.position = place.pos;
        let mut v = place.forward.times(push).plus(c.velocity);
        v.y = idle;
        e.spread = ((1.0 - r(q)) * 0.5f32).s();
        e.rate = (r(q) * 5.0f32 + 9.0f32).s();
        e.set_velocity(v);
    }
}
