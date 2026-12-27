//! Two bodies, sphere against sphere (`collision.md` 7).

use super::impact::{self, Contact, flag};
use super::walls::mirrored;
use super::{Sphere, place_spheres, two};
use crate::core::kind;
use crate::world::car::control;
use crate::world::{Body, BodyId, CarId, World};
use fr3_base::num::sgn;
use fr3_base::{Mat, Real, Vec3, r, vec3};

/// Bodies of less than this mass do not act on a car, kg.
const LIGHT: f32 = 2000.0;
/// Restitution of the second and the first body (0x594a2c, 0x594a30).
const RESTITUTION: f32 = 0.05;
/// Impulses approach this one, kg m/s (0x594950).
const MAX_IMPULSE: f32 = 40000.0;
/// Shares of the arm by world axis with which a hit turns a car: driven by the AI (0x59491c), and any other (0x594928). The y share
/// also counts for the impulse.
const ARM_AI: Vec3 = vec3(0.8, 0.2, 1.0);
const ARM: Vec3 = vec3(0.3, 0.2, 0.2);

/// 0x5042b0: point on the surface of the first sphere, unit vector to the second one, depth.
pub(super) fn overlap(a: Sphere, b: Sphere) -> Option<(Vec3, Vec3, f32)> {
    let reach = r(a.radius) + b.radius;
    let distance = b.centre.distance_squared(a.centre);
    if distance > (reach * reach).s() {
        return None;
    }
    let distance = r(distance.s()).sqrt().s();
    let n = b.centre.minus(a.centre).unit_len(distance);
    let point = a.centre.plus_scaled(n, r(a.radius));
    Some((point, n, (reach - distance).s()))
}

/// Whether `other` is so light that `body`, a car, does not feel it.
fn ignores(body: &Body, other: Option<&Body>) -> bool {
    body.kind == kind::CAR && other.is_some_and(|o| o.kind != kind::CAR && o.mass < LIGHT)
}

/// 0x504370: moves two bodies apart along `n`, which points from `a` to `b`. Without `a` the first one is a fixed object at `at`. `arm`:
/// the contact from there.
pub(super) fn separate(mut a: Option<&mut Body>, b: &mut Body, at: Vec3, n: Vec3, depth: f32, arm: Vec3) {
    let moves_a = !a.as_deref().is_some_and(|a| ignores(a, Some(b)));
    let moves_b = !ignores(b, a.as_deref());
    let full = n.times(r(depth) + 2e-6f32);
    let half = n.times(r(depth) * 0.5f32 + 1e-6f32);
    let (mut da, mut db) = match (moves_a, moves_b) {
        (true, false) => (full, Vec3::ZERO),
        (false, true) => (Vec3::ZERO, full),
        _ if a.is_some() => (half, half),
        _ => (full, full),
    };
    // the faster one gives way
    let speed = |body: &Body, arm: Vec3| n.dot(body.velocity_at(arm.minus(body.cg_world))).abs().s();
    let sa = a.as_deref().map_or(0.0, |a| speed(a, arm));
    let sb = speed(b, arm.plus(at).minus(*b.state.position[0]));
    let sum = (r(sa) + sb).s();
    if sum != 0.0 {
        let k = Real::ONE / sum;
        da = da.times(r((k * sa).s()));
        db = db.times(r((k * sb).s()));
    }
    if let Some(a) = &mut a {
        let pos = &mut a.state.position[0].0;
        *pos = pos.minus(da);
    }
    let pos = &mut b.state.position[0].0;
    *pos = pos.plus(db);
}

