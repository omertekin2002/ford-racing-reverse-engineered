//! Skill, engine power, cornering and braking limit, catch-up (`ai-driver.md` 2, 4).

use super::{level, unit};
use crate::world::car::control;
use crate::world::modes::mode;
use crate::world::race::Difficulty;
use crate::world::{Body, CarId, Wheel, World};
use fr3_base::{Real, r};

/// CAR_GROUP class OFFROAD.
const OFFROAD: i32 = 3;
/// Surfaces of flowing water.
const WATER: std::ops::RangeInclusive<u8> = 31..=32;

/// 0x4df860: skill of a car, at creation; of the human's car too. It depends on level, tuning value and grid index only.
pub fn init_skill(w: &mut World, car: CarId) {
    let row = level(w);
    let tuning = w.session.tuning;
    let tuned = matches!(
        w.mode(),
        mode::RACING | mode::RACING_BOOST | mode::ELIMINATION | mode::DUEL | mode::RELAY
    );
    let base = if tuned && tuning != 0.0 {
        unit(tuning)
    } else {
        row.base_level
    };
    let spread = row.level_spread;
    let index = Real::int(w.drivers[car.i()].grid_index);
    let own = (index * 0.2f32 * spread - r(spread) * 0.5f32).s();
    w.cars[car.i()].skill = unit((r(base) + own).s());
}

/// Between the EASY and the HARD row by skill, on the stack.
fn by_skill(easy: f32, hard: f32, skill: f32) -> Real {
    (r(hard) - easy) * skill + easy
}

/// 0x4e10e0: catch-up of all cars, once per tick. The CATCH UP option does not switch it off.
pub fn catch_up(w: &mut World) {
    // the ranges are made for every car, but only those of the last car in the order are used, for all
    let Some(last) = w.car_order.last() else { return };
    let k = w.cars[last.i()].skill;
    let [easy, _, hard] = &w.session.difficulty;
    let ranged = |f: fn(&Difficulty) -> f32| by_skill(f(easy), f(hard), k).s();
    let ahead = ranged(|d| d.range_ahead);
    let behind = ranged(|d| d.range_behind);
    let start = ranged(|d| d.start_fadeout);
    // not the length of the fade: the stop value of EASY is added, not its difference to the start
    let fade = (((r(hard.stop_fadeout) - easy.stop_fadeout) - (r(hard.start_fadeout) - easy.start_fadeout)) * k
        + easy.stop_fadeout)
        .s();

    let mean = |of: fn(i32) -> bool| {
        let (mut sum, mut n) = (0.0f32, 0);
        for car in &w.car_order {
            let c = &w.cars[car.i()];
            if of(c.control) {
                sum = (r(sum) + c.progress).s();
                n += 1;
            }
        }
        (n > 0).then(|| (r(sum) / Real::int(n)).s())
    };
    let is_ai = |c: i32| matches!(c, control::AI_ACTIVE | control::AI_INACTIVE);
    let reference = mean(|c| c == control::PLAYER_ACTIVE)
        .or_else(|| mean(is_ai))
        .unwrap_or(0.0);

    for car in &w.car_order {
        let c = &mut w.cars[car.i()];
        if !is_ai(c.control) {
            c.catchup = 0.0;
            continue;
        }
        let distance = (-(r(reference) - c.progress) * w.line.length).s();
        c.catchup = if distance > 0.0 {
            let slower = (-r(distance) / ahead).s().clamp(-1.0, 0.0);
            let faded = unit(((r(distance) - start) / fade).s());
            ((1.0 - r(faded)) * slower).s()
        } else {
            unit((-r(distance) / behind).s())
        };
    }
}

/// 0x4e0cd0: power, cornering and braking limits of an AI car, every substep. Called by the car update.
pub fn car_limits(w: &mut World, car: CarId) {
    let power = power(w, car);
    let c = &w.cars[car.i()];
    let class = c.record.map(|id| w.db.cars[id.i()].class);
    let model = &mut w.models[car.i()];
    model.power = power;
    if c.skill >= 0.9 && class != Some(OFFROAD) {
        model.multiplier_150 = 1.2; // nothing reads it
    }
    let grip = corner_grip(w, car).s();
    let braking = braking_limit(w, car).s();
    let c = &mut w.cars[car.i()];
    c.cornering_limit = grip;
    c.braking_limit = braking;
}

