//! RACING and RACING_BOOST (`modes-standard.md` 6, 7). Owner: sim-modes.

use super::*;
use crate::world::car::CarTick;
use crate::world::modes::Racing as State;

/// Boosts of a car per lap.
const BOOSTS: u8 = 2;
/// Burn time of a boost, s.
const BURN: f32 = 7.0;

/// The rules.
pub struct Racing;

impl Mode for Racing {
    /// 0x4f3df0.
    fn init(&self, w: &mut World) {
        let race = &w.flow.race;
        let boost = race.mode == mode::RACING_BOOST;
        let humans = race.humans;
        w.modes.racing = State {
            boost: boost.into(),
            laps: race.laps,
            humans,
            cars: race.cars,
            players: cars_of_players(w, humans),
            ..Field::zero()
        };
        if boost {
            // 0x4f09b0
            for c in &mut w.cars {
                c.boosts = BOOSTS;
            }
        }
    }

    /// 0x4f3eb0. The race is over when the last human crosses the line; the cars of the AI only keep their places.
    fn lap(&self, w: &mut World, car: CarId) {
        let player = player_of(w, car);
        let s = &mut w.modes.racing;
        let laps = s.laps;
        if s.boost != 0 && i32::from(w.cars[car.i()].lap) < laps {
            if let Some(p) = player {
                s.refilling[p] = 1;
                s.refill[p] = 0.0;
                play(w, UiSound::Recharge);
            }
            w.cars[car.i()].boosts = BOOSTS;
        }
        best_lap(w, car);
        if w.cars[car.i()].finish != finish::RACING {
            return;
        }
        let finished = next_lap(w, car, laps);
        w.cars[car.i()].finish = finished;
        if finished == finish::FINISHED {
            let s = &mut w.modes.racing;
            if let Some(p) = player {
                s.finished[p] = 1;
            }
            s.winner = s.winner.or(Some(car));
            ai::hand_over(w, car);
            if humans_done(w, &w.modes.racing.players) {
                end(w);
            }
        } else if player == Some(0) && matches!(w.mode(), mode::RACING | mode::RACELINE) {
            play(w, UiSound::Clock);
            // 0x51da40
            if laps - (i32::from(w.cars[car.i()].lap) - 1) == 1 {
                say(w, 0x65);
            }
        }
    }

    /// 0x4f4030, 0x4f41e0, 0x4f3ea0: the boost button does nothing any more. The demo has no results.
    fn result(&self, w: &mut World) {
        w.boost_keys.pressed = BoostRules::None;
        if w.clock.attract_demo != 0 {
            return;
        }
        let s = w.modes.racing.clone();
        set_winner(w, s.winner, s.humans);
        for (p, car) in s.players.into_iter().enumerate() {
            if let Some(car) = car {
                set_result(w, p, s.finished[p], car);
            }
        }
        if s.boost == 0 {
            offer_records(w);
        }
    }

    /// 0x4f4050. Works in the whole race, also before the line.
    fn boost_pressed(&self, w: &mut World, car: CarId) {
        let c = &mut w.cars[car.i()];
        if c.boost_time != 0.0 {
            return;
        }
        if c.boosts == 0 {
            say(w, 1);
            play(w, UiSound::BoostEmpty);
        } else if w.flow.race_state == race_state::RACING {
            c.boosts -= 1;
            c.boost_time = BURN;
            c.tick = CarTick::BoostBurn;
            play(w, UiSound::BoostOn);
        }
    }

    /// 0x4f40f0.
    fn car_tick(&self, w: &mut World, car: CarId) {
        let c = &mut w.cars[car.i()];
        let id = car.i() as u8;
        if c.boost_time == 0.0 {
            w.output.sounds.push(SoundEvent::Boost { car: id, at: None });
            w.models[car.i()].boost = 0.0;
            c.tick = CarTick::None;
            return;
        }
        if c.control == control::PLAYER_ACTIVE {
            let at = Some((c.matrix.pos, c.velocity));
            w.output.sounds.push(SoundEvent::Boost { car: id, at });
        }
        w.models[car.i()].boost = 2.0;
        let left = (r(c.boost_time) - w.clock.substep).s();
        c.boost_time = if left > 0.0 { left } else { 0.0 };
    }

    /// 0x4f433c: the bar of a refill fills within a second.
    fn hud_drawn(&self, w: &mut World, _car: CarId, player: usize, dt: f32) {
        let s = &mut w.modes.racing;
        if player > 1 || s.boost == 0 || s.refilling[player] == 0 {
            return;
        }
        let refill = (r(dt) + s.refill[player]).s();
        s.refill[player] = if refill > 0.0 { refill.min(1.0) } else { 0.0 };
        if s.refill[player] == 1.0 {
            (s.refilling[player], s.refill[player]) = (0, 0.0);
            say(w, 2);
        }
    }
}
