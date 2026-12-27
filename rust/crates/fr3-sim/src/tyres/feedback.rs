//! Vibration by the surface and the suspension, and the force of a steering wheel (`input-controls.md` 6, 7).

use super::steering::STEERING_WHEEL;
use super::{Parts, parts};
use crate::replay::mode::PLAYING;
use crate::world::car::control;
use crate::world::race::race_state;
use crate::world::{CarId, World};
use fr3_api::input::Rumble;
use fr3_base::num::sgn;
use fr3_base::{Real, r};

/// Effect THUMP of `vibrate\pc.dat`.
const THUMP: u8 = 10;
/// Track locations with bottom-out vibration.
const ALASKA: i32 = 1;
const PACIFIC: i32 = 6;

/// 0x497db0: may a vibration start for this player? (That the effect runs already, or that no record is free, is known
/// to the player of effects in `fr3-input`.)
pub(crate) fn may_vibrate(w: &World, player: usize) -> bool {
    w.settings[player].vibration && w.clock.replay_mode != PLAYING
}

/// 0x5082e0: vibration when a wheel goes more than 3.5 cm beyond its upper stop, on the off-road locations.
pub(super) fn bottom_out(w: &mut World, car: CarId, location: i32, player: i32) {
    let timer = &mut w.slots[car.i()].impact_timer;
    if !matches!(location, ALASKA | PACIFIC) || *timer != 0.0 || !(0..2).contains(&player) {
        return;
    }
    *timer = 0.5;
    if may_vibrate(w, player as usize) {
        w.output.rumble.push(Rumble::Start {
            player: player as u8,
            id: THUMP,
            looped: false,
        });
    }
}

/// 0x498010: vibration by the surface under the front wheels. Runs once per pass of the main loop, before the effects
/// are played (0x497ed0), only in a running race that is not paused.
pub fn surface_rumble(w: &mut World) {
    if w.flow.race_state != race_state::RACING || w.session.paused != 0 {
        return;
    }
    for player in 0..(w.flow.race.humans.clamp(0, 2) as usize) {
        let Some(car) = w.session.players[player] else {
            continue;
        };
        let surfaces = [0, 1].map(|i| {
            let triangle = w.body(car).points[i].cache.ground.triangle?;
            w.geometry.surface(triangle).map(|(_, surface)| surface)
        });
        surface_rumble_on(w, player, car, surfaces);
    }
}

/// [`surface_rumble`] of one car whose front wheels are over triangles with these surfaces.
pub fn surface_rumble_on(w: &mut World, player: usize, car: CarId, surfaces: [Option<u8>; 2]) {
    if w.cars[car.i()].control != control::PLAYER_ACTIVE {
        return;
    }
    let allowed = may_vibrate(w, player);
    let side = {
        let c = &w.cars[car.i()];
        (r(c.line_distance) + c.line_offset) / w.line.width[c.node as usize]
    };
    let mut loops = w.session.vibration[player].surface;
    let p = parts(w, car);
    let index = player;
    let player = player as u8;
    let mut events = Vec::new();
    for (i, surface) in surfaces.into_iter().enumerate() {
        let surface = surface
            .filter(|_| p.body.points[i].grounded != 0)
            .map(|s| &p.db.surfaces[s as usize])
            .filter(|s| s.rumble > 0);
        let id = surface.map_or(0, |s| s.rumble as u8);
        let running = loops[i];
        if running != 0 && running != id {
            events.push(Rumble::Stop { player, id: running });
            loops[i] = 0;
        }
        let Some(surface) = surface else {
            continue;
        };
        if loops[i] == 0 {
            // one effect runs once: the second wheel on the same surface waits until the first one leaves it
            if !allowed || loops[1 - i] == id {
                continue;
            }
            loops[i] = id;
            events.push(Rumble::Start {
                player,
                id,
                looped: true,
            });
        }
        let mut scale = (r(p.model.axle_speed) * 0.04f32).s();
        if surface.scale_bumps != 0 {
            // signed: nothing on the left half of the track
            scale = (r(scale) * side).s();
        }
        events.push(Rumble::Scale {
            player,
            id,
            scale: r(scale).clamp(0.0, 1.0).s(),
        });
    }
    w.session.vibration[index].surface = loops;
    w.output.rumble.append(&mut events);
}

