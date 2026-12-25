//! What OVERTAKE and RELAY change in a finished plan (`ai-driver.md` 7).

use super::{Plan, View, ahead, braking, lateral, level, node_offset_ahead, road, width, within};
use crate::track::line;
use crate::track::progress::distance_ahead;
use crate::world::car::control;
use crate::world::{CarId, World};
use fr3_base::{Real, r};

/// The next car behind in the order, after the last one the first (0x4e8c30 with 2).
fn next(w: &World, car: CarId) -> CarId {
    let at = w
        .car_order
        .iter()
        .position(|&c| c == car)
        .expect("a car is in the order");
    w.car_order[(at + 1) % w.car_order.len()]
}

/// How far an offset may lead, from the smaller road of two cars, for the width of `car`.
fn free_side(w: &World, car: CarId, other: CarId) -> f32 {
    let half = (r(road(w, other).min(road(w, car))) * 0.5f32).s();
    (r(half) - r(width(w, car)) * 0.5f32).s()
}

/// `offset`, but at most a share of itself that grows with the square of the speed from 10 to 30 m/s.
fn by_speed(w: &World, car: CarId, offset: f32, strength: Option<f32>) -> f32 {
    let part = (r(w.cars[car.i()].speed.clamp(10.0, 30.0)) + -10.0f32) * 0.05f32;
    let square = part * part.s();
    let most = strength.map_or(square, |s| square * s) * offset;
    let most = most.abs().s();
    within(offset, -most, most)
}

/// 0x4eaae0, OVERTAKE: the cars drive at 30 m/s and block the human behind them by the tuning value of the track.
pub(super) fn block(w: &mut World, car: CarId, plan: &mut Plan) {
    let other = next(w, car);
    let (c, o) = (&w.cars[car.i()], &w.cars[other.i()]);
    let apart = ((r(c.progress) - o.progress) * w.line.length).abs();
    if o.control == control::PLAYER_ACTIVE && apart < 200.0 {
        let (own, his) = (lateral(c).s(), lateral(o).s());
        if his.abs() < free_side(w, car, other) {
            let offset = (r(his) - own).s();
            plan.offset = by_speed(w, car, offset, Some(w.session.tuning));
        }
    }
    plan.speed = 30.0;
    let power = level(w).overtake_power;
    let limit = &mut w.cars[car.i()].braking_limit;
    *limit = (r(*limit) * power).s().max(7.0);
}

/// 0x4ea880, RELAY: the car that brings the baton and the partner who waits for it, each with his own rules.
pub(super) fn relay(w: &World, car: CarId, view: &View, plan: &mut Plan) {
    let teams = &w.modes.relay;
    let slot = |list: &[Option<CarId>; 2]| list.iter().position(|&c| c == Some(car));
    let partner = slot(&teams.runner).and_then(|s| teams.partner[s]);
    let runner = slot(&teams.partner).and_then(|s| teams.runner[s]);
    if let Some(partner) = partner {
        bring(w, car, partner, view, plan);
    } else if let Some(runner) = runner {
        wait(w, car, runner, plan);
    }
}

/// The runner: beside his partner, and never past him.
fn bring(w: &World, car: CarId, partner: CarId, view: &View, plan: &mut Plan) {
    beside_partner(w, car, partner, view, plan);
    let gap = distance_ahead(w, car, partner);
    // metres against 10 / length
    if r(w.line.inverse_length) * 10.0f32 >= gap || r(w.line.length) * 0.5f32 <= gap {
        plan.speed = 0.0;
        return;
    }
    plan.speed = f32::MAX;
    let c = &w.cars[car.i()];
    let (_, distance) = braking(c.speed, w.cars[partner.i()].speed, c.braking_limit);
    if distance > 0.0 && r(gap) + -10.0f32 < distance {
        plan.speed = 0.0;
    }
}

/// The partner: 2 m from the centre, at the speed of the runner or a little less, at least 25 m/s.
fn wait(w: &World, car: CarId, runner: CarId, plan: &mut Plan) {
    let (c, o) = (&w.cars[car.i()], &w.cars[runner.i()]);
    let faster = (r(c.speed) - o.speed).s();
    // 0x4f50e0
    let lane = if c.team % 2 == 0 { -2.0f32 } else { 2.0 };
    plan.offset = (r(lane) - node_offset_ahead(w, car, c.speed)).s();
    if r(w.line.inverse_length) * 30.0f32 >= r(c.progress) - o.progress {
        plan.speed = 25.0;
        return;
    }
    if faster > -5.0 {
        plan.speed = (r(o.speed) + -2.5f32).s();
    }
    plan.speed = plan.speed.max(25.0);
}

/// 0x4ea530 (its last argument is always 1): moves over to the partner in front, past a car in between.
fn beside_partner(w: &World, car: CarId, partner: CarId, view: &View, plan: &mut Plan) {
    let (c, o) = (&w.cars[car.i()], &w.cars[partner.i()]);
    if o.progress <= c.progress {
        return;
    }
    let (own, his) = (lateral(c).s(), lateral(o).s());
    let offset = (r(his) - own).s();
    let offset = (r(c.line_distance) + offset).s();
    plan.offset = by_speed(w, car, offset, None);
    let Some(target) = view.target.filter(|_| view.beside) else {
        return;
    };
    let t = &w.cars[target.i()];
    let side = (lateral(t) - own).s();
    let to_him = (r(own) + plan.offset - his).s();
    if side == 0.0 || to_him >= width(w, car) {
        return;
    }
    if t.progress <= c.progress {
        plan.speed = (r(t.speed) + 20.0f32).s();
    } else if t.control == control::AI_ACTIVE {
        plan.speed = (r(t.speed) + -5.0f32).max(Real::from(10.0)).s();
    }
    // 0x4ea4c0: the present lateral, seen from the racing line one second ahead
    let u = ahead(w, c.progress, c.speed);
    let own = (r(c.line_offset) + c.line_distance).s();
    plan.offset = (r(own) - line::line_offset(&w.line, u)).s();
}