/// 0x504830: the impulse of a contact, given to the accumulators as a force over the substep. `control`: of the cars.
pub(super) fn collide(a: Option<&mut Body>, b: &mut Body, controls: [i32; 2], at: Vec3, n: Vec3, arm: Vec3, dt: f32) {
    let feels_a = !a.as_deref().is_some_and(|a| ignores(a, Some(b)));
    let feels_b = !ignores(b, a.as_deref());
    let from_b = arm.plus(at).minus(*b.state.position[0]);
    let own_b = from_b.minus(b.cg_world);
    let own_a = a.as_deref().map_or(Vec3::ZERO, |a| arm.minus(a.cg_world));
    let va = a.as_deref().map_or(Vec3::ZERO, |a| a.velocity_at(own_a));
    let closing = va.minus(b.velocity_at(own_b)).dot(n).s();
    if closing <= 0.0 {
        return;
    }
    let ka = a.as_deref().map_or(0.0, |a| a.yielding(own_a, n).s());
    let kb = b.yielding(own_b, n).s();
    let inverse = (r(a.as_deref().map_or(0.0, |a| a.inverse_mass)) + b.inverse_mass).s();
    let mass = (Real::ONE / (r(ka) + kb + inverse).s()).s();
    let rate = (Real::ONE / dt).s();
    let j = r((-(r(RESTITUTION) + 1.0) * closing).s()) * mass;
    let side = |body: &mut Body, control: i32, arm: Vec3, rate: f32| {
        let part = (Real::ONE - (-(j.abs()) / MAX_IMPULSE).exp()).s();
        let mut force = n.times(r(sgn(j)) * MAX_IMPULSE * part);
        let mut arm = arm;
        if body.kind == kind::CAR {
            let share = if control == control::AI_ACTIVE { ARM_AI } else { ARM };
            force.y = (r(force.y) * share.y).s();
            let cg = body.cg_world;
            let turned = |p: f32, c: f32, k: f32| (r(c) + ((r(p) - c) * k).s()).s();
            arm = vec3(
                turned(arm.x, cg.x, share.x),
                turned(arm.y, cg.y, share.y),
                turned(arm.z, cg.z, share.z),
            );
        }
        body.add_force(arm, force, rate);
    };
    if let Some(a) = a.filter(|_| feels_a) {
        side(a, controls[0], arm, rate);
    }
    if feels_b {
        side(b, controls[1], from_b, -rate);
    }
}

/// Which of a pair is where: the body and the pose that a remote car had before the test.
struct Guest {
    id: BodyId,
    own: Option<Mat>,
}

impl Guest {
    /// A remote car of a network game is tested with the pose of the last packet (0x503830).
    fn enter(w: &mut World, id: BodyId) -> Self {
        let body = super::body(&mut w.bodies, id);
        let car = CarId::new(id.i());
        let remote = body.kind == kind::CAR && w.cars[car.i()].control == control::NETWORK;
        let own = remote.then(|| {
            let shown = w.cars[car.i()].shown;
            let s = &mut body.state;
            let own = Mat {
                pos: *s.position[0],
                ..s.attitude[0]
            };
            s.attitude[0] = Mat {
                pos: Vec3::ZERO,
                ..shown
            };
            *s.position[0] = shown.pos;
            own
        });
        Self { id, own }
    }

    fn leave(self, w: &mut World) {
        if let Some(own) = self.own {
            let s = &mut super::body(&mut w.bodies, self.id).state;
            *s.position[0] = own.pos;
            s.attitude[0] = Mat { pos: Vec3::ZERO, ..own };
        }
    }
}

/// 0x503830: a body against several others, one after the other. A remote car that is the first one keeps its borrowed pose, and what the
/// contacts move of it, until all others had their turn.
pub fn pairs(w: &mut World, a: BodyId, others: &[BodyId]) {
    let collides = |w: &mut World, id| super::body(&mut w.bodies, id).may_collide != 0;
    if !collides(w, a) {
        return;
    }
    let first = Guest::enter(w, a);
    for &b in others {
        if collides(w, b) {
            let second = Guest::enter(w, b);
            spheres(w, a, b);
            second.leave(w);
        }
    }
    first.leave(w);
}

