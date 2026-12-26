//! Rules for two humans and for network cars (`multiplayer.md`). Owner: multiplayer.
//!
//! | file | part |
//! |---|---|
//! | this one | catch-up of a split screen, the cars of other computers, the pause of a network race |
//! | [`packet`] | what a computer reports of its car, 44 bytes |
//! | [`race`] | the rules of a network race and its table of places |
//!
//! `fr3-net` carries the reports and the messages of [`race::Message`]; nothing here knows of sockets.

pub mod packet;
pub mod race;

use crate::world::car::{control, finish};
use crate::world::race::{FadeDone, race_state};
use crate::world::{BodyId, CarId, World};
use crate::{core, drivetrain, faders, modes, session};
use fr3_api::sound::SoundEvent;
use fr3_base::num::{clamp, wrap01};
use fr3_base::{Mat, Real, r};
use packet::CarReport;

/// Flow type of a race of two players on one screen.
const SPLIT_SCREEN: i32 = 3;
/// Flow type of a network game.
pub const NETWORK: i32 = 6;
/// Without a report for this long a car of another computer becomes a ghost, s (0x4e0151).
const SILENCE: f32 = 2.0;
/// The gap between the drawn and the reported place closes in half a second (0x55d708).
const CLOSING: f32 = 2.0;
/// Squared gap that is not worth closing, m2 (0x55d704).
const SMALL_GAP: f32 = 0.01;

/// 0x511fc0: engine power of the two humans of a split screen by their distance: the one in front loses, the other gains. The setting CATCH UP is asked where the engine
/// uses it.
pub fn catch_up(w: &mut World) {
    let [Some(first), Some(second)] = w.session.players else {
        return;
    };
    if w.flow.flow != SPLIT_SCREEN {
        return;
    }
    let s = &w.session;
    let [a, b] = [first, second].map(|c| w.cars[c.i()].progress);
    let apart = (r(a) - b).abs().s();
    let gap = (r(apart) * w.line.length).s().clamp(0.0, s.catch_up_max);
    let part = ((r(gap) - s.catch_up_min) / (r(s.catch_up_max) - s.catch_up_min))
        .s()
        .clamp(0.0, 1.0);
    let (leader, loser) = if a <= b { (second, first) } else { (first, second) };
    let powers = [s.leader_power, s.loser_power].map(|p| (r(p) * part).s());
    w.models[leader.i()].catchup = powers[0];
    w.models[loser.i()].catchup = powers[1];
}

/// 0x4de110: cars of other computers are seen through near one's own, when cars do not touch each other (attribute 3 of the session).
pub fn network_opacity(w: &mut World) {
    let Some(own) = w.session.players[0] else { return };
    if w.session.collisions {
        return;
    }
    let own = w.cars[own.i()].matrix.pos;
    for c in w.cars.iter_mut().filter(|c| c.control == control::NETWORK) {
        c.network_opacity[0] = (own.distance_squared(c.matrix.pos) * 0.0625).s().clamp(0.2, 1.0);
    }
}

/// The car of the member of a network game with this number (participant +0x40, car +0xd0).
pub fn car_of(w: &World, member: i32) -> Option<CarId> {
    let entrant = w.flow.race.participants.iter().find(|p| p.net_id == member)?;
    Some(CarId::new(entrant.grid_index as usize))
}

/// 0x4928c0: the car of another computer takes part, or is off the track until its first report comes.
pub fn set_active(w: &mut World, car: CarId, active: bool) {
    core::set_active(w, BodyId::new(car.i()), active);
    let c = &mut w.cars[car.i()];
    c.hidden = !active;
    if !active {
        c.control = control::AI_INACTIVE;
        return;
    }
    if c.control != control::NETWORK {
        // 0x4df124: until now the drawn object followed the car
        c.shown = c.matrix;
    }
    c.control = control::NETWORK;
    c.finish = finish::GRID;
}

