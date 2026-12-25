//! RACELINE (`modes-special.md` 4). Owner: sim-modes-special.

pub mod ribbon;

use super::*;
use crate::track::line;
use crate::world::car::CarTick;
use crate::world::modes::Raceline as State;
use fr3_api::draw::EffectVertex;
use std::sync::Arc;

/// Boost that the bar holds, s.
const FULL: f32 = 5.0;
/// Charge won per second on the line.
const RATE: f32 = 0.5;
/// The line changes its colour in this time, s.
const FADE: f32 = 0.25;
/// Colours of the line beside it and on it, 0x8fc2ac and 0x8fc2cc.
const RED: u32 = 0xff9b_1734;
const GREEN: u32 = 0xff06_ae06;

/// Values of `bar_state`.
mod bar {
    pub const CHARGED: i32 = 1;
    pub const BURNING: i32 = 2;
    pub const EMPTY: i32 = 3;
    pub const CHARGING: i32 = 4;
}

/// The rules.
pub struct Raceline;

impl Mode for Raceline {
    /// 0x4f3630. The original builds the ribbon of every track when it is loaded (0x49fb40); no other mode shows it.
    fn init(&self, w: &mut World) {
        let race = &w.flow.race;
        let (laps, humans, cars) = (race.laps, race.humans, race.cars);
        let player = car_of_player(w, 0);
        let size = player
            .map(|p| drafting::dimensions(w, &w.cars[p.i()]))
            .unwrap_or_default();
        let factor = match w.session.level {
            1 => 1.5f32,
            2 => 1.4,
            _ => 1.2,
        };
        w.session.show_line = 1;
        w.modes.raceline = State {
            laps,
            humans,
            cars,
            car_width: size.x,
            car_length: size.z,
            target_time: (r(w.session.targets[0]) * factor).s(),
            colour: RED,
            player,
            ..Field::zero()
        };
        w.ribbon = Arc::new(ribbon::Ribbon::new(&w.line, &w.geometry));
    }

    /// 0x4f37d0.
    fn tick(&self, w: &mut World) {
        let dt = w.clock.tick_dt;
        let s = &mut w.modes.raceline;
        (s.charging, s.on_line) = (0, 0);
        let Some(player) = s.player else { return };
        let c = &w.cars[player.i()];
        let along = line::forward(&w.line, c.u);
        // a car that stands across the road may be further away
        let turned = Real::ONE - along.dot(c.matrix.forward).abs();
        let reach = ((r(s.car_length) - s.car_width) * turned + s.car_width).s();
        let on_line = c.line_distance.abs() < reach && c.previous_line_distance.abs() < reach;
        s.on_line = on_line.into();
        if c.progress <= 0.0 {
            return;
        }
        if on_line {
            s.charge = clamp((r(dt) * RATE + s.charge).s(), 0.0, FULL);
            s.charging = 1;
        }
        let step = if on_line { r(dt) } else { -r(dt) };
        s.colour_timer = clamp((r(s.colour_timer) + step).s(), 0.0, FADE);
        s.colour = colour(s.colour_timer);
    }

    /// 0x4f3a50. The race ends with the first human who finishes. The winner is the first car that finishes in the first place by the places of the last tick.
    fn lap(&self, w: &mut World, car: CarId) {
        if w.modes.raceline.player == Some(car) {
            let c = &mut w.cars[car.i()];
            c.best_lap = better(c.best_lap, c.lap_time);
        }
        if w.cars[car.i()].finish != finish::RACING {
            return;
        }
        let finished = next_lap(w, car, w.modes.raceline.laps);
        let c = &mut w.cars[car.i()];
        c.finish = finished;
        if finished != finish::FINISHED {
            return;
        }
        let s = &mut w.modes.raceline;
        if s.winner.is_none() && c.place == 1 {
            s.winner = Some(car);
        }
        if c.control == control::PLAYER_ACTIVE {
            s.finished = 1;
            ai::hand_over(w, car);
            end(w);
        }
    }

    /// 0x4f3b30, 0x4f3cd0. (A boost that burns now goes on: its button is not read any more.)
    fn result(&self, w: &mut World) {
        let s = w.modes.raceline.clone();
        set_winner(w, s.winner, s.humans);
        if let Some(player) = s.player {
            set_result(w, 0, s.finished, player);
        }
        w.session.show_line = 0;
    }

    /// 0x4f3b40. All humans use the one charge.
    fn boost_pressed(&self, w: &mut World, car: CarId) {
        if !at_work(w) {
            return;
        }
        let charge = w.modes.raceline.charge;
        let c = &mut w.cars[car.i()];
        c.boost_time = charge;
        c.tick = CarTick::RacelineBoost;
        if charge == 0.0 {
            play(w, UiSound::BoostEmpty);
        }
    }

    /// 0x4f3b80. Every substep takes the time of a whole tick away.
    fn boost_held(&self, w: &mut World, car: CarId) {
        if !at_work(w) {
            return;
        }
        let s = &mut w.modes.raceline;
        s.charge = count_down(s.charge, w.clock.tick_dt, FULL);
        w.cars[car.i()].boost_time = s.charge;
        if s.charge > 0.0 {
            s.bar_state = bar::BURNING;
        }
    }

    /// 0x4f3bf0.
    fn boost_released(&self, w: &mut World, car: CarId) {
        if !at_work(w) {
            return;
        }
        w.cars[car.i()].boost_time = 0.0;
        let s = &mut w.modes.raceline;
        s.bar_state = if s.charging != 0 {
            bar::CHARGING
        } else if s.charge > 0.0 {
            bar::CHARGED
        } else {
            bar::EMPTY
        };
    }

    /// 0x4f3c40.
    fn car_tick(&self, w: &mut World, car: CarId) {
        let c = &mut w.cars[car.i()];
        let burning = c.boost_time != 0.0;
        if !burning {
            c.tick = CarTick::None;
        }
        w.models[car.i()].boost = if burning { 2.0 } else { 0.0 };
        w.output.sounds.push(SoundEvent::Boost {
            car: car.i() as u8,
            at: burning.then_some((c.matrix.pos, c.velocity)),
        });
    }
}

/// The line on the road for a view whose car is drawn at `place` ([`fr3_api::draw::RaceDraw::racing_line`]). It is there as long as the rules are at work.
pub fn drawn(w: &World, place: fr3_base::Vec3) -> Vec<[EffectVertex; 2]> {
    if w.session.show_line == 0 {
        return Vec::new();
    }
    let u = ribbon::Ribbon::viewer(&w.line, place);
    w.ribbon.visible(u, w.modes.raceline.colour)
}

/// Colour of the line: red, or green after a quarter of a second on it.
fn colour(timer: f32) -> u32 {
    let part = r(timer) * 4.0;
    let [_, red @ ..] = RED.to_be_bytes();
    let [_, green @ ..] = GREEN.to_be_bytes();
    let mix = |i: usize| {
        let (from, to) = (i32::from(red[i]), i32::from(green[i]));
        (Real::int(from) - Real::int(from - to) * part).to_i32() as u8
    };
    u32::from_be_bytes([0xff, mix(0), mix(1), mix(2)])
}
