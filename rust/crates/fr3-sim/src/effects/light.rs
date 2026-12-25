//! The light on cars: of the track, or of the area where the car is (`render-cars.md` 6).

use crate::track::ground::Geometry;
use crate::world::World;
use crate::world::effects::{Effects, Light, LightArea, Sun};
use fr3_base::{Real, Vec3, Vec4, r};

/// The light changes in a tenth of a second.
const RATE: Real = Real::new(10.0);

/// The light on a car, `None` = that of the track (render object +0x74 and flag 4).
pub fn on_car(e: &Effects, car: usize) -> Option<&Light> {
    let l = e.car_lights.get(car)?;
    if l.left != 0.0 {
        Some(&l.mix)
    } else {
        l.area_light.as_deref()
    }
}

/// Puts the light of the track into a record; the place in it stays.
fn put_track(l: &mut Light, sun: &Sun) {
    let part = |argb: u32| {
        let [a, red, green, blue] = argb.to_be_bytes().map(|c| (r(c.into()) * 0.003_921_569_f32).s());
        Vec4 {
            x: red,
            y: green,
            z: blue,
            w: a,
        }
    };
    l.direction = sun.direction;
    l.diffuse = part(sun.diffuse);
    l.ambient = part(sun.ambient);
}

/// 0x465550: the area that holds a place. Only cells of the grid that exist know the areas.
pub fn area(areas: &[LightArea], ground: &Geometry, p: Vec3) -> Option<usize> {
    if areas.is_empty() || !ground.has_cell(p.x, p.z) {
        return None;
    }
    let inside = |t: &[f32; 6]| {
        [(0, 2), (2, 4), (4, 0)].iter().all(|&(a, b)| {
            let (ax, az, bx, bz) = (t[a], t[a + 1], t[b], t[b + 1]);
            (r(az) - bz) * (r(bx) - p.x) - (r(ax) - bx) * (r(bz) - p.z) >= 0.0
        })
    };
    areas.iter().position(|a| a.triangles.iter().any(inside))
}

/// Finds the areas whose lights the cars of a world from an image have.
pub fn attach(e: &mut Effects) {
    for l in &mut e.car_lights {
        l.area = l.area_light.as_ref().and_then(|own| {
            e.light_areas
                .iter()
                .position(|a| fr3_base::mem::differences(&a.light, &**own).is_empty())
        });
    }
}

/// 0x514ac0: the light on every car, before each picture.
pub fn update(w: &mut World) {
    let scale = w.clock.time_scale;
    let passes = if 0.0 < scale && scale < 1.0 {
        1
    } else {
        r(scale).to_i32()
    };
    let step = (r((Real::int(passes) * w.clock.tick_dt).s()) * RATE).s();
    let e = &mut w.effects;
    for (car, l) in w.cars.iter().zip(&mut e.car_lights) {
        let now = area(&e.light_areas, &w.geometry, car.matrix.pos);
        let changed = now != l.area;
        if changed {
            if l.left != 0.0 {
                l.from = l.mix.clone();
            } else if let Some(old) = &l.area_light {
                l.from = (**old).clone();
            } else {
                put_track(&mut l.from, &e.sun);
            }
            l.area = now;
            l.area_light = now.map(|i| Box::new(e.light_areas[i].light.clone()));
            match &l.area_light {
                Some(new) => l.to = (**new).clone(),
                None => put_track(&mut l.to, &e.sun),
            }
            l.left = 1.0;
        }
        if l.left == 0.0 {
            continue;
        }
        l.left = (r(l.left) - step).s();
        if l.left <= 0.0 {
            l.left = 0.0;
            l.mix = l.to.clone();
        } else {
            let t = (1.0 - r(l.left)).s();
            let mix = |a: Vec4, b: Vec4| {
                let f = |a: f32, b: f32| ((r(b) - a) * t + a).s();
                Vec4 {
                    x: f(a.x, b.x),
                    y: f(a.y, b.y),
                    z: f(a.z, b.z),
                    w: f(a.w, b.w),
                }
            };
            l.mix.diffuse = mix(l.from.diffuse, l.to.diffuse);
            l.mix.ambient = mix(l.from.ambient, l.to.ambient);
            let d = mix(l.from.direction, l.to.direction);
            let unit = Vec3::new(d.x, d.y, d.z).unit_fast();
            l.mix.direction = Vec4 {
                x: unit.x,
                y: unit.y,
                z: unit.z,
                w: d.w,
            };
        }
    }
}
