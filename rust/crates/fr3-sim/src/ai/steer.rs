//! From a plan to the controls (`ai-driver.md` 5, 8, 9).

use super::{Pedals, Plan, Steer, ahead, body_record, braking, unit, within};
use crate::track::line;
use crate::world::modes::mode;
use crate::world::{CarId, Wheel, World};
use fr3_base::{Real, r};

/// Farthest look along the road for corners, m.
const FARTHEST: f32 = 1000.0;
/// Radians to degrees and degrees to parts of a right angle (0x57d7f8, 0x57d7fc).
const DEGREES: f32 = 57.295_78;
const RIGHT_ANGLE: f32 = 0.011_111_111;
/// Cosine between travel and body from which a car slides (0x59223c).
const SLIDE: f32 = 0.97;
/// Degrees to radians (0x57d80c).
const RADIANS: f32 = 0.017_453_292;

fn wheel(w: &World, car: CarId, i: usize) -> &Wheel {
    w.body(car).points[i].wheel.as_deref().expect("a car has four wheels")
}

/// 0x4e6ce0: direction, acceleration and brake of a plan.
pub(super) fn apply(w: &World, car: CarId, plan: &mut Plan) {
    match plan.steer {
        Some(Steer::Offset | Steer::OffsetAt) => aim(w, car, plan),
        Some(Steer::Normalise) => plan.direction = plan.direction.unit_fast(),
        Some(Steer::Direction) | None => {}
    }
    if plan.pedals == Some(Pedals::Speed) {
        plan_speed(w, car, plan);
        lift(w, car, plan);
        catch_slide(w, car, plan);
    }
    if w.mode() == mode::OVERTAKE {
        plan.brake = 0.0;
    }
}

/// 0x4e8420: points the wheels where they point already while the car rolls forward (`sign` 1) or backward (-1) at more than 1 m/s.
pub(super) fn keep_wheels(w: &World, car: CarId, plan: &mut Plan, sign: f32) -> bool {
    let c = &w.cars[car.i()];
    if c.matrix.forward.dot(c.velocity) * sign <= 1.0 {
        return false;
    }
    let [left, right] = [0, 1].map(|i| wheel(w, car, i).basis.forward);
    plan.direction = left.plus(right).unit();
    plan.steer = Some(Steer::Direction);
    true
}

/// 0x4e9df0: how far ahead a driver aims, m.
pub(super) fn look_ahead(speed: f32) -> f32 {
    let part = unit(((r(speed) + -7.0f32) * 0.013_333_334f32).s());
    let part = (r(part) * 0.6f32).s();
    let factor = if part > 0.0 {
        (r(part).sqrt() * 0.5f32 + 0.5f32).s()
    } else {
        1.0
    };
    (r(speed) * factor).s().max(1.0)
}

/// 0x4e9ed0: direction to a point beside the racing line.
fn aim(w: &World, car: CarId, plan: &mut Plan) {
    if keep_wheels(w, car, plan, -1.0) {
        return;
    }
    let c = &w.cars[car.i()];
    let distance = if plan.steer == Some(Steer::OffsetAt) {
        plan.look
    } else {
        look_ahead(c.speed)
    };
    let point = line::line_plus(&w.line, ahead(w, c.u, distance), plan.offset, false);
    plan.direction = point.minus(c.matrix.pos).unit();
    plan.steer = Some(Steer::Direction);
}

/// 0x4e8660: greatest speed for a radius at a node, with the cornering limit `g` and the car's grip modifier. The original takes `g` from
/// [`crate::world::Car::cornering_limit`]. The result stays on the stack.
pub fn corner_speed(w: &World, car: CarId, node: usize, radius: f32, g: f32) -> Real {
    let radius = radius.abs();
    let speed = (r(g.max(1.0)) * radius).sqrt().s();
    let record = w.cars[car.i()].record.expect("a car has a record");
    let modifier = w.db.cars[record.i()].ai_lateral_grip;
    let factor = if speed >= 40.0 {
        modifier
    } else {
        let part = unit(((r(speed) + -20.0f32) * 0.05f32).s());
        ((r(modifier) + -1.0f32) * part + 1.0f32).s()
    };
    let g = (r(g) * factor).s();
    let g = (r(w.line.camber[node]).sin() * g + g).s();
    (r(g.max(1.0)) * radius).sqrt()
}