/// 0x493335, 0x4935a5: its driver has left, or is not racing any more.
pub fn leave(w: &mut World, car: CarId) {
    set_active(w, car, false);
    w.cars[car.i()].finish = finish::OUT;
}

/// 0x4dee80: a report of the car arrives. The car stands there at once; the picture follows. `times` are the times of the report before and of this one.
pub fn receive(w: &mut World, car: CarId, before: &CarReport, now: &CarReport, times: [f32; 2]) {
    let pedal = |b: u8| (Real::int(b.into()) * (1.0f32 / 255.0)).s();
    let c = &mut w.cars[car.i()];
    (c.progress, c.u) = (now.progress, wrap01(now.progress));
    let mut pose = packet::rotation(now.rotation);
    pose.pos = now.position;
    // 0x50b6c0 goes on from the report for a time of 0: that only turns a -0 into a 0
    let acceleration = packet::vector(now.acceleration, packet::MAX_ACCELERATION);
    let velocity = packet::vector(now.velocity, packet::MAX_SPEED).plus(acceleration.times(0.0f32));
    let momentum = packet::vector(now.momentum, packet::MAX_MOMENTUM);
    // The steering is read as a number without a sign, and the older one with the scale of the pedals: to the left the wheels are drawn turned to the right. (The car
    // itself is put where the report says.)
    let steer = (Real::int((now.steer as u8).into()) * packet::STEER_UNIT).s();
    c.remote_pedals = [pedal(now.brake), steer, pedal(now.throttle)];
    c.remote_pedals_before = [pedal(before.brake), pedal(before.steer as u8), pedal(before.throttle)];
    c.remote_from = c.shown.to_quaternion();
    c.remote_to = pose.to_quaternion();
    c.remote_part = 0.0;
    c.remote_interval = (r(times[1]) - times[0]).s();
    c.remote_silence = 0.0;
    c.remote_gap = c.shown.pos.minus(pose.pos);
    c.remote_left = c.remote_gap;
    // only the first stage gets the place and the turned inertia
    let body = BodyId::new(car.i());
    let state = &mut w.body_mut(car).state;
    let inertia = pose.times_transposed(&state.inverse_inertia.times(&pose));
    state.inverse_world_inertia[0] = Mat {
        pos: state.inverse_world_inertia[0].pos,
        ..inertia
    };
    *state.position[0] = pose.pos;
    core::set_matrix(w, body, pose, Some(momentum));
    for stage in &mut w.body_mut(car).state.velocity {
        *stage = velocity.into();
    }
    drivetrain::publish(w, car);
    let m = &mut w.models[car.i()];
    m.gear = now.gear;
    m.rpm = f32::from(now.rpm);
}

/// 0x4e0089..0x4e030c of the car update: the picture of a car of another computer turns from where it was drawn to the reported pose within the time between two reports,
/// and its distance from the car closes. After two seconds without a report the car is a ghost.
pub fn remote_car(w: &mut World, car: CarId) {
    let dt = w.clock.substep;
    let c = &mut w.cars[car.i()];
    let step = if c.remote_interval > 0.0 {
        (r(dt) / c.remote_interval).s()
    } else {
        0.0
    };
    c.remote_part = (r(c.remote_part) + step).s().min(1.0);
    let turned = c.remote_from.slerp(c.remote_to, c.remote_part);
    c.shown = Mat {
        pos: c.matrix.pos,
        ..Mat::from_quaternion(turned)
    };
    c.remote_silence = (r(dt) + c.remote_silence).s();
    let silent = c.remote_silence >= SILENCE;
    let active = w.body(car).active != 0;
    if silent {
        if active {
            fade_out(w, car);
        }
    } else {
        if !active && w.flow.race_state == race_state::RACING {
            fade_in(w, car);
        }
        close_gap(w, car, dt);
    }
    // 0x4e0950, 0x4e0aa0, 0x4e0b50
    let c = &w.cars[car.i()];
    let ahead = extrapolation(c.remote_times, w.network.time);
    let pedal = |i: usize| {
        let (now, before) = (c.remote_pedals[i], c.remote_pedals_before[i]);
        ((r(now) - before) * ahead(now) + now).s()
    };
    // the steering does not go beyond the middle while the report before was on the other side of it
    let before = c.remote_pedals_before[1];
    let [least, most] = [before > 0.0, before < 0.0];
    let m = &mut w.models[car.i()];
    m.steer = clamp(pedal(1), if least { 0.0 } else { -1.0 }, if most { 0.0 } else { 1.0 });
    m.throttle = clamp(pedal(2), 0.0, 1.0);
    m.brake = clamp(pedal(0), 0.0, 1.0);
}

