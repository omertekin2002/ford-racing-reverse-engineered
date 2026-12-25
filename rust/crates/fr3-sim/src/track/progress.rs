//! Car updates around the line (`track-progress.md` 3, 4). Owner: sim-track.

use super::{ghost, line, triggers};
use crate::world::car::{CarTick, control, finish};
use crate::world::race::race_state;
use crate::world::{Car, CarId, TrackLine, World};
use crate::{ai, drivetrain, effects, modes, multiplayer};
use fr3_base::num::wrap01;
use fr3_base::{Real, Vec3, r};

/// Speed from which a burning boost shows its flame, m/s (0x55d71c).
const FLAME_SPEED: f32 = 15.0;
/// Growth of the flame per second while the boost burns (0x55d728); it falls by 1.
const FLAME_GROWTH: f32 = 4.0;
/// The wrong-way sign stays hidden this far from the road's edge, m (0x580d48).
const LOST: f32 = 25.0;
/// Product of the headings of road and car below which the sign shows (0x580d54).
const TURNED: Real = Real::new(-0.2);

/// 0x4dfe50 for list 3, every substep.
pub fn update_cars(w: &mut World) {
    for car in w.car_updates.clone() {
        update_car(w, car);
    }
}

/// 0x4dfe50: clocks, mode callback, flames, limits, boost, progress, distance from the line, triggers, ghost, wheel effects.
fn update_car(w: &mut World, car: CarId) {
    if !begin(w, car) {
        effects::car_off(w, car);
        return;
    }
    if w.cars[car.i()].tick != CarTick::None {
        modes::rules(w.flow.race.mode).car_tick(w, car);
    }
    boost_flame(w, car);
    effects::exhausts(w, car);
    match w.cars[car.i()].control {
        control::AI_ACTIVE | control::AI_INACTIVE => {
            ai::car_limits(w, car);
            burn_ai_boost(w, car);
        }
        control::NETWORK => multiplayer::remote_car(w, car),
        _ => {}
    }
    move_along(w, car);
    effects::wheels(w, car);
    drivetrain::exhaust_sounds(w, car);
}

/// First part of the car update: what the slot publishes, and the race clock. False when the car is out of the race: nothing else is updated then.
pub fn begin(w: &mut World, car: CarId) -> bool {
    let c = &mut w.cars[car.i()];
    c.camera_opacity = [1.0; 2];
    let slot = &mut w.slots[car.i()];
    slot.lap_fraction = c.progress;
    slot.list_lap_fraction = c.u;
    slot.node = c.node.into();
    if c.hidden {
        return false;
    }
    if c.finish != finish::FINISHED && w.flow.race_state == race_state::RACING {
        c.race_time = (r(c.race_time) + w.clock.substep).s();
    }
    true
}

/// 0x4e05c0: length of the boost flame.
pub fn boost_flame(w: &mut World, car: CarId) {
    let dt = w.clock.substep;
    let c = &mut w.cars[car.i()];
    c.flame = if c.speed >= FLAME_SPEED && c.boost_time > 0.0 {
        (r(dt) * FLAME_GROWTH + c.flame).s().min(1.0)
    } else {
        (r(c.flame) - dt).s().max(0.0)
    };
}

/// 0x4dd6b0: time left of the boost of an AI car.
pub fn burn_ai_boost(w: &mut World, car: CarId) {
    let c = &mut w.cars[car.i()];
    if w.flow.race_state != race_state::RACING {
        c.boost_time = 0.0;
    } else if c.boost_time > 0.0 {
        c.boost_time = (r(c.boost_time) - w.clock.substep).s().max(0.0);
    } else {
        return;
    }
    if c.boost_time == 0.0 {
        w.models[car.i()].boost = 0.0;
    }
}

/// The part of the car update that belongs to the track: progress, start of the first lap, distance from the line, lap clock, triggers, ghost.
pub fn move_along(w: &mut World, car: CarId) {
    progress(w, car);
    let c = &mut w.cars[car.i()];
    if c.finish == finish::GRID && c.progress > 0.0 {
        c.finish = finish::RACING;
    }
    lateral(w, car);
    let c = &mut w.cars[car.i()];
    if c.finish == finish::RACING && w.flow.race_state == race_state::RACING {
        c.lap_time = (r(c.lap_time) + w.clock.substep).s();
        triggers::check(w, car, false);
        if touched(&w.cars[car.i()], 0.0) {
            ghost::crossed_line(w, car);
        }
    }
}

