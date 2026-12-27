//! Differential, brakes, wheel spin, traction control and ABS (`car-drivetrain.md` 13).

use super::{INVERSE_TURN, PER_MINUTE, Parts, TURN, drive, parts, record};
use crate::world::car::control;
use crate::world::{CarId, World};
use fr3_base::num::sgn;
use fr3_base::{Real, Vec3, r};

/// Kinds of [`crate::world::Gearbox::differential`].
mod differential_kind {
    pub const NONE: i32 = 0;
    pub const LOCKED: i32 = 1;
    pub const TORSON: i32 = 2;
    pub const QUAIFE: i32 = 3;
}
use differential_kind as kind;

/// Bits of [`crate::world::Model::flags`].
const TRACTION_ACTED: u8 = 4;
const ABS_ACTED: u8 = 8;
/// Values of [`crate::world::ContactPoint::spin_state`].
const SPINS: u8 = 2;
const LOCKED: u8 = 3;

/// 0x50fb40: torque of each wheel. Once per tick.
pub fn differential(w: &mut World, car: CarId) {
    let p = parts(w, car);
    let gearbox = p.gearbox();
    let torque = p.model.drive_torque;
    let share = if gearbox.drive == drive::ALL { 0.25f32 } else { 0.5 };
    let mut factors = [0.0f32; 4];
    // the wheel that turns faster gets up to a tenth less
    let pair = |lead: Real| [(Real::ONE - lead).s(), (lead + 1.0).s()];
    let torson = |part: f32| pair(r(0.1) * sgn(torque) * part);
    if matches!(gearbox.drive, drive::FRONT | drive::ALL) {
        let front = match gearbox.differential {
            kind::LOCKED => [1.0; 2],
            kind::TORSON => {
                let part = (r(p.wheel(0).rpm) - p.wheel(1).rpm) * 0.005f32;
                torson(part.clamp(-1.0, 1.0).s())
            }
            kind::QUAIFE => {
                let [right, left] = pair(r(gearbox.torque_shift) * p.model.steer);
                [left, right]
            }
            _ => [0.0; 2],
        };
        factors[..2].copy_from_slice(&front);
    }
    if matches!(gearbox.drive, drive::REAR | drive::ALL) {
        let limit = if p.model.boost > 0.0 { 0.1f32 } else { 1.0 };
        let rear = match gearbox.differential {
            kind::LOCKED => [1.0; 2],
            kind::TORSON => {
                let part = (r(p.wheel(2).rpm) - p.wheel(3).rpm) * Real::new(0.005);
                torson(r(part.s()).clamp(-limit, limit).s())
            }
            // the original has no such axle
            _ => [0.0; 2],
        };
        factors[2..].copy_from_slice(&rear);
    }
    let drive = &mut p.model.drive;
    for (d, f) in drive.iter_mut().zip(factors) {
        *d = (r(share) * torque * f).s();
    }
    if gearbox.drive == drive::ALL {
        let front = r(gearbox.drive_split) * 2.0f32;
        for d in &mut drive[..2] {
            *d = (front * *d).s();
        }
        for d in &mut drive[2..] {
            *d = ((Real::ONE - (front + -1.0)) * *d).s();
        }
    }
}

/// 0x50fed0: brake force of each wheel, and the braking of the whole body. In every substep.
pub fn brakes(w: &mut World, car: CarId) {
    let mut p = parts(w, car);
    let (setup, brakes) = (p.setup(), p.brakes());
    let (brake, handbrake, steer) = (p.model.brake, p.model.handbrake, p.model.steer);
    for i in 0..4 {
        let axle = i / 2;
        let tyre = p.tyre(axle);
        let share = if axle == 1 {
            (Real::ONE - setup.brake_distribution).s()
        } else {
            setup.brake_distribution
        };
        // the force that stops the wheel in this substep
        let speed = r(p.wheel(i).rpm) * PER_MINUTE * (r(brakes.radius[axle]) * TURN);
        let drive = (r(p.model.drive[i]) * tyre.inverse_radius + p.wheel(i).applied.z).s();
        let limit = (speed * tyre.mass * p.clock.inverse_substep + drive).abs().s();
        let sign = sgn(speed.s());
        let force = (r(brakes.max_force[axle]) * share * 2.0f32).s();
        let force = (r(force) * sign).clamp(-limit, limit).s();
        let mut result = if axle == 1 && handbrake > 0.0 {
            (r(handbrake) * sign * 0.5f32 * limit).s()
        } else {
            (r(force) * brake).s()
        };
        if handbrake == 0.0 && axle == 0 {
            // the wheel on the inner side of the bend brakes less
            let lead = r(steer) * 0.85f32;
            let factor = if i == 0 { Real::ONE - lead } else { lead + 1.0 };
            result = (factor * result).s();
        }
        p.model.brake_force[i] = result;
        if p.body.points[i].grounded != 0 {
            let direction = p.body.state.velocity[0].unit();
            p.push(direction, (-r(brakes.additional_braking) * brake).s());
        }
    }
}

