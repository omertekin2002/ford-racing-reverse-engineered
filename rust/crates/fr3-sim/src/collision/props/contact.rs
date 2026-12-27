//! Cars, and props that already move, against props at rest (`collision.md` 8.2).

use super::super::pairs::{collide, overlap, separate};
use super::super::{Sphere, body, place_spheres};
use super::{segment, take_body};
use crate::core::{self, Shape, kind};
use crate::world::props::prop_flags;
use crate::world::{Body, BodyId, PropId, World};
use fr3_base::{Vec3, r, vec3};

/// A touch wakes a prop above this speed (m/s) or depth (m) (0x57be5c, 0x57be60).
const SPEED: f32 = 0.25;
const DEPTH: f32 = 0.03;
/// Material number of a prop's body.
const MATERIAL: u8 = 2;

/// The element of a list after `x`; `x` may have been moved to another list in the meantime.
fn next<T: Copy + PartialEq>(list: &[T], x: T) -> Option<T> {
    let i = list.iter().position(|&y| y == x)?;
    list.get(i + 1).copied()
}

/// 0x505a00: cars and awake props against props at rest, once per tick.
pub fn first_contacts(w: &mut World) {
    for list in 0..w.physics.lists.len() {
        let mut current = w.physics.lists[list].first().copied();
        while let Some(id) = current {
            near_props(w, id);
            let own = w.slots[id.i()].list as usize;
            current = next(&w.physics.lists[own], id);
        }
    }
}

/// The props at rest in the segment of a body and the ones next to it.
fn near_props(w: &mut World, id: BodyId) {
    let u = w.slots[id.i()].list_lap_fraction;
    for offset in -1..=1 {
        let Some(s) = segment(w, u, offset) else { return };
        let mut current = w.segments[s].props.first().copied();
        while let Some(prop) = current {
            let p = &w.props[prop.i()];
            if p.flags & prop_flags::IN_PLAY != 0 && p.body.is_none() {
                touch(w, id, prop);
            }
            current = next(&w.segments[s].props, prop);
        }
    }
}

/// All spheres of a body against all of a prop at rest.
fn touch(w: &mut World, id: BodyId, prop: PropId) {
    let b = body(&mut w.bodies, id);
    let (slot, p) = (&mut w.slots[id.i()], &w.props[prop.i()]);
    let reach = r(slot.radius) + p.shape.radius;
    let (m, scale) = (p.matrix, p.scale);
    if reach * reach < m.pos.distance_squared(*b.state.position[0]) {
        return;
    }
    if slot.spheres_placed == 0 {
        place_spheres(slot, b);
    }
    let Some(record) = p.record else { return };
    let spheres = w.db.bodies[record.i()].spheres.clone();
    let (right, width) = (b.state.attitude[0].right, b.scale.x);
    let others = w.slots[id.i()].spheres.clone();
    let mut woken = None;
    for s in spheres {
        let own = vec3((r(s.x) * scale.x).s(), (r(s.y) * scale.y).s(), (r(s.z) * scale.z).s());
        let radius = (r(s.w) * scale.w).s();
        let plus = m.rotate(own).plus(m.pos);
        for (i, other) in others.iter().enumerate() {
            let there = w.slots[id.i()].sphere(i);
            let mut hit = |w: &mut World, own: Vec3, there: Sphere| {
                let own = Sphere { centre: own, radius };
                if let Some(c) = overlap(own, there) {
                    contact(w, id, prop, &mut woken, c);
                    w.slots[id.i()].spheres_placed = 0;
                }
            };
            let mut at = plus;
            hit(w, at, there);
            if own.x != 0.0 {
                let minus = at.plus_scaled(m.right, r(own.x) * -2.0f32);
                hit(w, minus, there);
                at = minus.plus_scaled(m.right, r(own.x) * 2.0f32);
            }
            // the second sphere of the car, twice against the same one of the prop (sic)
            if other.x != 0.0 {
                let centre = there.centre.plus_scaled(right, r(other.x) * -2.0f32 * width);
                let there = Sphere { centre, ..there };
                if own.x != 0.0 {
                    hit(w, at, there);
                }
                hit(w, at, there);
            }
        }
    }
}

