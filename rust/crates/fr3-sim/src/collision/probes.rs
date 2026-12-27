//! The ground under the contact points (`collision.md` 4, `car-tyres-suspension.md` 4).

use crate::core::kind;
use crate::track::ground::{Crossing, Geometry};
use crate::tyres;
use crate::world::{Body, BodyId, CarId, World};
use fr3_base::{Real, Vec3, r, vec3};
use std::sync::Arc;

/// Above this speed the points at the side of a car are not tested, m/s.
const FAST: f32 = 25.0;
/// The roof points are not tested while the cosine between the car and the ground under its wheels is above this.
const UPRIGHT: f32 = 0.92;
/// Where the body of a prop goes that has left the ground mesh.
const OUT_OF_WORLD: Vec3 = vec3(0.0, 9000.0, 0.0);
/// The corners of each face of a prop's box.
const FACES: [[usize; 4]; 6] = [
    [0, 1, 4, 5],
    [0, 1, 2, 3],
    [2, 3, 6, 7],
    [4, 5, 6, 7],
    [0, 2, 4, 6],
    [1, 3, 5, 7],
];
/// The face on the other side.
const OPPOSITE: [usize; 6] = [2, 3, 0, 1, 5, 4];

/// Ground queries of all points of a body for this substep: 0x501e30 (cars), 0x501b50 (props), each through
/// 0x5068a0.
pub fn ground_points(w: &mut World, id: BodyId) {
    if super::body(&mut w.bodies, id).kind == kind::CAR {
        car_points(w, id);
    } else {
        prop_corners(w, id);
    }
}

/// 0x501e30.
fn car_points(w: &mut World, id: BodyId) {
    let geometry = w.geometry.clone();
    let speed = w.cars[id.i()].speed;
    for i in 0..super::body(&mut w.bodies, id).points.len() {
        let body = super::body(&mut w.bodies, id);
        let wanted = match i {
            6 | 7 => Some(speed <= FAST),
            10.. => Some(body.state.attitude[0].up.dot(body.points[i - 10].normal) <= UPRIGHT),
            _ => None,
        };
        match wanted {
            Some(true) if body.points[i].in_use == 0 => restart(body, i, &geometry),
            Some(false) => body.points[i].in_use = 0,
            _ => {}
        }
        if body.points[i].in_use == 0 {
            body.points[i].grounded = 0;
        } else {
            query(w, id, i, &geometry);
        }
    }
}

/// 0x501e30, middle: a point that comes back into use starts with both probes at the height of the ground under it.
fn restart(body: &mut Body, i: usize, geometry: &Geometry) {
    let (m, pos) = (body.state.attitude[0], *body.state.position[0]);
    let p = &mut body.points[i];
    p.in_use = 1;
    p.probe_length = 0.5;
    p.inverse_probe_length = 2.0;
    p.probe_progress = 0.25;
    p.probe2 = p.world.plus(pos).plus_scaled(m.forward, r(0.25));
    p.probe1 = p.probe2.plus_scaled(m.forward, r(-0.25));
    let ground = geometry.query_cached(p.probe2.x, p.probe2.z, &mut p.cache);
    let normal = if ground.is_some() {
        p.cache.ground.normal
    } else {
        p.in_use = 0;
        Vec3::UP
    };
    let height = ground.unwrap_or(pos.y);
    p.probe1.y = height;
    p.probe2.y = height;
    p.probe1_normal = normal;
    p.probe2_normal = normal;
}

