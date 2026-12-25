//! The race's input handlers 0x496b90 .. 0x4978a0: from an action event to the car model, the camera or the race
//! (`input-controls.md` 3). Owner: input.

use crate::camera;
use crate::drivetrain::{close_clutch, handbrake_off, handbrake_on, is_automatic, open_clutch};
use crate::tyres::table_lerp;
use crate::world::car::control;
use crate::world::model::input;
use crate::world::{CarId, Model, World};
use fr3_api::input::{Action, InputEvent, Phase, Source};
use fr3_base::{Real, r};

/// Controller types of the profile that an axis can steer with.
const PAD: i32 = 2;
const WHEEL: i32 = 3;

/// The combined pedal axis does nothing this near the middle (0x59167c, 0x591680).
const AXIS_DEAD: f32 = 0.22;
/// Share at the ends of that axis that is full throttle (0x591678) or full brake (0x591684).
const THROTTLE_FULL: f32 = 0.1;
const BRAKE_FULL: f32 = 0.01;
/// A held pedal (0x59168c, 0x591688 and the same for the brake).
const PEDAL_DEAD: f32 = 0.05;
const PEDAL_FULL: f32 = 0.8;
/// Dead zones of the steering: a key (0x59169c), a pad (0x5916a4, with the value that FR3AddOns puts there; the exe has 0.1), a wheel (0x5916ac).
const KEY_DEAD: f32 = 0.02;
const PAD_DEAD: f32 = 0.02;
const WHEEL_DEAD: f32 = 0.01;
/// `TriggerDeadZone` of FR3AddOns: 0.05, which the plugin reads with the game's truncating number mode.
const TRIGGER_DEAD: f32 = f32::from_bits(0x3d4c_cccc);

/// Applies one event of a pass. PAUSE and DEBUG_BORDER are the caller's. Handlers act only on a car with control
/// type 5 (0x496c80 .. 0x497400).
pub fn apply(w: &mut World, event: &InputEvent) {
    let player = usize::from(event.player);
    match (event.action, event.phase) {
        (Action::ChangeView | Action::ReplayView, Phase::Pressed) => return camera::request_next_view(w, player),
        (Action::LookBehind, Phase::Held | Phase::Idle) => {
            return camera::request_look_behind(w, player, event.value != 0.0);
        }
        (Action::ReplayPlayer, Phase::Pressed) => return camera::show_other_player(w),
        _ => {}
    }
    let Some(car) = w.session.players.get(player).copied().flatten() else {
        return;
    };
    if w.cars[car.i()].control != control::PLAYER_ACTIVE {
        return;
    }
    let v = event.value;
    match (event.action, event.phase) {
        (Action::Accelerator | Action::Brake, Phase::Axis) => {
            let m = &mut w.models[car.i()];
            match (event.source, event.control) {
                (Source::XInput, 5) => m.ai_throttle = trigger(m, v),
                (Source::XInput, 2) => m.ai_brake = trigger(m, v),
                _ => pedal_axis(m, v),
            }
        }
        (Action::SteerLeft | Action::SteerRight, Phase::Axis) => steer_axis(w, player, car, v),
        (Action::SteerLeft, Phase::Held) => steer_key(w, car, input::LEFT, v),
        (Action::SteerRight, Phase::Held) => steer_key(w, car, input::RIGHT, v),
        (Action::SteerLeft, Phase::Idle) => steer_off(&mut w.models[car.i()], input::LEFT),
        (Action::SteerRight, Phase::Idle) => steer_off(&mut w.models[car.i()], input::RIGHT),
        (Action::GearUp | Action::GearDown, _) if is_automatic(w, car) => {}
        (Action::GearUp, Phase::Pressed) => gear_on(&mut w.models[car.i()], input::GEAR_UP),
        (Action::GearUp, Phase::Idle) => gear_off(&mut w.models[car.i()], input::GEAR_UP),
        (Action::GearDown, Phase::Pressed) => gear_on(&mut w.models[car.i()], input::GEAR_DOWN),
        (Action::GearDown, Phase::Idle) => gear_off(&mut w.models[car.i()], input::GEAR_DOWN),
        (action, phase) => key(&mut w.models[car.i()], action, phase, v),
    }
}