/// How far a pedal goes on beyond its last report. Nothing ever writes the two times (+0x158, +0x15c), so it is 0. (The original takes the value of the pedal for its
/// time here.)
fn extrapolation(times: [f32; 2], now: f32) -> impl Fn(f32) -> f32 {
    let apart = (r(times[0]) - times[1]).s();
    move |pedal| {
        if apart > 0.0 {
            ((r(now) - pedal) / apart).s()
        } else {
            0.0
        }
    }
}

/// 0x4e01c0: the drawn car comes nearer to the car itself.
fn close_gap(w: &mut World, car: CarId, dt: f32) {
    let c = &mut w.cars[car.i()];
    if c.remote_left.length_squared() < SMALL_GAP {
        return;
    }
    let share = -(r(dt) * CLOSING);
    let step = c.remote_gap.map(|g| (share * g).s());
    c.remote_left = c.remote_left.plus(step);
    let length = step.length_squared().s();
    if c.remote_left.length_squared() > length {
        c.shown.pos = c.matrix.pos.plus(c.remote_left);
    }
}

/// 0x4e0c00: a car whose driver pauses or is silent touches nobody any more and is half seen through.
pub fn fade_out(w: &mut World, car: CarId) {
    core::set_active(w, BodyId::new(car.i()), false);
    modes::stop_car(w, car);
    faders::create(w, car, faders::kind::OUT, 1.0, 1, [0.5, 1.0], FadeDone::None);
}

/// 0x4e0c50: it is there again.
pub fn fade_in(w: &mut World, car: CarId) {
    core::set_active(w, BodyId::new(car.i()), true);
    faders::create(w, car, faders::kind::IN, 1.0, 1, [0.5, 1.0], FadeDone::NetworkBack);
}

/// 0x492260, 0x492413: the message that a member pauses or goes on; it says only that something changes.
pub fn member_paused(w: &mut World, car: CarId) {
    if w.body(car).active != 0 {
        fade_out(w, car);
        w.cars[car.i()].remote_silence = SILENCE;
    } else {
        fade_in(w, car);
    }
}

/// 0x49f1c0: the own race stands still for nobody: the car becomes a ghost behind the pause menu. False when it is one already.
pub(crate) fn pause(w: &mut World) -> bool {
    let Some(own) = w.session.players[0].filter(|_| w.session.paused == 0) else {
        return false;
    };
    fade_out(w, own);
    w.network.messages.push(race::Message::Pause);
    w.network.paused = true;
    w.flow.stage = session::stage::UI;
    let sounds = [SoundEvent::MusicPause, SoundEvent::PauseAll, SoundEvent::Mix];
    w.output.sounds.extend(sounds);
    w.session.feedback_off[0] = true;
    w.session.paused = 1;
    true
}

/// 0x49f2b0: CONTINUE, and before END RACE.
pub(crate) fn resume(w: &mut World) {
    let Some(own) = w.session.players[0] else { return };
    w.session.paused = 0;
    w.network.paused = false;
    w.session.feedback_off[0] = false;
    w.output.sounds.extend([SoundEvent::MusicResume, SoundEvent::ResumeAll]);
    w.flow.stage = session::stage::RACE;
    fade_in(w, own);
    w.network.messages.push(race::Message::Pause);
}
