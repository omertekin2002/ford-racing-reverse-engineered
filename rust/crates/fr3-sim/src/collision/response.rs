//! Impulses, and body points and prop corners on the ground (`collision.md` 5, 8.3).

use crate::core::kind;
use crate::world::{Body, BodyId, World};
use fr3_base::{Real, Vec3, r};

/// Sliding friction of props counts by a quarter (0x57be20).
const PROP_FRICTION: f32 = 0.25;
/// `Clock::system_state` while the cars settle.
const SETTLING: i32 = 5;

impl Body {
    /// Velocity of the material point at `arm` from the centre of gravity, with the spin of the start of the substep.
    pub(super) fn velocity_at(&self, arm: Vec3) -> Vec3 {
        self.state.velocity[0].plus(arm.cross(self.w_world))
    }

    /// How easily an impulse along `n` at `arm` turns the body: `dot(cross(W * cross(arm, n), arm), n)`.
    pub(super) fn yielding(&self, arm: Vec3, n: Vec3) -> Real {
        self.state.inverse_world_inertia[0]
            .rotate(arm.cross(n))
            .cross(arm)
            .dot(n)
    }

    /// 0x503690 (cars), 0x5035b0: an impulse at `arm`; it changes velocity and spin at once.
    pub(super) fn impulse(&mut self, j: Vec3, arm: Vec3) {
        let s = &mut self.state;
        *s.velocity[0] = s.velocity[0].plus_scaled(j, r(self.inverse_mass));
        let turn = s.attitude[0].unrotate(j.cross(arm));
        *s.angular_momentum[0] = s.angular_momentum[0].plus(turn);
        let spin = s.inverse_world_inertia[0].rotate(*s.angular_momentum[0]).into();
        if self.kind == kind::CAR {
            // the last of the five stages is left out
            s.angular_velocity[..4].fill(spin);
        } else {
            s.angular_velocity[0] = spin;
        }
    }

    /// 0x503400 (cars), 0x503250: stops the movement of a point into the ground.
    fn stop_point(&mut self, i: usize) {
        let p = &self.points[i];
        let (n, arm, bounce) = (p.normal, p.world.minus(self.cg_world), p.restitution);
        let into = self.velocity_at(arm).dot(n).s();
        if into > 0.0 {
            return;
        }
        let k = self.yielding(arm, n).s();
        let j = r((-(r(bounce) + 1.0) * into).s()) / (r(self.inverse_mass) + k);
        self.impulse(n.times(j), arm);
        let a = &mut self.state.acceleration[0].0;
        let into = a.dot(n).s();
        if into < 0.0 {
            *a = a.plus_scaled(n, r(-into));
        }
    }

    /// Distance of a point from the plane of its ground; negative below it. The sum for x is the only one that is not stored.
    fn depth(&self, i: usize) -> f32 {
        let (p, pos) = (&self.points[i], *self.state.position[0]);
        let mut d = pos.plus(p.world).minus(p.ground);
        d.x = (r(pos.x) + p.world.x - p.ground.x).s();
        d.dot(p.normal).s()
    }

    /// Lifts the body out of the ground by its deepest point. Returns the points that touch.
    fn lift(&mut self, points: std::ops::Range<usize>) -> Vec<usize> {
        let (mut deepest, mut at) = (f32::MAX, 0);
        let mut touching = Vec::new();
        self.touching = 0;
        for i in points {
            self.points[i].grounded = 0;
            if self.points[i].in_use == 0 {
                continue;
            }
            let d = self.depth(i);
            if d < 0.0 {
                if d < deepest {
                    (deepest, at) = (d, i);
                }
                touching.push(i);
            }
        }
        self.touching = touching.len() as u8;
        if !touching.is_empty() {
            let pos = &mut self.state.position[0].0;
            *pos = pos.plus_scaled(self.points[at].normal, r(-deepest));
        }
        touching
    }

    /// Friction of a point against the movement along the ground. `arm`: where the velocity is taken.
    fn drag_point(&mut self, i: usize, arm: Vec3, k: f32) {
        let p = &self.points[i];
        let v = self.velocity_at(arm);
        let away = -v.dot(p.normal);
        let along = v.plus_scaled(p.normal, away);
        let force = along.times(-r(p.friction));
        self.add_force(p.world, force, k);
    }
}

/// 0x502760, first part, or 0x5023d0 for props: body points on the ground. Cars go on with
/// `tyres::wheels_on_ground`.
pub fn ground_response(w: &mut World, id: BodyId) {
    let rate = r(w.clock.inverse_substep);
    let settling = w.clock.system_state == SETTLING;
    let body = super::body(&mut w.bodies, id);
    if body.kind == kind::CAR {
        let points = body.lift(4..body.points.len());
        for i in points {
            body.stop_point(i);
            if body.points[i].friction > 0.0 {
                // the arm from the origin instead of the centre of gravity (sic)
                let k = (rate * body.mass).s();
                body.drag_point(i, body.points[i].world, k);
                body.points[i].grounded = 1;
                if !settling {
                    w.slots[id.i()].body_on_ground = 1;
                }
            }
        }
    } else {
        for i in body.lift(0..body.points.len()) {
            body.stop_point(i);
            let arm = body.points[i].world.minus(body.cg_world);
            let k = (rate * PROP_FRICTION * body.mass).s();
            body.drag_point(i, arm, k);
            body.points[i].grounded = 1;
        }
    }
}
