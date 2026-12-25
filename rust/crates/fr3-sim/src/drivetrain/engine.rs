//! Stall, air, turbo, fuel, torque, clutch (`car-drivetrain.md` 5 to 9). All once per tick.

use super::pedals::ROLLING;
use super::{NO_RECORD, PER_MINUTE, TURN, parts, record};
use crate::tyres::table_lerp;
use crate::world::records::Engine;
use crate::world::{CarId, Model, World};
use fr3_base::{Real, r};

/// Kinds of [`Engine::aspiration`].
const TURBO: i32 = 1;
const SUPER_CHARGER: i32 = 2;
/// Kilograms of petrol per litre of air at full throttle (0x57d5dc) and the way back (0x57d5ec).
const MIXTURE: f32 = 2.267_573_7e-5;
const INVERSE_MIXTURE: f32 = 44100.0;
/// Greatest speed of an engine, rpm.
const LIMIT: f32 = 20000.0;

/// 0x50db60: an engine that turns with 100 rpm or less stops, and is started again at 1000 rpm at once.
pub fn stall(m: &mut Model) {
    if m.rpm <= 100.0 {
        m.rpm = 1000.0;
        m.running = 1;
    }
}

/// 0x50dbb0: air that the engine moves, and the pressure of a turbo or a supercharger.
pub fn air(w: &mut World, car: CarId) {
    let p = parts(w, car);
    let e = p.engine();
    let (dt, m) = (r(p.clock.model_dt), p.model);
    m.air = ((r(e.capacity) * 0.001f32) * (r(m.rpm) * PER_MINUTE)).s();
    let share = (r(m.rpm) / e.max_rpm).s();
    if e.aspiration == TURBO {
        m.pressure_step = if m.throttle > 0.2 && m.clutch > 0.5 {
            let rate = ((r(m.throttle) * m.throttle * e.max_turbo_pressure - m.pressure) * 3.0f32).s();
            (dt * rate).s()
        } else {
            -m.pressure
        };
        let pressure = (r(m.pressure_step) + m.pressure).s();
        m.pressure = r(pressure).clamp(0.0, e.max_turbo_pressure).s();
        let rate = (r(m.pressure) * 100_000.0f32 * 8.0f32).s();
        let speed = (dt * rate * e.inverse_turbo_mass + m.turbo_speed).s();
        m.turbo_speed = r(speed).clamp(0.0, 100_000.0).s();
    } else if e.aspiration == SUPER_CHARGER {
        m.pressure = (r(e.max_turbo_pressure) * share).s();
    }
}

/// 0x50dd60: fuel, rev limiter, effective throttle, roughness, and the over-run that shows as a flame.
pub fn fuel(w: &mut World, car: CarId) {
    let p = parts(w, car);
    let e = p.engine();
    let (dt, m) = (r(p.clock.model_dt), p.model);
    let mut pedal = m.throttle;
    if m.rpm <= e.tickover_rpm {
        let inverse = (Real::ONE / e.tickover_rpm).s();
        let idle = ((r(e.tickover_rpm) - m.rpm) * inverse).s();
        pedal = r(pedal).max(idle).s();
    }
    let step = (r(m.air) * MIXTURE * pedal - m.fuel) * 10.0f32;
    let step = step.clamp(-e.max_delta_fuelflow, e.max_delta_fuelflow).s();
    m.fuel = (dt * step + m.fuel).s();
    if r(e.max_rpm) * 0.97f32 < r(m.rpm) && r(m.crank).sin() < 0.85f32 {
        m.fuel = (r(e.fuel_cutoff) * m.fuel).s();
    }
    let target = if m.air > 0.0 {
        (r(m.fuel) / m.air * INVERSE_MIXTURE).s()
    } else {
        0.0
    };
    let rate = ((r(target) - m.effective) * 50.0f32).s();
    m.effective = (dt * rate + m.effective).s();
    if e.roughness > 0.0 && m.gear != -1 {
        // a full turn too much per tick, and never wrapped: the phase grows without limit
        let crank = r(m.rpm) * TURN * PER_MINUTE + m.crank;
        m.crank = crank.s();
        let part = (Real::ONE - r(m.rpm) / e.max_rpm).s();
        let shake = ((crank * 0.001f32).sin() * e.roughness).s();
        let shake = (r(shake) * r(part).clamp(0.0, 1.0)).s();
        let shake = ((Real::ONE - m.throttle) * shake).s();
        m.effective = (r(m.effective) - shake).s();
    }
    p.slot.backfire = i32::from(r(e.max_rpm) * 0.75f32 < r(m.rpm) && m.sound_load < 0.25);
    m.effective = m.effective.clamp(0.0, 1.0);
}