/// 0x5060e0: one contact with a prop at rest: wakes it if the touch is hard enough and it can move, then acts like a contact of two bodies.
/// A prop that is not woken is an immovable object.
fn contact(w: &mut World, id: BodyId, prop: PropId, woken: &mut Option<BodyId>, (point, n, depth): (Vec3, Vec3, f32)) {
    let b = body(&mut w.bodies, id);
    let arm = point.minus(*b.state.position[0]).minus(b.cg_world);
    let speed = n.dot(b.velocity_at(arm)).abs();
    let p = &mut w.props[prop.i()];
    let at = p.matrix.pos;
    p.flags |= prop_flags::TOUCHED;
    let moveable = p.material.is_some_and(|m| w.db.materials[m.i()].moveable != 0);
    if (speed > SPEED || depth > DEPTH) && moveable && woken.is_none() {
        *woken = Some(wake(w, id, prop));
        wake_parts(w, id, prop);
    }
    let arm = point.minus(at);
    let control = |i: BodyId| w.cars.get(i.i()).map_or(0, |c| c.control);
    let controls = [0, control(id)];
    let dt = w.clock.substep;
    let act = |a: Option<&mut Body>, b: &mut Body| {
        let mut a = a;
        separate(a.as_deref_mut(), b, at, n, depth, arm);
        collide(a, b, controls, at, n, arm, dt);
    };
    match *woken {
        Some(a) => {
            let (a, b) = super::super::two(&mut w.bodies, a.i(), id.i());
            act(a.as_deref_mut(), b.as_mut().expect("a body"));
        }
        None => act(None, body(&mut w.bodies, id)),
    }
}

/// Gives a prop a dynamic body. The velocity of the body is what its last prop left.
fn wake(w: &mut World, hitter: BodyId, prop: PropId) -> BodyId {
    let id = take_body(w, hitter);
    let p = &w.props[prop.i()];
    let slot = &mut w.slots[id.i()];
    slot.model_id = p.shape.handle as i32;
    slot.radius = p.shape.radius;
    slot.body_record = p.record;
    slot.material = p.material;
    if let Some(record) = p.record {
        slot.masses = w.db.bodies[record.i()].masses.clone();
        slot.spheres = w.db.bodies[record.i()].spheres.clone();
    }
    slot.list_lap_fraction = p.u;
    let shape = Shape {
        prop: Some(prop),
        bounds: p.shape.bounds,
    };
    core::set_active(w, id, true);
    body(&mut w.bodies, id).kind = kind::PROP;
    core::init_body(w, id, shape, MATERIAL);
    w.slots[id.i()].spheres_placed = 0;
    id
}

/// 0x506385..0x506513: wakes some of the other parts of a multi-part object, without an impulse. A part that is woken so leaves the object.
fn wake_parts(w: &mut World, hitter: BodyId, hit: PropId) {
    let p = &w.props[hit.i()];
    let mut part = p.first_child.or(p.parent);
    while let Some(id) = part {
        let p = &mut w.props[id.i()];
        p.flags |= prop_flags::TOUCHED;
        if p.body.is_none() && id != hit {
            wake(w, hitter, id);
            leave_object(w, id);
        }
        let p = &w.props[id.i()];
        part = p.parent.and(p.next_sibling).or(p.first_child);
    }
}

/// 0x4ede70: takes a part out of the list of its parent.
fn leave_object(w: &mut World, id: PropId) {
    let p = &mut w.props[id.i()];
    let (Some(parent), next) = (p.parent.take(), p.next_sibling.take()) else {
        return;
    };
    let mut link = &w.props[parent.i()].first_child;
    let mut before = None;
    while let Some(child) = *link {
        if child == id {
            break;
        }
        before = Some(child);
        link = &w.props[child.i()].next_sibling;
    }
    match before {
        Some(b) => w.props[b.i()].next_sibling = next,
        None => w.props[parent.i()].first_child = next,
    }
}