/// 0x510270: speed of the wheels and of the driven axle, drag of the ground, smoothed load of the engine. In every substep.
pub fn wheel_spin(w: &mut World, car: CarId) {
    let mut p = parts(w, car);
    let (e, gearbox) = (p.engine(), p.gearbox());
    let dt = r(p.clock.model_dt);
    let flywheel = |ratio: f32| (r(ratio) * e.flywheel_mass * e.flywheel_radius).abs();
    let surfaces = [0, 1, 2, 3].map(|i| &p.db.surfaces[p.body.points[i].surface as usize]);
    let drag = surfaces.map(|s| s.drag);
    if surfaces.iter().any(|s| s.bump_amplitude > 0.0) {
        let k = -((r(drag[2]) + drag[3]) * 0.5f32 + (r(drag[0]) + drag[1]) * 0.5f32);
        let force = p.body.state.velocity[0].map(|v| (r(v).abs() * k * v).s());
        p.push(force, 1.0);
    }
    p.model.roll = 0.0;
    let mut resistance = 0.0f32;
    for (i, drag) in drag.into_iter().enumerate() {
        let tyre = p.tyre(i / 2);
        let girth = r(tyre.radius) * TURN;
        let mut force = (r(p.model.drive[i]) * tyre.inverse_radius).s();
        let driven = p.wheel(i).driven != 0;
        if p.body.points[i].grounded != 0 {
            engine_load(&mut p);
            let wheel = p.wheel(i);
            force = (r(force) + wheel.applied.z).s();
            let sign = sgn(wheel.rpm);
            let turns = r(wheel.rpm) * PER_MINUTE;
            let cube = (turns * (turns * turns)).abs();
            let rolling = (r(tyre.rolling_resistance) * cube).s();
            let rolling = (cube * (r(drag) * 0.1f32) + rolling).s();
            let rolling = (r(5.0).max(rolling) * sign).clamp(-100_000.0, 100_000.0).s();
            let stop = (-(turns * girth) * p.clock.inverse_substep * tyre.mass - force)
                .abs()
                .s();
            resistance = r(rolling).clamp(-stop, stop).s();
        } else {
            let axle_rpm = p.model.axle_rpm;
            let wheel = p.wheel_mut(i);
            wheel.rpm = if driven {
                axle_rpm
            } else {
                (r(wheel.rpm) - dt * wheel.rpm).s()
            };
        }
        force = (r(force) - p.model.brake_force[i]).s();
        let acceleration = (r(force) / (flywheel(p.model.ratio) + tyre.mass)).s();
        let fastest = (r(e.max_rpm) / p.model.ratio).abs().s();
        let wheel = p.wheel_mut(i);
        let speed = (r(wheel.rpm) * PER_MINUTE * TURN).s();
        wheel.angle_step = (dt * speed).s();
        wheel.angle = (r(wheel.angle_step) + wheel.angle).s();
        let change = dt * acceleration * 60.0f32 / girth.s();
        wheel.rpm = (r(wheel.rpm) + change).s();
        let limit = if driven { fastest } else { 5000.0 };
        wheel.rpm = wheel.rpm.clamp(-limit, limit);
        if driven {
            p.model.roll = (r(p.model.roll) + resistance).s();
        }
    }
    let connected = p.model.gear != 0 && gearbox.differential != kind::NONE;
    p.model.axle_rpm = if !connected {
        0.0
    } else {
        match gearbox.drive {
            drive::FRONT => p.mean_rpm(0, 1).s(),
            drive::REAR => p.mean_rpm(2, 3).s(),
            _ => {
                let rear = p.mean_rpm(2, 3).s();
                p.mean_rpm(0, 1).max(rear).s()
            }
        }
    };
    let tyre = p.tyre(usize::from(gearbox.drive != drive::FRONT));
    p.model.axle_speed = (r(tyre.radius) * TURN * p.model.axle_rpm * PER_MINUTE).s();
}

