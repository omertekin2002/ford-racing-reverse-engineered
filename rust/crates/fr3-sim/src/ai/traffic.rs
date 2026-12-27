//! Behaviour behind and beside other cars (`ai-driver.md` 6.2).

use super::{
    Pedals, Plan, Stage, Steer, View, ahead, behaviour, lateral, node_offset_ahead, think, unit, width, within,
};
use crate::track::line;
use crate::world::{CarId, World};
use fr3_base::num::sgn;
use fr3_base::r;

/// Metres to the target below which a driver only brakes, and that he always wants.
const CLOSE: f32 = 5.0;

/// 0x4e6e40: passes or follows the target. False when it does not matter.
pub(super) fn traffic(w: &mut World, car: CarId, view: &mut View, plan: &mut Plan) -> bool {
    if view.target.is_none() {
        return false;
    }
    let c = &w.cars[car.i()];
    let (speed, limit) = (c.speed, c.braking_limit);
    let node = c.node as usize;
    let mut time_factor = 1.0f32;
    let mut wants = false;
    if view.found {
        // two arcs lead to the middle of the gap; how long does the car need for them, how long has it got?
        let half = (r(width(w, car)) * 0.5f32).s();
        let radius = if limit > 0.0 {
            (r(speed) * speed / limit).s()
        } else {
            0.0
        };
        let radius = r(radius) + half;
        let radius = if radius < 5.0 { 5.0 } else { radius.s().min(1000.0) };
        let shift = (r(view.gap_target) - lateral(c)).s();
        view.in_gap = inside(w, car, view);
        wants = view.in_gap;
        if view.closing > 0.0 {
            let share = ((r(radius) - (r(shift) * 0.5f32).abs()) / radius).s();
            let share = if share > 0.0 { r(share).sqrt().s() } else { 0.0 };
            let turn = r(share).acos() * 0.159_154_94f32;
            let need = (turn * (r(radius) * 6.283_185_5f32) * 2.0f32 / speed + 0.5f32).s();
            view.spare = (r(view.time) - need).s();
            // written so that a standing car, whose need is infinite or no number, is treated as the original does
            let ample = view.spare >= 10.0;
            if !ample {
                if view.time > need && need != 0.0 {
                    time_factor = (r(view.time) / need).s();
                }
                time_factor = within(time_factor, 0.5, 100.0);
                view.radius = (r(radius) * time_factor).s();
            }
            wants = true;
        }
        hold_gap(w, car, view);
    }
    if !view.in_gap {
        let bend = w.line.radius[node];
        let middle = (r(view.gap.1) - view.gap.0) * 0.5f32 + view.gap.0;
        if bend < 500.0 && sgn(middle) == sgn(bend) {
            // no pass is begun towards that side of a bend
            return time_factor <= 0.5 && follow_car(w, car, view, plan);
        }
    }
    if wants && view.found {
        pass_car(w, car, view, plan);
        true
    } else {
        follow_car(w, car, view, plan)
    }
}

/// 0x4e9d40: the car is inside the chosen gap with its whole width.
fn inside(w: &World, car: CarId, view: &View) -> bool {
    let at = lateral(&w.cars[car.i()]);
    let half = r(width(w, car)) * 0.5f32;
    at - half >= view.gap.0 && (at + half).s() <= view.gap.1
}

/// 0x4e6db0: another gap than the last one is only taken when more than half a second is left.
fn hold_gap(w: &mut World, car: CarId, view: &mut View) {
    let driver = &mut w.drivers[car.i()];
    if view.in_gap || !view.found {
        view.found |= view.in_gap;
        return;
    }
    if driver.committed_gap >= 0 && driver.gap == driver.committed_gap {
        return;
    }
    if view.spare > 0.5 {
        driver.committed_gap = driver.gap;
    } else {
        view.found = false;
    }
}

/// 0x4e7150: slows down behind the target. False while it is far enough away.
fn follow_car(w: &World, car: CarId, view: &View, plan: &mut Plan) -> bool {
    let Some(target) = view.target else { return false };
    let c = &w.cars[car.i()];
    let (speed, limit) = (c.speed, c.braking_limit);
    let other = w.cars[target.i()].speed;
    let wanted = if limit > 0.0 {
        (r(view.closing) / limit * view.closing + CLOSE).s()
    } else {
        CLOSE
    };
    if view.distance < CLOSE && speed > 5.0 {
        tuck_in(w, car, plan);
        return true;
    }
    if view.distance >= wanted {
        return false;
    }
    think::follow_line(w, car, view, plan);
    let half = (r(wanted) * 0.5f32).s();
    let target_speed = if view.distance < half || r(limit) * 0.5f32 < view.closing {
        (r(speed) - r(view.closing) * 1.1f32).s()
    } else {
        let part = unit(((r(view.distance) - half) / half).s());
        ((r(speed) - other) * part + other).s()
    };
    plan.speed = if target_speed > 0.0 { target_speed } else { 0.0 };
    plan.behaviour = behaviour::FOLLOW;
    plan.pedals = Some(Pedals::Speed);
    true
}

/// 0x4e78e0: full braking at the present offset.
pub(super) fn tuck_in(w: &World, car: CarId, plan: &mut Plan) {
    plan.speed = 0.0;
    plan.pedals = Some(Pedals::Speed);
    plan.steer = Some(Steer::Offset);
    plan.behaviour = behaviour::TUCK_IN;
    plan.stage = Stage::Done;
    plan.offset = w.cars[car.i()].line_distance;
}

/// 0x4e7670: beside the target: into the gap.
pub(super) fn alongside(w: &World, car: CarId, view: &View, plan: &mut Plan) {
    let own = node_offset_ahead(w, car, w.cars[car.i()].speed);
    let offset = (r(view.gap_target) - own).s();
    steer_to(w, plan, within(offset, view.gap.0, view.gap.1));
    plan.behaviour = behaviour::ALONGSIDE;
}

/// 0x4e7760: towards the gap, or straight on in it.
fn pass_car(w: &World, car: CarId, view: &View, plan: &mut Plan) {
    let c = &w.cars[car.i()];
    let speed = c.speed;
    let offset = if view.in_gap {
        let half = (r(speed) * 0.5f32).s().max(1.0);
        let u = ahead(w, c.u, half);
        (r(c.line_offset) + c.line_distance - w.line.line[line::node(&w.line, u)]).s()
    } else {
        // how far the arc leaves the tangent in a second
        let at = lateral(c).s();
        let square = (r(view.radius) * view.radius - r(speed) * speed).s().max(1.0);
        let sagitta = (r(view.radius) - r(square).sqrt()).s();
        let sagitta = if sagitta > 0.0 { sagitta } else { 0.0 };
        sgn(r(view.gap_target) - at) * sagitta
    };
    steer_to(w, plan, offset);
    plan.behaviour = behaviour::PASS;
}

fn steer_to(w: &World, plan: &mut Plan, offset: f32) {
    plan.steer = Some(Steer::Offset);
    plan.offset = offset;
    plan.pedals = Some(Pedals::Speed);
    plan.speed = w.session.ai_speed;
    plan.stage = Stage::Done;
}
