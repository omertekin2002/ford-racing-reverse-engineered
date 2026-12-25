//! Putting a car somewhere: pose of all stages and contact points that start from the ground there.

use super::body_mut;
use super::init::set_texture;
use crate::track::ground::Geometry;
use crate::world::body::STAGES;
use crate::world::{BodyId, ContactPoint, World};
use fr3_base::{Mat, Vec3, r, vec3};

/// 0x50bc40: puts the origin of a car `height` metres above the ground at (x, z), another half metre when `raised`, and the probes of its points
/// on the ground under them. The points are taken where the car's old pose has them.
pub fn set_position(w: &mut World, id: BodyId, position: Vec3, height: f32, raised: bool) {
    let geometry = w.geometry.clone();
    let default_surface = w.flow.default_surface;
    let body = body_mut(w, id);
    let forward = body.state.attitude[0].forward;
    for i in 0..body.points.len() {
        drop_probes(&mut body.points, i, position, forward, &geometry);
        let p = &mut body.points[i];
        set_texture(p, &geometry);
        let surface = p.cache.ground.triangle.and_then(|t| geometry.surface(t));
        p.surface = surface.map_or(default_surface, |(_, surface)| surface);
    }
    let cache = &mut body.points[4].cache;
    geometry.query_cached(position.x, position.z, cache);
    let mut position = vec3(position.x, cache.ground.height, position.z);
    if raised {
        position.y = (r(position.y) + 0.5f32).s();
    }
    position.y = (r(position.y) + height).s();
    body.state.position = [position.into(); STAGES];
}

/// 0x50c090 with its last argument set: turns a car to `direction`, its up axis along the ground normal under the first wheel.
pub fn align_to_ground(w: &mut World, id: BodyId, direction: Vec3) {
    let up = body_mut(w, id).points[0].probe2_normal;
    let right = up.cross(direction);
    let m = Mat {
        right,
        up,
        forward: right.cross(up),
        pos: Vec3::ZERO,
    };
    set_matrix(w, id, m, None);
}

/// 0x50c090: the rotation of all stages. With `momentum` also the angular momentum, and the angular velocity that belongs to it.
pub fn set_matrix(w: &mut World, id: BodyId, m: Mat, momentum: Option<Vec3>) {
    let s = &mut body_mut(w, id).state;
    for i in 0..STAGES {
        s.attitude[i] = Mat {
            pos: s.attitude[i].pos,
            ..m
        };
        s.delta_attitude[i] = Mat::ZERO;
        if let Some(l) = momentum {
            *s.angular_momentum[i] = l;
            *s.angular_velocity[i] = s.inverse_world_inertia[i].rotate(l);
        }
    }
}

/// The last part of 0x50b1f0 with 0x511b60: unloaded wheels at their hubs, all points tested, probes under the points as they were last latched.
pub fn reset_points(w: &mut World, id: BodyId) {
    let geometry = w.geometry.clone();
    let body = body_mut(w, id);
    let (position, forward) = (*body.state.position[0], body.state.attitude[0].forward);
    for i in 0..body.points.len() {
        let p = &mut body.points[i];
        if let Some(wheel) = &p.wheel {
            let x = wheel.anchor.x;
            for stage in &mut p.position {
                stage.x = x;
                stage.y = 0.0;
            }
        }
        drop_probes(&mut body.points, i, position, forward, &geometry);
    }
}

/// Both probes of point `i` on the ground under it.
///
/// As in the original, only the height is that of the point: every query uses the cache of the **first** point and writes the normal to the first
/// point's probe. The other points keep the normals that their own first probes had before.
fn drop_probes(points: &mut [ContactPoint], i: usize, position: Vec3, forward: Vec3, geometry: &Geometry) {
    let at = points[i].world.plus(position);
    let first = &mut points[0];
    geometry.query_cached(at.x, at.z, &mut first.cache);
    let ground = first.cache.ground;
    first.probe1_normal = ground.normal;

    let p = &mut points[i];
    p.in_use = 1;
    p.probe_progress = p.probe_length;
    p.surface_time = 0.0;
    p.probe1 = vec3(at.x, ground.height, at.z);
    p.probe2 = p.probe1.plus(forward);
    p.probe2_normal = p.probe1_normal;
    p.ground = p.probe1;
    p.normal = p.probe1_normal;
    p.probe_direction = forward;
}
