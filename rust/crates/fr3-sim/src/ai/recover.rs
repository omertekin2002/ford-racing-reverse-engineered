//! Back to the road and into its direction (`ai-driver.md` 6, stage 3).

use super::{Pedals, Plan, Stage, Steer, View, ahead, behaviour, heading, lateral, road, steer, traffic, unit};
use crate::drivetrain::{handbrake_off, handbrake_on};
use crate::track::line;
use crate::world::{CarId, World};
use fr3_base::num::sgn;
use fr3_base::{Real, r};

/// Bits of [`crate::world::Body::contact_flags`]: the nose touches a wall; the tail touches one or is near one.
const NOSE: i32 = 0x02;
const TAIL: i32 = 0x44;
/// Longest time of backing off, s.
const REVERSE_TIME: f32 = 10.0;

/// Values of [`crate::world::Driver::turn`].
mod turn {
    /// Full lock to the left.
    pub const LEFT: i32 = 1;
    /// Towards the edge of the road behind the car.
    pub const BACK: i32 = 2;
    /// Full lock to the right.
    pub const RIGHT: i32 = 3;
}

/// 0x4e67b0: backs off from a wall, comes back to the road, turns round. Leaves [`Stage::Drive`] when none of it is needed.
pub(super) fn recover(w: &mut World, car: CarId, view: &mut View, plan: &mut Plan) {
    let i = car.i();
    view.heading = heading(w, car).s();
    view.lateral = lateral(&w.cars[i]).s();
    view.half_width = (r(road(w, car)) * 0.5f32).s();
    plan.stage = Stage::Drive;

    let body = w.body(car);
    let (nose, tail) = (body.contact_flags & NOSE != 0, body.contact_flags & TAIL != 0);
    let against_wall = body.contact_dot.abs() > 0.707;
    if !(nose && tail) {
        if w.cars[i].behaviour == behaviour::REVERSE {
            if tail || w.drivers[i].reverse_timer <= 0.0 {
                w.cars[i].behaviour = behaviour::NONE;
            } else {
                reverse(w, car, plan);
            }
        } else if w.cars[i].speed < 20.0 && nose && (view.heading <= 0.0 || against_wall) {
            w.drivers[i].reverse_timer = REVERSE_TIME;
            reverse(w, car, plan);
        }
    }
    if plan.stage != Stage::Done {
        let half = (r(steer::extent(w, car)) * 0.5f32).s();
        if r(view.lateral).abs() > r(view.half_width) + half {
            off_road(w, car, view, plan);
        }
    }
    let wrong = w.cars[i].behaviour == behaviour::SPIN_TURN || r(view.heading) < Real::new(-0.1);
    if plan.stage != Stage::Done && wrong {
        wrong_way(w, car, plan);
        plan.stage = Stage::Done;
    } else if w.models[i].handbrake > 0.0 {
        handbrake_off(&mut w.models[i]);
        w.drivers[i].turn = turn::BACK;
    }
}

/// 0x4e81f0: backwards with full lock to the left until the car looks along the road.
fn reverse(w: &mut World, car: CarId, plan: &mut Plan) {
    if !steer::keep_wheels(w, car, plan, 1.0) {
        let c = &w.cars[car.i()];
        let mut timer = (r(w.drivers[car.i()].reverse_timer) - w.clock.substep).s();
        if heading(w, car) > 0.92f32 {
            plan.direction = c.matrix.forward;
            timer = 0.0;
        } else {
            plan.direction = c.matrix.right.times(-10.0f32);
        }
        plan.steer = Some(Steer::Direction);
        w.drivers[car.i()].reverse_timer = timer;
    }
    plan.speed = 10.0;
    plan.pedals = Some(Pedals::Final);
    plan.behaviour = behaviour::REVERSE;
    plan.stage = Stage::Done;
    // the full brake pedal: a standing car then selects reverse
    plan.brake = -w.cars[car.i()].braking_limit;
}