/// 0x4df590: the car passed lap fraction `at` in this substep, forwards or backwards.
pub fn touched(c: &Car, at: f32) -> bool {
    let (total, before, u, old) = (c.progress, c.previous_progress, c.u, c.previous_u);
    if total == before {
        false
    } else if total > before {
        triggers::passed(c, at)
    } else if old < u {
        at < old || at >= u
    } else {
        at < old && at >= u
    }
}

/// 0x4d2770 for any entity (cars and awake props): projects `pos` on the segment of `node` and moves the total and the lap fraction by at most
/// that segment.
pub fn follow(line: &TrackLine, pos: Vec3, node: &mut i16, total: &mut f32, u: &mut f32) {
    // a prop of a mode that never moved has node -1: the original reads the entry before the first one
    let i = (*node).rem_euclid(line.u.len() as i16) as usize;
    let j = (i + 1) % line.u.len();
    let along = pos.minus(line.points[i].0).dot(line::forward_in(line, i, *u)).s();
    let (from, mut to) = (line.u[i], line.u[j]);
    if to < from {
        to = (r(to) + 1.0).s();
    }
    let q = r(along) / line.spacing;
    let q = if q < Real::new(-0.001) {
        -0.001
    } else {
        let q = q.s();
        if q > 1.001 { 1.001 } else { q }
    };
    let new = wrap01(((r(to) - from) * q + from).s());
    let mut step = (r(new) - *u).s();
    if r(new) - *u > 0.5 {
        step = (r(step) - 1.0).s();
    }
    if step < -0.5 {
        step = (r(step) + 1.0).s();
    }
    *total = (r(*total) + step).s();
    *u = new;
    *node = line::node(line, new) as i16;
}

/// 0x4d2770: moves the progress of a car along its segment.
pub fn progress(w: &mut World, car: CarId) {
    let c = &mut w.cars[car.i()];
    (c.previous_progress, c.previous_u) = (c.progress, c.u);
    follow(&w.line, c.matrix.pos, &mut c.node, &mut c.progress, &mut c.u);
    let slot = &mut w.slots[car.i()];
    slot.node = c.node.into();
    slot.list_lap_fraction = c.u;
    slot.lap_fraction = c.progress;
}

/// 0x4e0350: distance from the racing line.
pub fn lateral(w: &mut World, car: CarId) {
    let c = &mut w.cars[car.i()];
    c.line_offset = line::line_offset(&w.line, c.u);
    c.previous_line_distance = c.line_distance;
    c.line_distance = line::distance_from_line(&w.line, c.u, c.matrix.pos);
}

/// 0x4e8b10: metres from car `a` forward to car `b`, 0..length.
pub fn distance_ahead(w: &World, a: CarId, b: CarId) -> f32 {
    let length = w.line.length;
    let mut d = (r(w.cars[b.i()].progress) - w.cars[a.i()].progress) * length;
    if d > length {
        d = r(d.s()) - length;
        while d > length {
            d = d - length;
        }
    }
    let mut d = d.s();
    while d < 0.0 {
        d = (r(d) + length).s();
    }
    d
}

/// 0x4e8a70: metres between two cars along the road, whichever is ahead, less than a lap.
pub fn distance_between(w: &World, a: CarId, b: CarId) -> f32 {
    let length = w.line.length;
    let (a, b) = (w.cars[a.i()].progress, w.cars[b.i()].progress);
    let (behind, ahead) = if a > b { (b, a) } else { (a, b) };
    let mut d = (r(ahead) - behind) * length;
    if d > length {
        d = r(d.s()) - length;
        while d > length {
            d = d - length;
        }
    }
    d.s()
}

/// 0x4e8a40: metres right of the road centre.
pub fn offset_from_centre(w: &World, car: CarId) -> f32 {
    let c = &w.cars[car.i()];
    (r(c.line_distance) + c.line_offset).s()
}

/// 0x52e390: the car drives against the direction of the race. The HUD shows the sign as long as this holds.
pub fn wrong_way(w: &World, car: CarId) -> bool {
    let c = &w.cars[car.i()];
    let off_road = (r(c.line_distance) + c.line_offset).abs() - r(w.line.width[c.node as usize]) * 0.5f32;
    if off_road >= LOST {
        return false;
    }
    // a mean of this and the last lap fraction, but their sum when the line lies between them
    let mut u = (r(c.u) + c.previous_u).s();
    if (r(c.u) - c.previous_u).abs() < 0.1f32 {
        u = (r(u) * 0.5f32).s();
    }
    while u > 1.0 {
        u = (r(u) - 1.0f32).s();
    }
    line::forward(&w.line, u).dot(c.matrix.forward) < TURNED
}
