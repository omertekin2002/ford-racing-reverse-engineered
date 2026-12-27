//! The light on cars: of the track, or of the area where the car is (`render-cars.md` 6).

use crate::track::ground::{Crossing, Geometry};
use crate::world::World;
use crate::world::effects::{CarLight, Effects, Light, LightArea, Sun};
use fr3_base::mem::Field;
use fr3_base::{Real, Vec3, Vec4, r};

/// The light changes in a tenth of a second.
const RATE: Real = Real::new(10.0);

/// The light on a car, `None` = that of the track (render object +0x74 and flag 4).
pub fn on_car(e: &Effects, car: usize) -> Option<&Light> {
    shining(e.car_lights.get(car)?)
}

/// The same for any drawn car, ghosts included.
pub fn shining(l: &CarLight) -> Option<&Light> {
    if l.left != 0.0 {
        Some(&l.mix)
    } else {
        l.area_light.as_deref()
    }
}

/// 0x5150e0: cars and ghosts come among the drawn ones when they stand on the grid, before they settle: the light of the area is there at once.
pub fn start(w: &mut World) {
    let e = &mut w.effects;
    e.ghost_lights = vec![CarLight::zero(); w.ghosts.len()];
    let cars = e
        .car_lights
        .iter_mut()
        .zip(w.cars.iter().map(|c| c.picture_matrix().pos));
    let ghosts = e.ghost_lights.iter_mut().zip(w.ghosts.iter().map(|g| g.matrix.pos));
    for (l, place) in cars.chain(ghosts) {
        l.place = place;
        l.area = area(&e.light_areas, &w.geometry, place);
        l.area_light = l.area.map(|i| Box::new(e.light_areas[i].light.clone()));
        if let Some(light) = &l.area_light {
            (l.to, l.mix) = ((**light).clone(), (**light).clone());
        }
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

/// 0x465550: the area that holds a place. The cells of the grid know the triangles of the areas; see [`known_to`].
pub fn area(areas: &[LightArea], ground: &Geometry, p: Vec3) -> Option<usize> {
    if areas.is_empty() {
        return None;
    }
    let cell = ground.cell_corners(p.x, p.z)?;
    let inside = |t: &[f32; 6]| {
        [(0, 2), (2, 4), (4, 0)].iter().all(|&(a, b)| {
            let (ax, az, bx, bz) = (t[a], t[a + 1], t[b], t[b + 1]);
            (r(az) - bz) * (r(bx) - p.x) - (r(ax) - bx) * (r(bz) - p.z) >= 0.0
        })
    };
    areas
        .iter()
        .position(|a| a.triangles.iter().any(|t| inside(t) && known_to(t, cell)))
}

/// 0x461c30, 0x461f20: a cell knows a triangle whose corners all lie in it, or one of whose sides crosses one of its own. A triangle around the whole cell is
/// forgotten: there the track's light holds, in the middle of an area.
fn known_to(t: &[f32; 6], [low, high]: [[f32; 2]; 2]) -> bool {
    let corner = |i: usize| [t[2 * i], t[2 * i + 1]];
    let sides = |[x, z]: [f32; 2]| {
        u8::from(x < low[0]) | u8::from(z < low[1]) << 1 | u8::from(x > high[0]) << 2 | u8::from(z > high[1]) << 3
    };
    let [a, b, c] = [0, 1, 2].map(|i| sides(corner(i)));
    if a & b & c != 0 {
        return false;
    }
    if a | b | c == 0 {
        return true;
    }
    let flat = |[x, z]: [f32; 2]| Vec3::new(x, 0.0, z);
    let ([x0, z0], [x1, z1]) = (low, high);
    let borders = [
        [[x0, z0], [x1, z0]],
        [[x0, z1], [x1, z1]],
        [[x0, z0], [x0, z1]],
        [[x1, z0], [x1, z1]],
    ];
    (0..3).any(|i| {
        let (from, to) = (flat(corner(i)), flat(corner((i + 1) % 3)));
        borders
            .iter()
            .any(|&[p, q]| Crossing::new(from, to, flat(p), flat(q)).is_some_and(|c| c.within()))
    })
}

/// Finds the areas whose lights the cars of a world from an image have.
pub fn attach(e: &mut Effects) {
    for l in e.car_lights.iter_mut().chain(&mut e.ghost_lights) {
        l.area = l.area_light.as_ref().and_then(|own| {
            e.light_areas
                .iter()
                .position(|a| fr3_base::mem::differences(&a.light, &**own).is_empty())
        });
    }
}

/// 0x514ac0: the light on every car, before each picture, and before the drawn cars move on: it is that of the place where a car was in the picture before.
pub fn update(w: &mut World) {
    let scale = w.clock.time_scale;
    let passes = if 0.0 < scale && scale < 1.0 {
        1
    } else {
        r(scale).to_i32()
    };
    let step = (r((Real::int(passes) * w.clock.tick_dt).s()) * RATE).s();
    let e = &mut w.effects;
    for l in e.car_lights.iter_mut().chain(&mut e.ghost_lights) {
        let now = area(&e.light_areas, &w.geometry, l.place);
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