/// 0x5118a0: torque of an engine at full throttle. Beyond MAX_RPM it falls steeply, from the last table value, without TORQUE_MODIFIER.
pub fn torque_curve(e: &Engine, rpm: f32) -> f32 {
    let last = (r(e.max_rpm) * 0.001f32).to_i32() as usize;
    if rpm > e.max_rpm {
        let beyond = (r(rpm) - e.max_rpm) * 0.001f32;
        ((-300.0 - r(e.torque[last])) * beyond + e.torque[last]).s()
    } else {
        (table_lerp(&e.torque[..=last], (0.001 * r(rpm)).s()) * e.torque_modifier).s()
    }
}

/// 0x50e010: torque of the engine after induction, throttle, load and engine braking.
pub fn torque(w: &mut World, car: CarId) {
    let setup = record(w, car).setup.expect(NO_RECORD);
    let top_gear = w.db.setups[setup.i()].top_gear();
    let catch_up = w.settings[0].catch_up;
    let p = parts(w, car);
    let e = p.engine();
    let m = p.model;
    m.rpm = m.rpm.clamp(-LIMIT, LIMIT);
    m.torque = torque_curve(e, m.rpm);
    if catch_up {
        m.torque = ((Real::ONE + m.catchup) * m.torque).s();
    }
    m.torque = (r(m.power) * m.torque).s();
    if matches!(e.aspiration, TURBO | SUPER_CHARGER) {
        let boost = r(m.pressure) * 0.1f32 * Real::int(e.turbos.into()) + 1.0;
        m.torque = (boost * m.torque).s();
    }
    let mut torque = m.torque;
    if torque > 0.0 {
        torque = (r(torque) * m.effective).s();
    }
    let idle = e.tickover_rpm;
    let braking = ((r(m.rpm) - idle) / idle * 60.0f32).s();
    let gears = Real::int(top_gear) - Real::int(m.gear.into()).abs();
    let braking = ((gears * 0.1f32 + 1.4f32) * braking).s();
    let braking = ((Real::ONE - m.throttle) * braking * e.engine_braking).s();
    let braking = if braking > 0.0 { braking } else { 0.0 };
    torque = (r(torque) - r(m.load) * 0.1f32 - braking).s();
    if m.axle_speed.abs() < ROLLING && torque < 0.0 {
        torque = 0.0;
    }
    m.torque = torque;
    m.last_rpm = m.rpm;
}

/// 0x50e1e0: engine speed, clutch torque and the load on the engine.
///
/// The torque does not turn the engine: its speed runs after a target, by at most 6000 rpm per second and unit of the flywheel.
pub fn clutch(w: &mut World, car: CarId) {
    let p = parts(w, car);
    let (e, gearbox) = (p.engine(), p.gearbox());
    let (dt, m) = (r(p.clock.model_dt), p.model);
    let free = m.gear == 0 || m.hold != 0;
    let drag = (r(m.gearbox_rpm) * 0.01f32).s();
    let mut target = (r(m.effective) * e.max_rpm).s();
    if free {
        target = (r(target) * 2.0f32).s();
    }
    let target = if target > 0.0 { target } else { 0.0 };
    let torque = r(m.torque).min(gearbox.clutch_max_power).s();
    let load = r(m.gearbox_load).min(gearbox.clutch_max_power).s();
    let coupled = if free { target } else { (r(m.axle_rpm) * m.ratio).s() };
    let starting = m.hold == 0 && m.running != 0 && matches!(m.gear, 1 | -1);
    if starting && coupled < e.peak_rpm && target > e.peak_rpm {
        // the clutch slips so that the engine keeps the speed of its greatest power
        let slip = ((r(e.peak_rpm) - target) / (r(coupled) - target)).s();
        m.clutch = r(0.25).max(slip).s();
    }
    m.clutch = m.clutch.clamp(0.0, 1.0);
    let rate = if m.hold != 0 {
        ((r(target) - m.rpm) * 2.0f32).s()
    } else {
        let wanted = r(target) + (r(coupled) - target) * m.clutch;
        let rate = (wanted - m.rpm) * (r(m.clutch) + 1.0) * 10.0f32;
        rate.clamp(-6000.0, 6000.0).s()
    };
    let rate = (r(rate) / (r(e.flywheel_mass) * e.flywheel_radius)).s();
    m.rpm = r((dt * rate + m.rpm).s()).clamp(0.0, LIMIT).s();
    let grip = (r(m.clutch) * 4.0f32).s().min(1.0);
    m.clutch_torque = (r(grip) * torque).s();
    let load = (r(drag) + (r(load) - drag) * m.clutch).s();
    m.load = if load > 0.0 { load } else { 0.0 };
}
