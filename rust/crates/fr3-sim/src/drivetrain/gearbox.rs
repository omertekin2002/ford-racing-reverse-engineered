//! Ratio, load and the automatic (`car-drivetrain.md` 10). Once per tick.

use super::{NO_RECORD, Parts, close_clutch, drive, is_ai, is_automatic, open_clutch, parts, record, torque_curve};
use crate::replay::mode::PLAYING;
use crate::world::car::control;
use crate::world::model::input;
use crate::world::{CarId, World};
use fr3_base::num::sgn;
use fr3_base::{Real, r};

/// What the automatic wants, as bits of [`input`].
const STAY: u32 = input::ALWAYS;
const UP: u32 = input::GEAR_UP;
const DOWN: u32 = input::GEAR_DOWN;
/// Bits of a gear change in progress. Nothing sets 0x200.
const CHANGING: u32 = 0x200 | UP | DOWN;
/// Watts per rpm and newton metre, times 1.8181 (0x57d798).
const POWER: f32 = 0.000_190_403_66;
/// Below this speed the brake pedal selects reverse, m/s (0x57d648).
const STANDING: f32 = 2.0;
/// Contact of the driven wheels ([`driven_contact`]).
const AIRBORNE: i32 = 2;
const GRIPS: i32 = 3;

/// 0x5121a0: contact of the driven wheels: 1 a wheel spins, 2 both are airborne, 3 they grip. With all-wheel drive the rear axle decides.
pub fn driven_contact(w: &World, car: CarId) -> i32 {
    let gearbox = record(w, car).gearbox.expect(NO_RECORD);
    let first = match w.db.gearboxes[gearbox.i()].drive {
        drive::FRONT => 0,
        _ => 2,
    };
    let wheels = &w.body(car).points[first..first + 2];
    if wheels.iter().all(|p| p.grounded == 0) {
        AIRBORNE
    } else if wheels.iter().any(|p| p.spin_state == 2) {
        1
    } else {
        GRIPS
    }
}

/// 0x50e510: torque to the axles, ratio and load, then the gear change of the automatic.
pub fn gearbox(w: &mut World, car: CarId) {
    shafts(&mut parts(w, car));
    // in a replay the recording changes the gears
    if w.clock.replay_mode == PLAYING && !is_ai(&w.cars[car.i()]) {
        return;
    }
    change(w, car);
}

fn shafts(p: &mut Parts) {
    let (e, setup) = (p.engine(), p.setup());
    let (dt, m) = (r(p.clock.model_dt), &mut *p.model);
    let last = setup.ratio(0);
    let drag = (r(sgn(m.axle_rpm)) * 0.01f32).s();
    m.gear_time = (dt + m.gear_time).s();
    let ratio = (r(setup.ratio(m.gear.into())) * last).s();
    let spin = (r(m.clutch_torque) / (r(e.flywheel_mass) * e.flywheel_radius) * 60.0f32).s();
    let (torque, coupled, load);
    if m.gear == 0 {
        load = r(drag).abs().s();
        torque = 0.0;
        coupled = (dt * spin + m.gearbox_rpm).s();
    } else {
        load = (r(drag) + m.value_0b8 + r(m.roll).abs()).abs().s();
        torque = ((r(m.clutch_torque) - drag) * m.ratio).s();
        coupled = (r(m.axle_rpm) * m.ratio).s();
    }
    let slip = (r(m.gearbox_rpm) * drag).abs().s();
    let free = dt * spin + m.gearbox_rpm;
    m.gearbox_load = ((r(load) - slip) * m.clutch + slip).abs().s();
    let rpm = (free + (coupled - free) * m.clutch).s();
    // torque and ratio know only an open and a closed clutch
    let closed = if m.clutch > 0.0 { 1.0 } else { m.clutch };
    m.drive_torque = ((r(torque) + drag) * closed - drag).s();
    let ratio = (r(last) + r(closed) * (r(ratio) - last)).s();
    m.ratio = (r(ratio) / (r(m.boost) * 0.2f32 + 1.0)).s();
    m.gearbox_rpm = if rpm > 0.0 { rpm } else { 0.0 };
}

/// The second half of 0x50e510.
fn change(w: &mut World, car: CarId) {
    let contact = driven_contact(w, car);
    let automatic = is_automatic(w, car);
    let p = parts(w, car);
    let clutch_speed = p.gearbox().clutch_speed;
    if (p.model.clutch == 0.0 || p.model.input & input::CLUTCH != 0) && p.model.gear_time >= clutch_speed {
        close_clutch(p.model);
    }
    if p.model.input & CHANGING != 0 {
        p.model.input &= !(UP | DOWN);
        return;
    }
    if p.model.hold != 0 {
        return;
    }
    let mut wish = if p.car.control == control::NETWORK {
        STAY
    } else {
        decide(&p, (r(p.model.axle_rpm).abs() * p.model.ratio).s())
    };
    let m = p.model;
    if wish & UP != 0 {
        if m.clutch < 1.0 || m.gear != 0 && contact != GRIPS {
            wish = STAY;
        }
    } else if contact == AIRBORNE {
        wish = STAY;
    }
    if !automatic || m.gear_time <= (r(clutch_speed) * 2.0f32).s() && m.gear != -1 {
        return;
    }
    if p.slot.speed.abs() < STANDING {
        // in reverse the pedals are exchanged: this is the accelerator
        if m.brake > 0.1 {
            if m.gear == -1 {
                wish |= UP;
            } else {
                wish = wish & !(UP | DOWN) | DOWN;
            }
        }
        if m.clutch < 1.0 {
            wish = STAY;
        }
    }
    m.input |= wish;
    if wish != STAY {
        p.slot.gear_changed = 1;
        open_clutch(m);
        m.gear_time = 0.0;
    }
}

/// 0x511650: compares the power of the engine at `rpm` with that in the next gears.
fn decide(p: &Parts, rpm: f32) -> u32 {
    let (e, setup) = (p.engine(), p.setup());
    let gear = i32::from(p.model.gear);
    if gear == 0 {
        return UP;
    }
    let power = |rpm: f32| (r(torque_curve(e, rpm)) * rpm * POWER).s();
    let now = power(rpm);
    let may_go_up = gear >= 1 && gear < setup.top_gear();
    let (mut lower, mut higher) = (-10000.0f32, -10000.0f32);
    let mut lower_rpm = f32::MAX;
    if p.model.clutch > 0.99 || p.model.handbrake > 0.0 {
        let in_gear = |other: i32| (r(rpm) / setup.ratio(gear) * setup.ratio(other)).s();
        if gear > 1 {
            lower_rpm = in_gear(gear - 1);
            lower = power(lower_rpm);
        }
        if may_go_up {
            higher = power(in_gear(gear + 1));
        }
    }
    let climb = p.body.state.attitude[0].forward.y;
    if climb > 0.0 {
        let angle = r(climb).clamp(-1.0, 1.0).asin() * 0.2f32;
        lower = ((Real::ONE + angle) * lower).s();
        higher = ((Real::ONE - angle) * higher).s();
    }
    if lower > now {
        if lower_rpm < e.peak_rpm && gear > 1 { DOWN } else { STAY }
    } else if (higher > now || r(e.max_rpm) * 0.95f32 < r(rpm)) && may_go_up {
        UP
    } else {
        STAY
    }
}