/// 0x4e8050: towards the road; first turned round when the car looks away from it.
fn off_road(w: &mut World, car: CarId, view: &View, plan: &mut Plan) {
    let c = &w.cars[car.i()];
    let at = lateral(c).s();
    let beyond = (-(r(at) - r(sgn(at)) * view.half_width)).s();
    let far = beyond.abs().min(5.0);
    let u = ahead(w, c.u, (1.0f32 - r(far) * 0.2f32) * 10.0f32);
    let to_road = line::centre(&w.line, u).minus(c.matrix.pos).unit();
    if c.matrix.forward.dot(to_road) < 0.5 && spin_turn(w, car, view, plan) {
        return;
    }
    plan.steer = Some(Steer::Offset);
    plan.offset = beyond; // of the racing line, not of the centre
    plan.pedals = Some(Pedals::Speed);
    plan.behaviour = behaviour::OFF_ROAD;
    plan.speed = w.session.ai_speed;
    plan.stage = Stage::Done;
}

/// 0x4e7c10: turns with the handbrake. False when the car looks along the road well enough. (The original also clears bytes 0x314 and 0x319
/// of the slot, which nothing sets.)
fn spin_turn(w: &mut World, car: CarId, view: &View, plan: &mut Plan) -> bool {
    let i = car.i();
    let state = &w.body(car).state;
    let yaw = state.attitude[0].unrotate(*state.angular_velocity[0]).y.abs();
    steer::keep_wheels(w, car, plan, -1.0);
    let c = &w.cars[i];
    let speed = c.speed;
    let mut turn = w.drivers[i].turn;
    if turn == turn::BACK {
        let edge = (r(sgn(lateral(c))) * road(w, car) * 0.5f32).s();
        let edge = (r(edge) - r(sgn(edge)) * 3.5f32).s();
        plan.offset = (r(edge) - c.line_offset).s();
        plan.look = (r(unit((r(speed) * 0.066_666_67f32).s())) * -15.0f32 + -5.0f32).s();
        plan.steer = Some(Steer::OffsetAt);
    } else {
        let side = if turn == turn::LEFT { -1.0f32 } else { 1.0 };
        plan.direction = c.matrix.right.times(side);
        plan.steer = Some(Steer::Normalise);
    }
    plan.speed = if view.heading < -0.25 { 30.0 } else { 5.0 };
    if speed > 22.0 {
        turn = if sgn(view.lateral) > 0.0 {
            turn::LEFT
        } else {
            turn::RIGHT
        };
    }
    if yaw > 2.5 || speed < 5.0 {
        turn = turn::BACK;
    }
    let turned = view.heading > 0.707 || (view.heading > 0.2 && yaw < 0.25);
    if turned {
        plan.stage = Stage::Drive;
        turn = turn::BACK;
    } else {
        plan.behaviour = behaviour::SPIN_TURN;
        plan.stage = Stage::Done;
        plan.pedals = Some(Pedals::Speed);
    }
    if turn == turn::BACK {
        handbrake_off(&mut w.models[i]);
    } else {
        handbrake_on(&mut w.models[i]);
    }
    w.drivers[i].turn = turn;
    !turned
}

/// 0x4e8010: against the direction of the race: stops if it rolls backwards, else turns with full lock to the right (0x4e7f70).
fn wrong_way(w: &World, car: CarId, plan: &mut Plan) {
    if steer::keep_wheels(w, car, plan, -1.0) {
        traffic::tuck_in(w, car, plan);
        return;
    }
    let c = &w.cars[car.i()];
    plan.direction = c.matrix.right.times(10.0f32);
    plan.acceleration = (10.0f32 - r(c.speed)).s();
    if plan.acceleration < 0.0 {
        plan.brake = plan.acceleration;
        plan.acceleration = 0.0;
    }
    plan.pedals = Some(Pedals::Final);
    plan.steer = Some(Steer::Direction);
}
