//! Grid, GO, super start and boost (`car-drivetrain.md` 11, 12).

use super::{handbrake_off, handbrake_on, is_automatic, parts};
use crate::world::car::control;
use crate::world::model::input;
use crate::world::modes::mode;
use crate::world::race::race_state;
use crate::world::{CarId, World};
use fr3_base::{Real, r};

/// Values of [`crate::world::Model::super_start`].
const GOOD: i32 = 1;
const OVER_REVS: i32 = 2;
const SHORT_REVS: i32 = 3;
const SUPER: i32 = 4;
const ARMED: i32 = 5;
/// Distance of the engine speed from the best one, as a part of it, for a super and for a good start (0x594ac4, 0x594ac8).
const SUPER_RANGE: f32 = 0.075;
const GOOD_RANGE: f32 = 0.15;
/// Duration of a super start, s (0x594ad0).
const SUPER_TIME: f32 = 5.0;
/// Push of the boost, m/s2 per unit of `Model::boost` at full throttle (0x594aec).
const BOOST_PUSH: f32 = 2.5;
/// Field of view of the race cameras, degrees (0x57d580).
const VIEW: f32 = 70.0;

/// 0x4ecab0: the cars wait for GO in neutral, held by the handbrake; the engines turn freely.
pub fn hold_grid(w: &mut World) {
    for car in w.car_order.clone() {
        let m = &mut w.models[car.i()];
        m.hold = 1;
        handbrake_on(m);
        m.handbrake = 1.0;
    }
}

/// 0x4ecb60: GO. The automatic selects first gear in the next tick; with manual gears the driver has to do it. The race starts (state 3).
pub fn release_grid(w: &mut World) {
    for car in w.car_order.clone() {
        let automatic = is_automatic(w, car);
        let m = &mut w.models[car.i()];
        m.hold = 0;
        handbrake_off(m);
        if automatic && m.gear == 0 {
            m.input |= input::GEAR_UP;
        }
    }
    w.flow.race_state = race_state::RACING;
}

/// 0x527010, when the race is made: starts of the AI cars: some super, then some good ones. It walks the session's list of cars from its end, which
/// is pole position first as long as the list has the order in which the cars were made (each new one goes to the head).
pub fn assign_super_starts(w: &mut World) {
    let (mut supers, mut goods) = match (w.flow.race.mode, w.session.level) {
        (mode::RACING | mode::ELIMINATION | mode::RACING_BOOST | mode::RACELINE | mode::RELAY, level) => match level {
            1 => (0, 2),
            2 => (1, 2),
            3 => (3, 2),
            _ => (0, 0),
        },
        (mode::DUEL, 1) => (0, 5),
        (mode::DUEL, 2 | 3) => (5, 0),
        _ => (0, 0),
    };
    for car in w.car_order.clone().into_iter().rev() {
        let c = &w.cars[car.i()];
        if matches!(c.control, control::PLAYER_ACTIVE | control::PLAYER_INACTIVE) {
            continue;
        }
        if supers > 0 {
            set_super_start(w, car, SUPER);
            supers -= 1;
        } else if goods > 0 {
            set_super_start(w, car, GOOD);
            goods -= 1;
        } else {
            w.models[car.i()].super_start = 0;
        }
    }
}

/// 0x512ce0: starts super start type 1..=4 of a car.
pub fn set_super_start(w: &mut World, car: CarId, kind: i32) {
    let m = &mut w.models[car.i()];
    let (power, time) = match kind {
        GOOD => (4.0, 4.0),
        SUPER => (8.0, SUPER_TIME),
        OVER_REVS | SHORT_REVS => (0.0, 0.0),
        _ => return,
    };
    m.super_start = kind;
    (m.super_start_power, m.super_start_time) = (power, time);
}

