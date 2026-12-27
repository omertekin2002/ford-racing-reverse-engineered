//! The stages of a decision (0x4e6a10, `ai-driver.md` 6) and the ordinary behaviour, the racing line.

use super::{Pedals, Plan, Stage, Steer, View, behaviour, boost, gaps, level, recover, traffic, unit, within};
use crate::world::modes::mode;
use crate::world::race::race_state;
use crate::world::{CarId, World};
use fr3_base::num::wrap01;
use fr3_base::{Real, r};

/// 0x4e6a10: grid, recovery, traffic, racing line: the first that has something to do.
pub(super) fn think(w: &mut World, car: CarId, view: &mut View, plan: &mut Plan) {
    if waits(w) {
        rev(w, car, plan);
        return;
    }
    recover::recover(w, car, view, plan);
    if plan.stage == Stage::Drive {
        on_road(w, car, view, plan);
        plan.stage = Stage::Done;
    }
}

/// 0x4ebe50: the cars stand on the grid. The attract demo, without a human, drives during its whole race in state 2.
fn waits(w: &World) -> bool {
    match w.flow.race_state {
        race_state::PRE_RACE | race_state::FRONT_END => true,
        race_state::LOADING => w.session.humans > 0,
        _ => false,
    }
}

/// 0x4e8360: the engine revs up and down with the phase of its crank.
fn rev(w: &World, car: CarId, plan: &mut Plan) {
    let c = &w.cars[car.i()];
    let wave = (r(w.models[car.i()].crank) * 0.01f32).sin_plus_one();
    plan.direction = c.matrix.forward;
    plan.steer = Some(Steer::Direction);
    plan.brake = 0.0;
    plan.pedals = Some(Pedals::Final);
    plan.behaviour = behaviour::GRID;
    plan.stage = Stage::Done;
    plan.acceleration = (wave * 0.5f32 * c.braking_limit).s();
}

/// 0x4e6a90. (Before the gaps the original also scans the corners for 0x4e8ee0; nothing reads the result.)
fn on_road(w: &mut World, car: CarId, view: &mut View, plan: &mut Plan) {
    if w.mode() == mode::RACING_BOOST {
        boost::update(w, car);
    }
    gaps::choose(w, car, view);
    if view.beside {
        traffic::alongside(w, car, view, plan);
    } else if !traffic::traffic(w, car, view, plan) {
        follow_line(w, car, view, plan);
    }
}

/// 0x4e7380: along the racing line. Each car weaves about it, once per lap, with its own phase; the slower the car, the more it keeps the offset it has.
pub(super) fn follow_line(w: &World, car: CarId, view: &View, plan: &mut Plan) {
    let c = &w.cars[car.i()];
    let now = c.line_distance;
    let part = unit(((r(c.speed) + -10.0f32) * 0.033_333_335f32).s());

    let index = Real::int(w.drivers[car.i()].grid_index);
    let phase = wrap01((index * 0.16f32 * 14.0f32 + c.u).s());
    let past_half = (r(phase.max(0.5)) + -0.5f32).s();
    let triangle = (r(phase.min(0.5)) - past_half) * 2.0f32 * 2.0f32 + -1.0f32;
    // the original asks for the level again (0x4a1520), which is that of the session
    let weave = (triangle * level(w).line_variation).s();

    let edge = (r(view.half_width) + -1.0f32).s();
    let edge = if edge > 0.0 { edge } else { 0.0 };
    let limit = |x: f32, start: f32| {
        let lo = if -edge < start { -edge } else { start };
        let hi = if edge > start { edge } else { start };
        within(x, lo, hi)
    };
    let weave = limit(weave, c.line_offset);
    let offset = ((r(weave) - now) * part + now).s();
    plan.offset = limit(offset, now);
    plan.steer = Some(Steer::Offset);
    plan.pedals = Some(Pedals::Speed);
    plan.speed = w.session.ai_speed;
    plan.behaviour = behaviour::RACING_LINE;
    plan.stage = Stage::Done;
}
