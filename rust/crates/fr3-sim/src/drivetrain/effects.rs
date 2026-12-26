//! Sounds and vibration that come from engine and wheels (`car-drivetrain.md` 6, 16; `input-controls.md` 6).

use super::{NO_RECORD, record};
use crate::tyres::may_vibrate;
use crate::world::car::control;
use crate::world::{CarId, World};
use fr3_api::input::Rumble;
use fr3_api::sound::SoundEvent;
use fr3_base::r;

/// TURBO of [`crate::world::Engine::aspiration`].
const TURBO: i32 = 1;
/// Effects REV_LIMITER and SKID of `vibrate\pc.dat`.
const LIMITER: u8 = 8;
const SKID: u8 = 9;
/// First of the 5 EXHAUST_POP and of the 2 WASTE_GATE samples.
const EXHAUST_POP: u8 = 1;
const WASTE_GATE: u8 = 7;

/// 0x4dd3e0: backfire and dump-valve timers and sounds, and the timer between two impacts. At the end of the car update.
pub fn exhaust_sounds(w: &mut World, car: CarId) {
    let i = car.i();
    let engine = &w.db.engines[record(w, car).engine.expect(NO_RECORD).i()];
    let vents = engine.aspiration == TURBO
        && w.slots[i].dump_valve_timer == 0.0
        && -(r(engine.max_turbo_pressure) * 0.7f32) > r(w.models[i].pressure_step);
    let human = w.cars[i].control == control::PLAYER_ACTIVE;
    if human && vents {
        play(w, car, WASTE_GATE, 2);
        w.slots[i].dump_valve_timer = 1.0;
    }
    let shows_flames = w.cars[i].has_flames;
    if shows_flames && w.slots[i].backfire != 0 && w.slots[i].flame_timer == 0.0 {
        if human {
            play(w, car, EXHAUST_POP, 5);
        }
        w.slots[i].flame_timer = 0.166_666_67;
    }
    let dt = w.clock.tick_dt;
    let slot = &mut w.slots[i];
    let run_down = |timer: &mut f32| {
        if *timer != 0.0 {
            let left = (r(*timer) - dt).s();
            *timer = if left < 0.0 { 0.0 } else { left };
        }
    };
    if shows_flames {
        run_down(&mut slot.flame_timer);
    }
    run_down(&mut slot.dump_valve_timer);
    run_down(&mut slot.impact_timer);
}

/// Plays one of `count` samples from `first` on at the car, chosen by the game generator.
fn play(w: &mut World, car: CarId, first: u8, count: u32) {
    let id = first + (w.rng.game.draw() % count) as u8;
    let c = &w.cars[car.i()];
    w.output.sounds.push(SoundEvent::Place {
        id,
        position: c.matrix.pos,
        velocity: c.velocity,
        volume: 1.0,
    });
}

/// 0x498280: vibration of the rev limiter, and of wheels that spin or are locked, below third gear. For a human's car after every model step.
pub fn engine_rumble(w: &mut World, car: CarId) {
    let i = car.i();
    let player = w.drivers[i].player;
    if !(0..2).contains(&player) {
        return;
    }
    let allowed = may_vibrate(w, player as usize);
    let engine = &w.db.engines[record(w, car).engine.expect(NO_RECORD).i()];
    let max = r(engine.max_rpm);
    let m = &w.models[i];
    let running = &mut w.session.vibration[player as usize];
    let player = player as u8;
    let events = &mut w.output.rumble;

    let part = ((r(m.rpm) - max * 0.99f32) / (max * 0.01f32)).s();
    let part = part.clamp(0.0, 1.0);
    if part > 0.0 {
        if !running.limiter && allowed {
            running.limiter = true;
            events.push(start(player, LIMITER));
        }
        if running.limiter {
            events.push(Rumble::Scale {
                player,
                id: LIMITER,
                scale: part,
            });
        }
    } else if std::mem::take(&mut running.limiter) {
        events.push(Rumble::Stop { player, id: LIMITER });
    }

    // the four wheels share one effect: another one takes over when the wheel that runs it stops
    let moves = w.cars[i].speed.abs() >= 5.0 || m.throttle >= 0.25 || m.brake >= 0.25;
    let body = w.bodies[i].as_ref().expect("a car has a body");
    for (n, point) in body.points[..4].iter().enumerate() {
        if m.gear <= 2 && matches!(point.spin_state, 1..=3) {
            if moves && allowed && running.skid == [false; 4] {
                running.skid[n] = true;
                events.push(start(player, SKID));
            }
        } else if std::mem::take(&mut running.skid[n]) {
            events.push(Rumble::Stop { player, id: SKID });
        }
    }
}

fn start(player: u8, id: u8) -> Rumble {
    Rumble::Start {
        player,
        id,
        looped: true,
    }
}