/// 0x501b50: chooses the corners of a prop that are tested. When three corners of a face touch or nearly touch, the four of the
/// opposite face are left out.
fn prop_corners(w: &mut World, id: BodyId) {
    let geometry = w.geometry.clone();
    let body = super::body(&mut w.bodies, id);
    for p in &mut body.points {
        p.in_use = 1;
    }
    if body.touching != 0 {
        let extent = body.box_max.minus(body.box_min);
        let least = |a: f32, b: f32| if b < a { b } else { a };
        let least = least(least(extent.y, extent.x), extent.z);
        let near = (r(least) * 0.5f32).s();
        let y = body.state.position[0].y;
        let mut count = [0; FACES.len()];
        for (i, p) in body.points.iter().enumerate() {
            let height = (r(p.world.y) + y - p.ground.y).s();
            if p.grounded != 0 || (least > 0.1 && height < near) {
                for (n, face) in count.iter_mut().zip(&FACES) {
                    *n += i32::from(face.contains(&i));
                }
            }
        }
        if let Some(face) = count.iter().position(|&n| n >= 3) {
            for i in FACES[OPPOSITE[face]] {
                body.points[i].in_use = 0;
            }
        }
    }
    for i in 0..body.points.len() {
        if super::body(&mut w.bodies, id).points[i].in_use != 0 {
            query(w, id, i, &geometry);
        }
    }
}

/// 0x5068a0: ground point and normal of a contact point, between its two probes; the bump of a wheel; the surface.
fn query(w: &mut World, id: BodyId, i: usize, geometry: &Arc<Geometry>) {
    let dt = w.clock.substep;
    let body = super::body(&mut w.bodies, id);
    let p = &body.points[i];
    // other bodies: the arm from the origin and the spin in body axes (sic)
    let (arm, spin) = if body.kind == kind::CAR {
        (p.world.minus(body.cg_world), body.w_world)
    } else {
        (p.world, *body.state.angular_velocity[0])
    };
    let velocity = body.state.velocity[0].plus(arm.cross(spin));
    let at = body.state.position[0].plus(p.world);
    let across = vec3(p.probe_direction.z, 0.0, -p.probe_direction.x);
    let aside = across.dot(at.minus(p.probe2)).s();
    let used_up =
        p.probe_progress > p.probe_length || p.probe_progress < 0.0 || r(aside).abs() > r(p.probe_length) * 0.25f32;
    if used_up
        && !new_probes(body, i, at, velocity, geometry, dt)
        && let Some(prop) = body.prop
    {
        let prop = &mut w.props[prop.i()];
        prop.drawn = false;
        prop.timer = 0.0;
    }

    let body = super::body(&mut w.bodies, id);
    let p = &mut body.points[i];
    let progress = at.minus(p.probe1).dot_xz(p.probe_direction);
    p.probe_progress = progress.s();
    let t = (progress * p.inverse_probe_length).s();
    let mut ground = p.probe1.lerp(p.probe2, t);
    let normal = p.probe1_normal.lerp(p.probe2_normal, t.clamp(0.0, 1.0));
    let mut bump = 0.0;
    if p.wheel.is_some() {
        bump = tyres::surface_bump(w, CarId::new(id.i()), i).s();
        ground = ground.plus_scaled(normal, r(bump));
    }
    let p = &mut super::body(&mut w.bodies, id).points[i];
    p.ground = ground;
    p.normal = normal;
    let sink = w.db.surfaces[p.surface as usize].sink;
    if r(bump).abs() - sink < 0.01 {
        surface(p, geometry);
    }
}

/// 0x5068a0, end: the surface of the triangle that was found last, the one under the second probe.
fn surface(p: &mut crate::world::ContactPoint, geometry: &Geometry) {
    let Some((texture, surface)) = p.cache.ground.triangle.and_then(|t| geometry.surface(t)) else {
        return;
    };
    let word = Geometry::surface_word(texture);
    if word == p.texture {
        return;
    }
    if surface != p.surface {
        p.surface_time = 0.0;
        p.texture = word;
        p.texture_index = texture as i32;
        if let Some(wheel) = &mut p.wheel {
            wheel.angle_step = 0.0;
            wheel.angle = 0.0;
        }
    }
    p.surface = surface;
}

