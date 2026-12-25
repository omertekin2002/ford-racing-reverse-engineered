//! A car against the walls of its cell (`collision.md` 6).

use super::impact::{self, Contact};
use super::{Sphere, place_spheres};
use crate::core::kind;
use crate::track::ground::Wall;
use crate::world::{Body, BodyId, World};
use fr3_base::num::sgn;
use fr3_base::{Real, Vec3, r, vec3};

/// The first test takes a sphere of this many radii of the model.
const NEAR: f32 = 1.5;
/// A car is pushed a little farther out than it was in.
const PUSH: f32 = 1.001;
/// Largest impulse (0x59494c).
const MAX_IMPULSE: f32 = 50000.0;
/// Shares of the arm, in body axes, with which the impulse turns the car (0x594934, 38, 3c), and the share of z behind the centre of
/// gravity (0x594940).
const ARM: Vec3 = vec3(0.0, 0.5, 0.1);
const ARM_BEHIND: f32 = 0.5;
/// Friction in kg m/s at rest and at 100 m/s (0x594944, 0x594948).
const FRICTION: [f32; 2] = [40.0, 1000.0];

/// 0x505440: the point of the wall's line next to the centre of a sphere that reaches over the line from the open side. The ends are not
/// round: the wall is longer by the radius at both.
fn touch(wall: &Wall, s: Sphere) -> Option<Vec3> {
    let [p0, p1] = wall.ends();
    let (d, n) = (vec3(wall.dx, 0.0, wall.dz), wall.normal());
    let (a, b) = (p0.minus(s.centre), p1.minus(s.centre));
    let depth = a.dot(n);
    if depth <= -s.radius || depth.s() >= 0.0 || a.dot(d) >= s.radius {
        return None;
    }
    let t = b.dot(d);
    (t > -s.radius).then(|| p1.plus_scaled(d, r(-t.s())))
}

/// 0x504ff0: a car against the walls of its cell.
pub fn walls(w: &mut World, id: BodyId) {
    let geometry = w.geometry.clone();
    let radius = (r(w.slots[id.i()].radius) * NEAR).s();
    let at = *super::body(&mut w.bodies, id).state.position[0];
    for wall in geometry.walls(at.x, at.z) {
        let (body, slot) = (super::body(&mut w.bodies, id), &mut w.slots[id.i()]);
        let centre = *body.state.position[0];
        let Some(mut point) = touch(wall, Sphere { centre, radius }) else {
            continue;
        };
        let n = wall.normal();
        let facing = body.state.attitude[0].forward.dot(n).s();
        point.y = centre.y;
        impact::contact_flag(body, point, 0.0, facing, impact::flag::NEAR_WALL);
        let count = slot.spheres.len();
        for i in 0..count {
            for side in [1.0, -1.0] {
                let (body, slot) = (super::body(&mut w.bodies, id), &mut w.slots[id.i()]);
                if slot.spheres_placed == 0 {
                    place_spheres(slot, body);
                }
                // the spheres stay where they were when they were placed, while the car is pushed
                let mut s = slot.sphere(i);
                if side < 0.0 {
                    s.centre = mirrored(s.centre, slot.spheres[i].x, body);
                }
                let Some(mut point) = touch(wall, s) else { continue };
                push(w, id, s, n, &mut point);
                let contact = Contact { point, normal: n };
                impact::wall(w, id, contact, geometry.wall_material(wall));
            }
        }
    }
}

/// The sphere on the other side of a body. `x` comes from the file, **without** the scale of the body.
pub(super) fn mirrored(centre: Vec3, x: f32, body: &Body) -> Vec3 {
    centre.plus_scaled(body.state.attitude[0].right, r(x) * -2.0f32)
}

/// 0x505340 and 0x505560: pushes the car out, takes the speed into the wall away and brakes along it.
fn push(w: &mut World, id: BodyId, s: Sphere, n: Vec3, point: &mut Vec3) {
    let rate = (Real::ONE / w.clock.substep).s();
    let (body, slot) = (super::body(&mut w.bodies, id), &mut w.slots[id.i()]);
    let facing = body.state.attitude[0].forward.dot(n).s();
    let pos = *body.state.position[0];
    point.y = pos.y;
    impact::contact_flag(body, *point, 0.0, facing, impact::flag::WALL);
    let out = |p: f32, n: f32, q: f32, c: f32| ((r(n) * s.radius + (r(q) - c).s()) * PUSH + p).s();
    let pos = vec3(
        out(pos.x, n.x, point.x, s.centre.x),
        pos.y,
        out(pos.z, n.z, point.z, s.centre.z),
    );
    *body.state.position[0] = pos;

    let mut arm = point.minus(pos);
    arm.y = body.cg.y;
    let v = body.velocity_at(arm);
    if v.length_squared() <= 0.0 {
        return;
    }
    let into = v.dot(n).s();
    if into >= 0.0 {
        return;
    }
    let wanted = (-(r(body.points[4].restitution) + 1.0) * into).s();
    let j = ((Real::ONE / (body.yielding(arm, n) + body.inverse_mass)) * wanted).s();
    let j = if j >= 0.0 { j.min(MAX_IMPULSE) } else { 0.0 };
    let m = body.state.attitude[0];
    let own = m.unrotate(arm);
    let share = |a: f32, c: f32, k: f32| ((r(a) - c) * k).s();
    let mut own = vec3(
        share(own.x, body.cg.x, ARM.x),
        share(own.y, body.cg.y, ARM.y),
        share(own.z, body.cg.z, ARM.z),
    );
    if own.z < 0.0 {
        own.z = (r(own.z) * ARM_BEHIND).s();
    }
    body.impulse(n.times(r(j)), m.rotate(own));
    if body.points[..4].iter().all(|p| p.grounded == 0) {
        let up = &mut body.state.velocity[0].0.y;
        if *up >= 0.0 {
            *up = 0.0;
        }
    }
    if body.kind == kind::CAR {
        let along = vec3(-n.z, 0.0, n.x);
        let speed = along.dot(*body.state.velocity[0]).s();
        let share = (r(speed) * 0.01f32).abs().s();
        let mut friction = ((r(FRICTION[1]) - FRICTION[0]) * share + FRICTION[0]).s();
        if slot.wall_hit == 0 {
            friction = (r(friction) * 2.0).s();
        }
        // the pull acts 2 m behind the centre of gravity
        let at = body.cg_world.plus_scaled(m.forward, r(-2.0));
        body.add_force(at, along, (-r(sgn(speed)) * rate * friction).s());
    }
    slot.wall_hit = 1;
}
