//! TIMEATTACK (`modes-standard.md` 10). Owner: sim-modes.

use super::*;
use crate::overlay;
use crate::world::modes::TimeAttack as State;

/// The rules.
pub struct TimeAttack;

impl Mode for TimeAttack {
    /// 0x4f64d0. The target (0x4f6790) comes with the race.
    fn init(&self, w: &mut World) {
        let target = w.session.targets.first().copied().unwrap_or_default();
        w.modes.time_attack = State {
            record_mode: ((w.flow.flow, w.flow.single_type) == (2, 3)).into(),
            laps: w.flow.race.laps,
            humans: w.flow.race.humans,
            target,
            start_target: target,
            player: car_of_player(w, 0),
            ..Field::zero()
        };
    }

    /// 0x4f6590.
    fn lap(&self, w: &mut World, car: CarId) {
        let laps = w.modes.time_attack.laps;
        let finished = next_lap(w, car, laps);
        let c = &mut w.cars[car.i()];
        c.finish = finished;
        let (time, left) = (c.last_lap, laps - i32::from(c.lap));
        let s = &mut w.modes.time_attack;
        s.best = better(s.best, time);
        let mut record = false;
        if time < s.target {
            s.winner = Some(car);
            if s.record_mode != 0 {
                record = true;
                s.target = time;
                overlay::banner2(w, 0, vec![Word::Id(0x313)], vec![Word::Raw(time_text(time))]);
            } else {
                s.finished = 1;
                end(w);
            }
        } else if finished == 0 {
            let behind = vec![Word::Raw(difference_text(time, s.target))];
            overlay::banner2(w, 0, vec![Word::Id(0x314)], behind);
        }
        if !record && w.modes.time_attack.finished == 0 && (0..=7).contains(&left) {
            say(w, 0x70 + left as u16);
        }
        play(w, UiSound::Clock);
        if finished == finish::FINISHED {
            w.modes.time_attack.finished = 1;
            end(w);
        }
    }

    /// 0x4f6740, 0x4f6820.
    fn result(&self, w: &mut World) {
        let s = &mut w.modes.time_attack;
        if s.record_mode != 0 && s.best < s.target && s.best > 0.1 {
            s.winner = s.player;
            s.finished = 1;
        }
        let s = s.clone();
        set_winner(w, s.winner, s.humans);
        let Some(player) = s.player else { return };
        let c = &mut w.cars[player.i()];
        c.best_lap = s.best;
        let class = c.record.map_or(0, |record| w.db.cars[record.i()].class);
        let results = &mut w.flow.results;
        results.finished[0] = s.finished;
        results.time_limit = s.start_target;
        results.best_lap[0] = s.best;
        results.class = class;
        offer_records(w);
    }
}

/// Minutes, seconds and hundredths of a number of hundredths, cut to the last one (0x52de60).
fn split(hundredths: i32) -> [i32; 3] {
    [hundredths / 6000, hundredths % 6000 / 100, hundredths % 100]
}

fn hundredths(time: f32) -> i32 {
    (r(time) * 100.0f32).to_i32()
}

/// 0x52dd90.
fn time_text(time: f32) -> String {
    let [m, s, h] = split(hundredths(time.abs()));
    let sign = if time < 0.0 { "-" } else { "" };
    format!("{sign}{m:02}:{s:02}.{h:02}")
}

/// 0x4f0de0: both times are cut to hundredths before they are subtracted.
fn difference_text(time: f32, target: f32) -> String {
    let [m, s, h] = split(hundredths(time) - hundredths(target));
    format!("+{m:02}:{s:02}.{h:02}")
}
