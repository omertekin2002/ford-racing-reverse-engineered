//! SECONDS_OUT, shown as TOKEN GRAB (`modes-special.md` 7). Owner: sim-modes-special.

use super::*;
use crate::world::BonusId;
use crate::world::modes::SecondsOut as State;

/// Colours of the "-1" and the "+1", 0x8fc2cc and 0x8fc2ac.
const GREEN: u32 = 0xff06_ae06;
const RED: u32 = 0xff9b_1734;

/// The rules.
pub struct SecondsOut;

impl Mode for SecondsOut {
    /// 0x4f5330 with 0x4f5730. Only tokens of the first kind decide how many are needed.
    fn init(&self, w: &mut World) {
        let [k1, k2, base, factor] = w.session.targets[..] else {
            panic!("SECONDS_OUT needs two factors, a time and a tuning value");
        };
        // 0x4ed050
        let count = |kind: i32| w.bonuses.iter().filter(|b| b.kind == kind).count() as i32;
        let first = count(tokens::kind::GOOD_1);
        let needed = r((Real::int(first) * k2).s()).to_i32();
        let limit = (r(factor) * (r(base) * k1)).s();
        w.modes.seconds = State {
            left: needed,
            humans: w.flow.race.humans,
            total: first + count(tokens::kind::GOOD_2) + count(tokens::kind::GOOD_3),
            needed,
            clock: limit,
            limit,
            factors: [k1, k2],
            next: [[0, GREEN], [0, RED]],
            player: car_of_player(w, 0),
            ..Field::zero()
        };
    }

    /// 0x4f5510. The clock runs from the start line to the finish.
    fn tick(&self, w: &mut World) {
        let dt = w.clock.tick_dt;
        let s = &mut w.modes.seconds;
        flying::update(&mut [&mut s.minus, &mut s.plus], &mut s.sprite_delay, dt);
        if s.player.is_some_and(|p| w.cars[p.i()].finish == finish::RACING) {
            s.clock = count_down(s.clock, dt, f32::MAX);
        }
        if s.clock == 0.0 {
            s.finished = 1;
            out_of_time(w);
        }
    }

    /// 0x4f56f0: the first car over the line ends it, and wins if no token is missing.
    fn lap(&self, w: &mut World, car: CarId) {
        let s = &mut w.modes.seconds;
        if s.left == 0 {
            s.winner = Some(car);
        }
        s.finished = 1;
        end(w);
    }

    /// 0x4f55d0.
    fn bonus(&self, w: &mut World, _car: CarId, bonus: BonusId) {
        let s = &mut w.modes.seconds;
        if s.player.is_none_or(|p| w.cars[p.i()].finish != finish::RACING) {
            return;
        }
        let token = &mut w.bonuses[bonus.i()];
        if !tokens::in_play(token) {
            return;
        }
        token.flags = token.flags & !tokens::VISIBLE | tokens::TAKEN;
        if token.kind == tokens::kind::BAD {
            s.left = s.needed.min(s.left + 1);
            s.bad += 1;
            flying::launch(&mut s.plus, &mut s.next[1][0], &mut s.sprite_delay);
            play(w, UiSound::Negative);
        } else {
            s.left = (s.left - 1).max(0);
            s.collected += 1;
            flying::launch(&mut s.minus, &mut s.next[0][0], &mut s.sprite_delay);
            play(w, UiSound::Positive);
        }
    }

    /// 0x4f5720, 0x4f5770.
    fn result(&self, w: &mut World) {
        let s = w.modes.seconds.clone();
        set_winner(w, s.winner, s.humans);
        let results = &mut w.flow.results;
        results.time_limit = s.limit;
        results.finished[0] = s.finished;
        results.time_left = s.clock;
        results.gates_passed = (s.needed - s.left).max(0);
        results.gates_missed = s.needed;
    }
}