/// 0x511bc0, 0x511c40, 0x511c80: one step of the smoothed engine load, by pedals, slope and rising revs. Once for each wheel on the ground.
fn engine_load(p: &mut Parts) {
    let climb = p.body.state.attitude[0].forward.y;
    let max_rpm = p.engine().max_rpm;
    let m = &mut *p.model;
    let pedal = r(m.throttle).max(m.brake);
    let closed = r(m.clutch) * m.clutch * m.clutch;
    let (pedals, slope) = if m.gear == 0 {
        ((pedal * 0.7f32).s(), 0.0)
    } else {
        ((closed * pedal * 0.7f32).s(), (closed * climb).s())
    };
    let mut revs = 0.0f32;
    if p.clock.model_dt > 0.0 {
        let rise = (r(m.rpm) - m.last_rpm).s();
        let rise = (r(rise) / (r(p.clock.model_dt) * 6000.0f32)).s();
        revs = (r(m.rpm) / max_rpm * rise).s().max(0.0);
    }
    let load = r(revs) + (r(pedals) + slope);
    let load = (load - m.sound_load) * 0.9994f32 + m.sound_load;
    m.sound_load = load.clamp(-1.0, 1.0).s();
}

/// 0x510c70: which wheels spin or are locked; traction control and ABS for a gearbox that has them. Once per tick.
///
/// No car of the game has either. The states are read by the automatic and by the vibration.
pub fn traction_control(w: &mut World, car: CarId) {
    let has_traction = {
        let gearbox = record(w, car).gearbox.expect(super::NO_RECORD);
        w.db.gearboxes[gearbox.i()].anti_wheelspin != 0 && w.cars[car.i()].control != control::AI_ACTIVE
    };
    let p = parts(w, car);
    let has_abs = p.gearbox().anti_wheelskid != 0;
    p.model.flags &= !(TRACTION_ACTED | ABS_ACTED);
    // percent of slip from which a wheel counts as spinning, and as locked
    let most = 45.0f32;
    let spin = ((Real::ONE - r(p.model.axle_speed).abs() * 0.01f32) * most)
        .clamp(4.0, most)
        .s();
    let spin_part = (r(spin) * 0.01f32).s();
    let lock_part = (r(0.01) * most).s();
    let faster = (Real::ONE + spin_part).s();
    let slower = (Real::ONE - lock_part).s();
    let state = &p.body.state;
    let (velocity, rotation) = (*state.velocity[0], *state.angular_velocity[0]);
    for i in 0..4 {
        let tyre = p.tyre(i / 2);
        let abs_acts = has_abs && (i < 2 || p.model.handbrake <= 0.0);
        let point = &mut p.body.points[i];
        let at: Vec3 = velocity.plus(point.world.cross(rotation));
        let wheel = point.wheel.as_mut().expect(super::NO_WHEEL);
        let road = at.dot(wheel.basis.forward).s();
        let tread = (r(wheel.rpm) * PER_MINUTE * (r(tyre.radius) * TURN)).s();
        let rpm = |speed: Real| (speed * 60.0f32 * INVERSE_TURN * tyre.inverse_radius).s();
        let (slip, part) = (wheel.slip, |k: f32| r(k) * road);
        let road_speed = r(road);
        point.spin_state = 0;
        let (state, acts, limit, bit, at_most) = if tread > 0.0 && road > 0.0 && tread > road {
            let spins = slip > spin && wheel.driven != 0;
            (
                spins.then_some(SPINS),
                has_traction,
                rpm(part(faster)),
                TRACTION_ACTED,
                true,
            )
        } else if tread > 0.0 && road > 1.0 && tread < road {
            (
                (slip > most).then_some(LOCKED),
                abs_acts,
                rpm(part(slower)),
                ABS_ACTED,
                false,
            )
        } else if tread > 0.0 && road < 0.0 {
            let limit = rpm(road_speed - part(spin_part));
            let acts = has_traction && wheel.driven != 0;
            ((slip > spin).then_some(SPINS), acts, limit, TRACTION_ACTED, true)
        } else if tread < 0.0 && road < -5.0 && tread > road {
            let limit = rpm(road_speed - part(lock_part));
            ((slip > most).then_some(LOCKED), abs_acts, limit, ABS_ACTED, true)
        } else if tread < 0.0 && road < 0.0 && tread < road {
            let limit = rpm(road_speed + part(spin_part));
            (
                (slip > spin).then_some(LOCKED),
                has_traction,
                limit,
                TRACTION_ACTED,
                false,
            )
        } else {
            continue;
        };
        let Some(state) = state else { continue };
        point.spin_state = state;
        if acts {
            wheel.rpm = if at_most {
                wheel.rpm.min(limit)
            } else {
                wheel.rpm.max(limit)
            };
            p.model.flags |= bit;
        }
    }
}