/// Factor of the engine torque.
fn power(w: &World, car: CarId) -> f32 {
    let mode = w.mode();
    let row = level(w);
    let mut base = match mode {
        mode::DRAFTING => row.drafting_power,
        mode::RACELINE => row.raceline_power,
        _ => 0.0,
    };
    if matches!(mode, mode::DRAFTING | mode::RACELINE) && w.session.tuning != 0.0 {
        base = w.session.tuning;
    }
    let c = &w.cars[car.i()];
    let [easy, _, hard] = &w.session.difficulty;
    let (start, slope) = if c.catchup > 0.0 {
        (
            by_skill(easy.additional_start_power, hard.additional_start_power, c.skill),
            by_skill(easy.additional_power, hard.additional_power, c.skill),
        )
    } else {
        (
            by_skill(easy.subtractive_start_power, hard.subtractive_start_power, c.skill),
            by_skill(easy.subtractive_power, hard.subtractive_power, c.skill),
        )
    };
    let start = (start + base).s();
    let mut power = (slope * c.catchup + start).s();
    if c.speed < 25.0 {
        // the whole engine off the line
        let part = (1.0 - r(c.speed) * 0.04f32).s();
        power = ((r(power.max(1.0)) - power) * part + power).s();
    }
    power.clamp(0.0, if mode == mode::RACELINE { 10.0 } else { 2.0 })
}

/// Between the smaller and the larger value by the surface's SURFACE_AI_GRIP_MODIFIER.
fn mix(a: f32, b: f32, grip: f32) -> Real {
    let (less, more) = (a.min(b), a.max(b));
    (r(more) - less) * grip + less
}

/// Body of a car with its wheels, and surface and AI grip modifier under the left front wheel.
fn on_surface(w: &World, car: CarId) -> (&Body, [&Wheel; 4], u8, f32) {
    let body = w.body(car);
    let wheel = |i: usize| body.points[i].wheel.as_deref().expect("a car has four wheels");
    let surface = body.points[0].surface;
    (
        body,
        [0, 1, 2, 3].map(wheel),
        surface,
        w.db.surfaces[surface as usize].ai_grip,
    )
}

/// 0x4e1500: cornering limit, m/s2, on the stack: the lateral force that the tyres have now, less when pedals are used. (The original also
/// multiplies by 1 + the DIFFICULTY_DATA of the track, which are always 0.)
pub fn corner_grip(w: &World, car: CarId) -> Real {
    let (body, wheels, surface, grip) = on_surface(w, car);
    let mut force = [0, 2].map(|i| (mix(wheels[i].max_lateral, wheels[i + 1].max_lateral, grip) * 2.0f32).s());
    let m = &w.models[car.i()];
    // share of an axle: that of the front rises with the throttle, that of the rear with the brake
    let share = |own: f32, other: f32| {
        let used = (r(own) * 0.66f32 + 0.33f32).s();
        let free = ((1.0 - r(other)) * 0.5f32).s();
        (r(unit(used.min(free))) * 0.33f32 + 0.66f32).s()
    };
    let (front, rear) = (share(m.throttle, m.brake), share(m.brake, m.throttle));
    if WATER.contains(&surface) {
        force = [24000.0; 2];
    }
    (r(front) * force[0] + r(rear) * force[1]) * body.inverse_mass
}

/// 0x4e17f0: braking limit, m/s2, on the stack: twice the longitudinal force of the front tyres.
pub fn braking_limit(w: &World, car: CarId) -> Real {
    let (body, wheels, surface, grip) = on_surface(w, car);
    let force = if WATER.contains(&surface) {
        24000.0
    } else {
        (mix(wheels[0].max_longitudinal, wheels[1].max_longitudinal, grip) * 1.9f32).s()
    };
    r(force) * 2.0f32 * body.inverse_mass
}
