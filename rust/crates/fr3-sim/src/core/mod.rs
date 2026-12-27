//! Rigid bodies: step order, integrator, damping, mass, inertia, lists, settling (`physics-core.md`). Owner: sim-core.

mod init;
mod integrator;
mod lists;
mod mass;
mod place;

pub use init::{Shape, create_body, init_body, init_slot, reset_slot};
pub use lists::{refile, set_active};
pub use mass::mass_properties;
pub use place::{align_to_ground, reset_points, set_matrix, set_position};

use crate::world::body::Physics;
use crate::world::{Body, BodyId, CarId, World};
use crate::{collision, drivetrain, tyres};
use fr3_base::mem::Cell16;
use fr3_base::{Vec3, r};

/// Values of [`Body::kind`].
pub mod kind {
    /// A prop; its contact points are the corners of its box.
    pub const PROP: u8 = 2;
    /// A car.
    pub const CAR: u8 = 5;
}

/// Limit of the coordinates (0x57bce8), also the value that replaces a bad one.
const MAX_POSITION: f32 = 99999.0;
/// Limit of velocities and spins (0x57bcf0).
const MAX_SPEED: f32 = 9999.0;
/// Shortest rate of the substeps, 0x5948ac.
pub(crate) const MIN_RATE: i32 = 50;

/// The body in a slot.
///
/// # Panics
/// When the slot is empty.
pub(crate) fn body_mut(w: &mut World, id: BodyId) -> &mut Body {
    w.bodies[id.i()].as_mut().expect("the slot has a body")
}

/// Bodies of all lists in walking order.
fn active(physics: &Physics) -> Vec<BodyId> {
    physics.lists.concat()
}

/// 0x4fd070: latches of the substep, then the ground queries of all points ([`crate::collision::ground_points`]).
pub fn prologue(w: &mut World, k: i32) {
    for id in active(&w.physics) {
        latch(w, id);
        collision::ground_points(w, id);
        if k == 0 {
            let s = &mut w.slots[id.i()];
            s.mark_2cc = 0;
            s.wall_hit = 0;
            s.car_hit = 0;
            s.body_on_ground = 0;
            s.mark_2dc = 0;
            s.backfire = 0;
            s.gear_changed = 0;
            s.mark_2e8 = 0;
            s.mark_2ec = 0;
        }
    }
}

/// The first half of 0x4fd070 for one body: what the forces of the substep are related to, pose, centre of gravity and spin at its start.
pub fn latch(w: &mut World, id: BodyId) {
    let body = body_mut(w, id);
    let m = body.state.attitude[0];
    body.cg_world = m.rotate(body.cg);
    body.w_world = m.rotate(*body.state.angular_velocity[0]);
    body.heading = r(m.forward.x).atan2(m.forward.z).s();
    for p in &mut body.points {
        p.world = m.rotate(*p.position[0]);
        if let Some(wheel) = &mut p.wheel {
            wheel.anchor_world = m.rotate(wheel.anchor);
        }
    }
    if let Some(prop) = body.prop {
        w.props[prop.i()].near_squared = f32::MAX;
    }
    w.slots[id.i()].spheres_placed = 0;
}

/// 0x4fd5e0: ground response, contacts, integration, list upkeep, guard.
pub fn step(w: &mut World, k: i32) {
    for id in active(&w.physics) {
        let body = body_mut(w, id);
        if k == 0 {
            body.contact_range = f32::MAX;
            body.contact_flags = 1;
        }
        let is_car = body.kind == kind::CAR;
        collision::ground_response(w, id);
        if is_car {
            tyres::wheels_on_ground(w, CarId::new(id.i()));
        }
    }
    for contact in contacts(w) {
        match contact {
            Contact::Walls(car) => collision::walls(w, car),
            Contact::Pairs(a, others) => collision::pairs(w, a, &others),
        }
    }
    for id in active(&w.physics) {
        integrate(w, id);
        if body_mut(w, id).kind == kind::CAR {
            tyres::angular_damping(w, CarId::new(id.i()));
        }
        let state = &mut body_mut(w, id).state;
        state.force[0] = Cell16::default();
        state.torque[0] = Cell16::default();
    }
    lists::refile(w);
    guard(w);
}

/// What 0x4fd5e0 tests in its second pass.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Contact {
    /// A car against the walls of its cell.
    Walls(BodyId),
    /// A body against others, in this order (one call of 0x503830).
    Pairs(BodyId, Vec<BodyId>),
}