/// 0x506d60: a new pair of probes along the movement of the point. False when a prop is over no ground: it is then out of the world.
fn new_probes(body: &mut Body, i: usize, at: Vec3, velocity: Vec3, geometry: &Geometry, dt: f32) -> bool {
    let is_car = body.kind == kind::CAR;
    let forward = body.state.attitude[0].forward;
    let level = vec3(velocity.x, 0.0, velocity.z);
    let direction = if level.length_squared() > 1.0 {
        level.unit()
    } else if forward.dot(velocity) < 0.0 {
        forward.negated()
    } else {
        forward
    };
    let length = (body.state.velocity[0].dot(forward).abs() * 0.125f32)
        .s()
        .clamp(0.25, 5.0);
    let mut ahead = at.plus_scaled(direction, r(length));
    let turn = ahead
        .minus(*body.state.position[0])
        .cross(*body.state.angular_velocity[0]);
    ahead = ahead.plus_scaled(turn, r(dt));

    let mut on_ground = true;
    let mut miss = |body: &mut Body| {
        if body.prop.is_some() {
            *body.state.position[0] = OUT_OF_WORLD;
            on_ground = false;
        }
    };
    let flat = |v: Vec3| vec3(v.x, 0.0, v.z);
    let mut cache = body.points[i].cache;
    let rear_normal;
    let mut behind;
    if is_car {
        behind = in_front_of_walls(at, flat(body.points[i].probe1), geometry).unwrap_or(flat(at));
        match geometry.query_cached(behind.x, behind.z, &mut cache) {
            Some(y) => behind.y = y,
            None => {
                behind.y = at.y;
                miss(body);
            }
        }
        rear_normal = cache.ground.normal;
        // every wall between the probes pulls the front one back
        let mut from = flat(ahead);
        for wall in geometry.walls(ahead.x, ahead.z) {
            let [w0, w1] = wall.ends();
            if let Some(c) = Crossing::new(w0, w1, from, flat(behind)).filter(Crossing::within) {
                ahead = c.point.plus_scaled(open_side(w0, w1), r(0.05));
                from = flat(ahead);
            }
        }
    } else {
        behind = at.plus_scaled(body.points[i].probe_direction, r(-0.1));
        match geometry.query_cached(behind.x, behind.z, &mut cache) {
            Some(y) => behind.y = y,
            None => miss(body),
        }
        rear_normal = cache.ground.normal;
    }
    match geometry.query_cached(ahead.x, ahead.z, &mut cache) {
        Some(y) => ahead.y = y,
        None => {
            ahead.y = at.y;
            miss(body);
        }
    }
    let point = &mut body.points[i];
    point.cache = cache;
    point.probe1_normal = rear_normal;
    point.probe2_normal = cache.ground.normal;
    point.probe1 = behind;
    point.probe2 = ahead;
    let length = behind.distance(ahead).s();
    point.probe_length = length;
    if length > 0.0 {
        point.inverse_probe_length = (Real::ONE / length).s();
        point.probe_direction = ahead.minus(behind).over(length);
    } else {
        point.inverse_probe_length = 1.0;
        point.probe_direction = vec3(0.0, 0.0, 1.0);
    }
    on_ground
}

/// The rear probe must not lie behind a wall: the nearest one between the point and its old probe holds it.
fn in_front_of_walls(at: Vec3, old: Vec3, geometry: &Geometry) -> Option<Vec3> {
    let from = vec3(at.x, 0.0, at.z);
    let (mut nearest, mut found) = (1.0, None);
    for wall in geometry.walls(at.x, at.z) {
        let [w0, w1] = wall.ends();
        if let Some(c) = Crossing::new(w0, w1, from, old).filter(Crossing::within)
            && c.on_path < nearest
        {
            nearest = c.on_path;
            found = Some(c.point.plus_scaled(open_side(w0, w1), r(0.01)));
        }
    }
    found
}

/// Unit vector from a wall to its blocking side, from its ends.
fn open_side(w0: Vec3, w1: Vec3) -> Vec3 {
    let d = w0.minus(w1);
    vec3(d.z, 0.0, -d.x).unit()
}