/// 0x4e8780: the least of (corner speed - present speed) over the nodes of the next `distance` metres. A node counts only when it is tighter
/// than all before it. `f32::MAX` without a distance.
fn slowest_corner(w: &World, car: CarId, distance: f32) -> f32 {
    let c = &w.cars[car.i()];
    let distance = within(distance, 0.0, FARTHEST);
    let (mut node, mut at) = (c.node as usize, r(0.0));
    let (mut tightest, mut least) = (f32::MAX, f32::MAX);
    while at < distance {
        if node >= w.line.radius.len() {
            node -= w.line.radius.len();
        }
        let radius = w.line.radius[node].abs();
        if radius < tightest {
            tightest = radius;
            let change = (corner_speed(w, car, node, radius, c.cornering_limit) - c.speed).s();
            least = least.min(change);
        }
        // the sum is tested before it is stored
        at = r(at.s()) + w.line.spacing;
        node += 1;
    }
    least
}

/// 0x4e9fa0: accelerates or brakes by the difference to the slowest corner within the present braking distance, or to the wanted speed.
fn plan_speed(w: &World, car: CarId, plan: &mut Plan) {
    let c = &w.cars[car.i()];
    let (_, distance) = braking(c.speed, 0.0, c.braking_limit);
    let mut change = slowest_corner(w, car, distance);
    if plan.speed < c.speed {
        let wanted = r(plan.speed) - c.speed;
        if wanted < change {
            change = wanted.s();
        }
    }
    (plan.acceleration, plan.brake) = if change < 0.0 { (0.0, change) } else { (change, 0.0) };
    plan.pedals = Some(Pedals::Final);
}

/// 0x4e84f0: half an m/s2 only while the tyres slide at least as far sideways as they spin, and spin at more than 50 %.
fn lift(w: &World, car: CarId, plan: &mut Plan) {
    let (mut spin, mut slide) = (0.0f32, 0.0f32);
    for i in 0..4 {
        let wheel = wheel(w, car, i);
        // 0x512460, 0x5123d0
        slide = slide.max(unit((r(wheel.slip_angle) * DEGREES * RIGHT_ANGLE).s()));
        spin = spin.max(unit((r(wheel.slip) * 0.01f32).s()));
    }
    if slide >= spin && spin > 0.5 {
        plan.acceleration = 0.5;
    }
}

/// 0x4e8580: a sliding car steers along its travel and lifts.
fn catch_slide(w: &World, car: CarId, plan: &mut Plan) {
    let c = &w.cars[car.i()];
    let forward = c.matrix.forward;
    let travel = c.velocity.unit();
    let along = travel.dot(forward).abs().s();
    if c.speed > 5.0 && along < SLIDE {
        // it blends from forward to the travel, by the whole difference
        plan.direction = forward.plus(travel.minus(forward)).unit();
        plan.acceleration = 0.0;
    }
}

/// 0x4e03c0: throttle, brake and steering of a plan, to the car and to its model.
pub(super) fn write_pedals(w: &mut World, car: CarId, plan: &Plan) {
    let limit = w.cars[car.i()].braking_limit;
    let (throttle, brake) = if limit > 0.0 {
        (
            unit((r(plan.acceleration) / limit).s()),
            unit((r(plan.brake).abs() / limit).s()),
        )
    } else {
        (0.0, 0.0)
    };
    // 0x512530 for a standing car: the greatest angle of the wheels
    let record = w.cars[car.i()].record.expect("a car has a record");
    let control = &w.db.controls[w.db.cars[record.i()].control.expect("a car has a control record").i()];
    let lock = (r(control.steering_angle[0]) * RADIANS * control.angle_factor).s();
    let c = &mut w.cars[car.i()];
    let across = c.matrix.right.dot(plan.direction).s();
    let steer = (r(within(across, -lock, lock)) / lock).s();
    c.throttle = throttle;
    c.brake = brake;
    c.steer = steer;
    let m = &mut w.models[car.i()];
    (m.ai_throttle, m.ai_brake) = if throttle > 0.0 { (throttle, 0.0) } else { (0.0, brake) };
    m.steer = steer;
}

/// 0x4e8b80: size of a car across the road, by its width, its length and its heading.
pub(super) fn extent(w: &World, car: CarId) -> f32 {
    let c = &w.cars[car.i()];
    let size = body_record(w, car).dimensions;
    let across = line::across(&w.line, c.u);
    let wide = across.dot(c.matrix.right).abs().s();
    let long = across.dot(c.matrix.forward).abs().s();
    (r(wide) * size.x + r(long) * size.z).s()
}