/// 0x513320: adds the one of two values with the larger magnitude, limited to -1..=1.
fn add(p: &mut Parts, a: f32, b: f32) {
    if p.clock.replay_mode == PLAYING {
        return;
    }
    let value = if b.abs() < a.abs() { a } else { b };
    p.model.force_feedback = (r(p.model.force_feedback) + value).clamp(-1.0, 1.0).s();
}

/// 0x512d80 and 0x5133e0: collects the force of a steering wheel and hands it out. After the model step of every
/// substep, for a human's car while the system runs (state 6).
pub fn wheel_force(w: &mut World, car: CarId) {
    let width = {
        let c = &w.cars[car.i()];
        w.line.width[c.node as usize]
    };
    let p = &mut parts(w, car);
    let speed = r(p.model.axle_speed).abs();
    let on = [0, 1].map(|i| p.body.points[i].grounded != 0);

    // 1. the tyres turn the wheel back
    if (on[0] || on[1]) && speed > 1.0 {
        let mut sum = 0.0f32;
        for i in (0..2).filter(|&i| on[i]) {
            let wheel = p.wheel(i);
            sum = (r(wheel.lateral_coefficient) * sgn(wheel.raw_slip_angle) + sum).s();
        }
        let sum = (r(sum) * 0.5f32).s();
        add(p, sum, sum);
    }

    // 2. shaking while tyres slip
    let mut slip = 0.0f32;
    if speed > 2.0 {
        for i in (0..4).filter(|&i| p.body.points[i].grounded != 0) {
            slip = slip.max(p.wheel(i).slip);
        }
    }
    if slip > 50.0 && p.slot.speed.abs() > 1.0 {
        let shake = |i: usize, sign: f32| {
            let step = if on[i] { sign * p.wheel(i).angle_step } else { 0.0 };
            let slip = p.wheel(i).slip.max(p.wheel(i + 2).slip);
            (r(slip) * 2.0f32 * step).s()
        };
        let (left, right) = (shake(0, 1.0), shake(1, -1.0));
        add(p, left, right);
    }

    // 3. one front wheel on the grass pulls
    let mut drag = if on[0] { p.surface(0).drag } else { 0.0 };
    if on[1] {
        drag = (r(drag) - p.surface(1).drag).s();
    }
    let pull = -(r((speed / 100.0f32).s()) * drag);
    if pull.abs() > 0.01f32 {
        add(p, pull.s(), pull.s());
    }

    // 4. the engine in neutral
    if p.model.gear == 0 {
        let engine = &p.db.engines[p.slot.engine.expect("a car has an engine").i()];
        let part = (r(p.model.rpm) / engine.max_rpm).s();
        let shake = r(p.model.crank).sin() * part;
        if shake.abs() > 0.25 {
            add(p, shake.s(), shake.s());
        }
    }

    // 5. bumps
    let threshold = r(p.clock.substep) * 0.5f32;
    let mut bumps = [0, 1].map(|i| {
        if !on[i] {
            return 0.0;
        }
        let mut change = p.wheel(i).delta_deflection.abs();
        let strength = if p.body.points[i].bump.abs() < 1e-4 {
            if threshold > change {
                change = 0.0;
            }
            20.0f32
        } else {
            15.0
        };
        (r(change) * if i == 0 { -strength } else { strength }).s()
    });
    if p.surface(0).scale_bumps.min(p.surface(1).scale_bumps) != 0 {
        let part = ((r(p.car.line_distance) / width).abs() * 3.0f32).s();
        let part = r(part).clamp(0.0, 1.0);
        bumps = bumps.map(|b| (b * part).s());
    }
    add(p, bumps[0], bumps[1]);

    send(w, car);
}

/// 0x5133e0: a player with a steering wheel gets the sum times the strength of the profile; the sum starts again at 0.
fn send(w: &mut World, car: CarId) {
    let force = r(std::mem::take(&mut w.models[car.i()].force_feedback)).clamp(-1.0, 1.0);
    if w.cars[car.i()].control != control::PLAYER_ACTIVE {
        return;
    }
    let player = w.slots[car.i()].player;
    let Some(settings) = usize::try_from(player).ok().and_then(|p| w.settings.get(p)) else {
        return;
    };
    if settings.controller == STEERING_WHEEL && w.clock.replay_mode != PLAYING {
        let force = (Real::from(settings.wheel_strength) * force).s();
        w.output.wheel_forces.push((player as u8, force));
    }
}