/// The handlers that need only the car model.
fn key(m: &mut Model, action: Action, phase: Phase, v: f32) {
    match (action, phase) {
        // 0x496fc0, 0x497060. (With "pressure sensitive buttons" off the value is 1, which it always is for a key or button.)
        (Action::Accelerator, Phase::Held) => {
            m.input |= input::ACCELERATE;
            m.accelerate_target = part(v, PEDAL_DEAD, PEDAL_FULL);
        }
        (Action::Brake, Phase::Held) => {
            m.input |= input::BRAKE;
            m.brake_target = part(v, PEDAL_DEAD, PEDAL_FULL);
        }
        // 0x497040, 0x4970e0
        (Action::Accelerator, Phase::Idle) if m.input & input::ACCELERATE != 0 => {
            m.accelerate_ramp = 0.0;
            m.input &= !input::ACCELERATE;
        }
        (Action::Brake, Phase::Idle) if m.input & input::BRAKE != 0 => {
            m.brake_ramp = 0.0;
            m.input &= !input::BRAKE;
        }
        (Action::Handbrake, Phase::Held) => handbrake_on(m),
        (Action::Handbrake, Phase::Idle) => handbrake_off(m),
        // 0x497140, 0x4971c0, 0x497180: the pedal step calls the mode's boost routines
        (Action::Boost, Phase::Pressed) => m.input |= input::BOOST,
        (Action::Boost, Phase::Held) => m.input = m.input & !input::BOOST | input::BOOST_HELD,
        (Action::Boost, Phase::Idle) => m.input &= !(input::BOOST | input::BOOST_HELD),
        _ => {}
    }
}

/// `(v - dead) / ((1 - full) - dead)`, limited to 0..=1 (0x496ec0, 0x496f40, 0x496fc0, 0x497060).
fn part(v: f32, dead: f32, full: f32) -> f32 {
    r(((r(v) - dead) / (Real::ONE - full - dead)).s()).clamp(0.0, 1.0).s()
}

/// 0x496c80: one axis for both pedals, forward throttle. Exactly in the middle it keeps its value.
fn pedal_axis(m: &mut Model, v: f32) {
    let x = (r(v) * 2.0f32 - 1.0f32).s();
    if x > 0.0 {
        m.axis = part(x, AXIS_DEAD, THROTTLE_FULL);
    } else if x < 0.0 {
        m.axis = -part(-x, AXIS_DEAD, BRAKE_FULL);
    }
}

/// P:c970: a trigger of an XInput pad sets its own pedal without a ramp, whatever pedal the axis is bound to. Single precision, rounded to
/// nearest: the plugin computes with SSE.
fn trigger(m: &mut Model, v: f32) -> f32 {
    m.axis = 0.0;
    let f = ((v - TRIGGER_DEAD) / (1.0 - TRIGGER_DEAD)).min(1.0);
    if f < 0.0 { 0.0 } else { f }
}

/// 0x496b90, 0x496c00: asks for a gear with an open clutch.
fn gear_on(m: &mut Model, bit: u32) {
    m.input |= bit;
    open_clutch(m);
    m.gear_time = 0.0;
}

/// 0x496bc0, 0x496c30.
fn gear_off(m: &mut Model, bit: u32) {
    if m.input & bit != 0 && m.hold == 0 {
        m.input &= !bit;
        close_clutch(m);
    }
}

/// 0x4976c0, 0x4977c0: a key steers fully at once; the wheels follow with their own speed.
fn steer_key(w: &mut World, car: CarId, bit: u32, v: f32) {
    let control = w.slots[car.i()].control.expect("a car has a control record");
    let table = &w.db.controls[control.i()].dpad_input;
    let m = &mut w.models[car.i()];
    m.input |= bit;
    m.raw_steer = v;
    let x = (r(v) - KEY_DEAD) / (Real::ONE - KEY_DEAD);
    let (x, low, high) = if bit == input::LEFT {
        (-x, -1.0, 0.0)
    } else {
        (x, 0.0, 1.0)
    };
    let x = r(x.s()).clamp(low, high).s();
    m.steer = r(curve(table, x)).clamp(low, high).s();
}

/// 0x4977a0, 0x4978a0.
fn steer_off(m: &mut Model, bit: u32) {
    m.raw_steer = 0.0;
    if m.input & bit != 0 {
        m.steer = 0.0;
        m.input &= !bit;
    }
}

/// 0x497270: an axis steers with the shape of the controller type of the profile: 0x497440 pad, 0x497590 wheel. With the keyboard as controller it
/// does nothing.
fn steer_axis(w: &mut World, player: usize, car: CarId, v: f32) {
    let controller = w.settings[player].controller;
    let dead = match controller {
        PAD => PAD_DEAD,
        WHEEL => WHEEL_DEAD,
        _ => return,
    };
    let control = w.slots[car.i()].control.expect("a car has a control record");
    let table = &w.db.controls[control.i()].joypad_input;
    let m = &mut w.models[car.i()];
    let a = (r(v) * 2.0f32 - 1.0f32).s();
    m.raw_steer = a;
    let width = (Real::ONE - dead).s();
    let x = if a > dead {
        ((r(a) - dead) / width).s()
    } else if a < -dead {
        ((r(a) + dead) / width).s()
    } else {
        0.0
    };
    let x = r(x).clamp(-1.0, 1.0).s();
    m.steer = if controller == PAD {
        r(curve(table, x)).clamp(-1.0, 1.0).s()
    } else {
        x
    };
}

/// 0x5125d0, 0x512640: a table of ten values over 0..=0.9 with the sign of `x`.
fn curve(table: &[f32; 10], x: f32) -> f32 {
    let v = table_lerp(table, (r(x).abs() * 10.0f32).s()).s();
    if x < 0.0 { -v } else { v }
}
