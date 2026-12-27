//! From the controls to throttle, brake, handbrake, gear and clutch (`car-drivetrain.md` 4).

use super::{is_ai, parts};
use crate::replay::mode::PLAYING;
use crate::world::car::control;
use crate::world::model::input;
use crate::world::{CarId, Model, World};
use crate::{modes, replay};
use fr3_base::{Real, r};

/// Speed of the driven axle below which the clutch stays open without a pedal, m/s (0x57d58c).
pub(super) const ROLLING: f32 = 2.5;

/// 0x496c60: opens the clutch, but not on the grid.
pub fn open_clutch(m: &mut Model) {
    if m.hold == 0 {
        m.input |= input::CLUTCH;
    }
}

/// 0x496c70: lets the clutch close, but not on the grid.
pub fn close_clutch(m: &mut Model) {
    if m.hold == 0 {
        m.input &= !input::CLUTCH;
    }
}

/// 0x497100: the handbrake also opens the clutch.
pub fn handbrake_on(m: &mut Model) {
    m.input |= input::HANDBRAKE;
    open_clutch(m);
}

/// 0x497110.
pub fn handbrake_off(m: &mut Model) {
    if m.input & input::HANDBRAKE != 0 && m.hold == 0 {
        m.input &= !input::HANDBRAKE;
        close_clutch(m);
    }
}

/// 0x5126d0: automatic gears: the profile's setting, or an AI car.
pub fn is_automatic(w: &World, car: CarId) -> bool {
    w.settings[0].automatic || is_ai(&w.cars[car.i()])
}

/// A pedal that moves by `speed` per second up to its target while its control is held.
fn ramp(dt: Real, speed: f32, value: f32, target: f32) -> f32 {
    r((dt * speed + value).s()).clamp(0.0, target).s()
}

/// 0x50d530: pedals, manual gear steps and clutch. Once per tick.
///
/// The buttons come from the input record of the car ([`crate::replay::InputRecord`]), so that a replay drives it.
pub fn pedals(w: &mut World, car: CarId) {
    let automatic = is_automatic(w, car);
    let buttons = w.recording.inputs[car.i()].input;
    let held = |bit: u32| buttons & bit != 0;
    let p = parts(w, car);
    let (engine, gearbox, setup, brakes) = (p.engine(), p.gearbox(), p.setup(), p.brakes());
    let dt = r(p.clock.model_dt);
    let m = p.model;

    // the automatic knows no neutral, except on the grid
    let mut gear = i32::from(m.gear);
    let step = if held(input::GEAR_UP) {
        1
    } else if held(input::GEAR_DOWN) {
        -1
    } else {
        0
    };
    if step != 0 {
        gear += step;
        if automatic && gear == 0 {
            gear += step;
        }
    }
    m.gear = gear.max(-1).min(setup.top_gear()) as i8;

    // the pedals of the last tick decide whether the clutch closes
    let wanted = m.throttle > 0.0 || m.brake > 0.0 || m.axle_speed.abs() > ROLLING;
    m.clutch = if held(input::CLUTCH) || m.hold != 0 || !wanted {
        0.0
    } else {
        let step = (dt / gearbox.clutch_speed).s();
        r((r(m.clutch) + step).s()).clamp(0.0, 1.0).s()
    };

    // a car of another computer keeps the pedals that came with its report
    let remote = p.car.control == control::NETWORK;
    if held(input::ACCELERATE) {
        m.accelerate_ramp = ramp(dt, engine.accelerator_speed, m.accelerate_ramp, m.accelerate_target);
    }
    if !remote {
        let pedal = r(m.axis).max(m.ai_throttle).max(m.accelerate_ramp);
        m.throttle = pedal.clamp(0.0, 1.0).s();
    }
    if held(input::BRAKE) {
        m.brake_ramp = ramp(dt, brakes.speed, m.brake_ramp, m.brake_target);
    }
    if !remote {
        let pedal = (-r(m.axis)).max(m.ai_brake).max(m.brake_ramp);
        m.brake = pedal.clamp(0.0, 1.0).s();
    }
    m.handbrake = if held(input::HANDBRAKE) {
        ramp(dt, brakes.speed, m.handbrake, 1.0)
    } else {
        0.0
    };
    p.car.brake_lights = u8::from(m.brake > 0.0 || m.handbrake > 0.0);

    if p.car.control == control::PLAYER_ACTIVE {
        let (pressed, still) = (held(input::BOOST), held(input::BOOST_HELD));
        let keys = w.boost_keys;
        let rules = if pressed {
            keys.pressed
        } else if still {
            keys.held
        } else {
            keys.released
        };
        if let Some(rules) = modes::boost_rules(rules) {
            if pressed {
                rules.boost_pressed(w, car);
            } else if still {
                rules.boost_held(w, car);
            } else {
                rules.boost_released(w, car);
            }
        }
    }

    // backwards the brake pedal is the accelerator
    let p = parts(w, car);
    let m = p.model;
    let state = &p.body.state;
    m.swapped = 0;
    if automatic && (m.gear == -1 || state.velocity[0].dot(state.attitude[0].forward) < -2.0) {
        std::mem::swap(&mut m.throttle, &mut m.brake);
        m.swapped = 1;
    }

    if !is_ai(p.car) {
        if p.clock.replay_mode != PLAYING {
            replay::quantise(m);
        }
        [m.throttle, m.brake] = replay::pedals(m);
    }
}