/// The test of two bodies in their places.
fn spheres(w: &mut World, a: BodyId, b: BodyId) {
    let (ba, bb) = two(&mut w.bodies, a.i(), b.i());
    let (ba, bb) = (ba.as_mut().expect("a body"), bb.as_mut().expect("a body"));
    let (sa, sb) = two(&mut w.slots, a.i(), b.i());
    let (pa, pb) = (*ba.state.position[0], *bb.state.position[0]);
    let distance = pa.distance_squared(pb).s();
    let prop = match (ba.kind, bb.kind) {
        (_, kind::CAR) => ba.prop,
        (kind::CAR, _) => bb.prop,
        _ => None,
    };
    if let Some(prop) = prop {
        let near = &mut w.props[prop.i()].near_squared;
        if distance < *near {
            *near = distance;
        }
    }
    let reach = r(sa.radius) + sb.radius;
    if distance >= (reach * reach).s() {
        return;
    }
    impact::contact_flag(ba, pb, sb.radius, 0.0, flag::NEAR_BODY);
    impact::contact_flag(bb, pa, sa.radius, 0.0, flag::NEAR_BODY);
    if sa.spheres_placed == 0 {
        place_spheres(sa, ba);
    }
    if sb.spheres_placed == 0 {
        place_spheres(sb, bb);
    }
    // which halves of the first car can touch
    let (mut plus, mut minus) = (true, true);
    if ba.kind == kind::CAR {
        let x = pb.minus(pa).dot(ba.state.attitude[0].right).s();
        if r(x) > r(ba.box_max.x) + bb.box_max.x {
            minus = false;
        } else if r(x) < r(ba.box_min.x) + bb.box_min.x {
            plus = false;
        }
    }
    for i in 0..w.slots[a.i()].spheres.len() {
        for k in 0..w.slots[b.i()].spheres.len() {
            let mut one = w.slots[a.i()].sphere(i);
            let mut other = w.slots[b.i()].sphere(k);
            if plus {
                resolve(w, a, b, one, other);
                other.centre = other_side(w, b, k);
                resolve(w, a, b, one, other);
            }
            if minus {
                one.centre = other_side(w, a, i);
                resolve(w, a, b, one, other);
                other.centre = w.slots[b.i()].sphere(k).centre;
                resolve(w, a, b, one, other);
            }
        }
    }
}

/// Centre of the second sphere of entry `i` of a body, where the body is now.
fn other_side(w: &mut World, id: BodyId, i: usize) -> Vec3 {
    let slot = &w.slots[id.i()];
    let (centre, x) = (slot.sphere(i).centre, slot.spheres[i].x);
    mirrored(centre, x, super::body(&mut w.bodies, id))
}

/// 0x503ff0: flags, separation, impulse and effects of two spheres, if they overlap.
fn resolve(w: &mut World, a: BodyId, b: BodyId, sa: Sphere, sb: Sphere) {
    let Some((point, n, depth)) = overlap(sa, sb) else {
        return;
    };
    let control = |i: BodyId| w.cars.get(i.i()).map_or(0, |c| c.control);
    let controls = [control(a), control(b)];
    let (ba, bb) = two(&mut w.bodies, a.i(), b.i());
    let (ba, bb) = (ba.as_mut().expect("a body"), bb.as_mut().expect("a body"));
    if !w.session.collisions && ba.kind == kind::CAR && bb.kind == kind::CAR {
        return;
    }
    let (slot_a, slot_b) = two(&mut w.slots, a.i(), b.i());
    let (pa, pb) = (*ba.state.position[0], *bb.state.position[0]);
    let facing = ba.state.attitude[0].forward.dot(n).s();
    impact::contact_flag(ba, pb, slot_b.radius, facing, flag::BODY);
    let facing = bb.state.attitude[0].forward.dot(n).s();
    impact::contact_flag(bb, pa, slot_a.radius, facing, flag::BODY);
    let arm = point.minus(pa);
    separate(Some(ba), bb, pa, n, depth, arm);
    let moved = *ba.state.position[0];
    collide(Some(ba), bb, controls, moved, n, arm, w.clock.substep);
    place_spheres(slot_a, ba);
    place_spheres(slot_b, bb);
    impact::bodies(w, a, b, Contact { point, normal: n });
}