/// 0x50cef0, behind the flags of [`crate::tyres::slide_flags`]: judges the start of a human and pushes a car with a super start or a boost. Once
/// per tick.
pub fn super_start_and_boost(w: &mut World, car: CarId) {
    let i = car.i();
    let controlled = w.cars[i].control;
    if w.flow.race_state == race_state::PRE_RACE {
        if matches!(controlled, control::PLAYER_ACTIVE | control::NETWORK) {
            w.models[i].super_start = ARMED;
        }
    } else if w.flow.race_state == race_state::RACING {
        if w.models[i].super_start == ARMED && w.models[i].gear > 0 {
            judge(w, car);
        }
        if (GOOD..ARMED).contains(&w.models[i].super_start) {
            burn(w, car);
        }
    }
    if controlled == control::PLAYER_ACTIVE {
        widen_view(w, car);
    }
    let mut p = parts(w, car);
    if p.model.boost != 0.0 {
        let push = (r(BOOST_PUSH) * p.model.boost * p.body.mass * p.model.throttle).s();
        p.push(p.body.state.attitude[0].forward, push);
    }
}

/// Compares the engine with the speed of its greatest power.
fn judge(w: &mut World, car: CarId) {
    let p = parts(w, car);
    let best = p.engine().peak_rpm;
    let off = ((r(p.model.rpm) - best) / best).s();
    // texts SUPER START!!!, GOOD START!, SHORT REVS..., OVER REVS...
    let (kind, text) = if off.abs() <= SUPER_RANGE {
        (SUPER, 0x32f)
    } else if off.abs() <= GOOD_RANGE {
        (GOOD, 0x330)
    } else if off < -GOOD_RANGE {
        (SHORT_REVS, 0x332)
    } else {
        (OVER_REVS, 0x331)
    };
    set_super_start(w, car, kind);
    if w.cars[car.i()].control == control::PLAYER_ACTIVE {
        let player = w.slots[car.i()].player as usize;
        if let Some(message) = w.overlay.start_message.get_mut(player) {
            *message = Some(text);
        }
    }
}

/// The push of a super start. It does not ask for gear, clutch or contact.
fn burn(w: &mut World, car: CarId) {
    let mut p = parts(w, car);
    let left = (r(p.model.super_start_time) - p.clock.tick_dt).s();
    p.model.super_start_time = left;
    if left < 0.0 {
        p.model.super_start = 0;
        p.model.super_start_power = 0.0;
        for i in 0..4 {
            p.wheel_mut(i).extra_grip = 0.0;
        }
        return;
    }
    p.car.flame = (r(left) / SUPER_TIME).s();
    let push = (r(p.model.super_start_power) * p.body.mass * p.model.throttle).s();
    p.push(p.body.state.attitude[0].forward, push);
}

/// The camera of the player widens for a quarter of a second and narrows again until the start is over.
fn widen_view(w: &mut World, car: CarId) {
    let (dt, kind) = (r(w.clock.model_dt), w.models[car.i()].super_start);
    let player = w.drivers[car.i()].player;
    let Some(director) = w.directors.iter_mut().find(|d| d.player == player) else {
        return;
    };
    let (more, rate) = match kind {
        GOOD => (30.0f32, 0.266_666_68f32),
        SUPER => (50.0, 0.210_526_32),
        _ => (0.0, 0.0),
    };
    let fov = if more == 0.0 {
        director.pulse_running = 0;
        VIEW
    } else {
        if director.pulse_running == 0 {
            director.pulse_running = 1;
            director.pulse_time = 0.0;
        }
        director.pulse_time = (dt + director.pulse_time).s();
        let time = r(director.pulse_time);
        let part = if time < 0.25 {
            (time * 4.0f32).s().clamp(0.0, 1.0)
        } else {
            let back = ((time + -0.25) * rate).s().clamp(0.0, 1.0);
            (Real::ONE - back).s()
        };
        (r(part) * more + VIEW).s()
    };
    if let Some(camera) = director.active {
        w.cameras[camera.i()].fov = fov;
    }
}