/// The contact tests of a substep in the original's order: walls of every car, then its pairs with the rest of its list and with the whole
/// next list. The list after the last is the first.
pub fn contacts(w: &World) -> Vec<Contact> {
    let lists = &w.physics.lists;
    let mut out = Vec::new();
    for (i, list) in lists.iter().enumerate() {
        for (n, &a) in list.iter().enumerate() {
            if w.bodies[a.i()].as_ref().is_some_and(|b| b.kind == kind::CAR) {
                out.push(Contact::Walls(a));
            }
            for others in [&list[n + 1..], &lists[(i + 1) % lists.len()]] {
                if !others.is_empty() {
                    out.push(Contact::Pairs(a, others.to_vec()));
                }
            }
        }
    }
    out
}

/// One substep of one body: 0x4ff090 for a car, 0x4ff7d0 and the energy 0x5013e0 for a prop.
pub fn integrate(w: &mut World, id: BodyId) {
    let dt = w.clock.substep;
    if body_mut(w, id).kind == kind::CAR {
        integrator::step_car(w, CarId::new(id.i()), dt);
    } else {
        let body = body_mut(w, id);
        integrator::step_prop(body, dt);
        body.energy = energy(body);
    }
}

/// 0x4fe350: force `d * k` at `point`, an offset from the model origin in world axes, into the accumulators of stage 0.
pub fn add_force(w: &mut World, body: BodyId, point: Vec3, d: Vec3, k: f32) {
    body_mut(w, body).add_force(point, d, k);
}

impl Body {
    /// See [`add_force`].
    pub fn add_force(&mut self, point: Vec3, d: Vec3, k: f32) {
        let arm = point.minus(self.cg_world);
        let f = &mut self.state.force[0].0;
        f.x = (r((r(d.x) * k).s()) + f.x).s();
        f.y = (r(d.y) * k + f.y).s();
        f.z = (r(d.z) * k + f.z).s();
        let t = &mut self.state.torque[0].0;
        *t = t.plus_scaled(d.cross(arm), r(k));
    }
}

/// 0x5013e0: "energy" of a prop, the priority with which its body is kept: speeds, not their squares.
fn energy(body: &Body) -> f32 {
    let s = &body.state;
    let spin = (s.inverse_inertia.rotate(*s.angular_velocity[0]).length() * 0.5f32).s();
    let speed = (s.velocity[0].length() * (0.5 * r(body.mass)).s()).s();
    let mut lowest = f32::MAX;
    for p in body.points.iter().filter(|p| p.in_use != 0) {
        let height = r((r(p.world.y) + s.position[0].y).s()) - p.ground.y;
        if height < lowest {
            lowest = height.s();
        }
    }
    let height = (r(body.mass) * lowest * 9.81f32).s();
    (r(spin) + speed + if 0.0 < height { height } else { 0.0 }).s()
}

/// 0x4fcb90: replaces numbers that are out of range or not numbers, and takes such a body out of play.
pub fn guard(w: &mut World) {
    fn clean(v: &mut Vec3, limit: f32, value: f32) -> bool {
        let ok = |x: f32| x >= -limit && x <= limit;
        let bad = !(ok(v.x) && ok(v.y) && ok(v.z));
        if bad {
            *v = v.map(|x| if ok(x) { x } else { value });
        }
        bad
    }
    for i in 0..w.physics.lists.len() {
        for id in w.physics.lists[i].clone() {
            let s = &mut body_mut(w, id).state;
            let position = clean(&mut s.position[0], MAX_POSITION, MAX_POSITION);
            let velocity = clean(&mut s.velocity[0], MAX_SPEED, 0.0);
            let spin = clean(&mut s.angular_velocity[0], MAX_SPEED, 0.0);
            if position || velocity || spin {
                set_active(w, id, false);
                // the walk goes on behind the body in its new list, the dead one: the rest of this list is not looked at
                break;
            }
        }
    }
}

/// 0x4f9eb0: 150 substeps that settle the cars before a race.
pub fn settle(w: &mut World) {
    w.clock.system_state = 5;
    w.clock.set_tick(1.0 / 30.0);
    w.clock.set_substep((1.0 / fr3_base::Real::int(MIN_RATE)).s());
    let mut left = (3.0 / r(w.clock.substep)).s();
    while left > 0.0 {
        prologue(w, 0);
        step(w, 0);
        drivetrain::model_step(w, 0);
        left = (r(left) - 1.0).s();
    }
    for car in w.car_ids() {
        let travel = w.slots[car.i()].wheel_travel;
        reset_slot(w, BodyId::new(car.i()), false);
        w.slots[car.i()].wheel_travel = travel;
    }
    w.clock.system_state = 6;
}
