//! ELIMINATION (`modes-standard.md` 8). Owner: sim-modes.

use super::*;
use crate::overlay;
use crate::world::modes::Elimination as State;

/// Laps of the mode.
const LAPS: i32 = 3;
/// A car that is taken out fades for so long, s.
const FADE: f32 = 3.0;

/// The rules.
pub struct Elimination;

impl Mode for Elimination {
    /// 0x4f2710.
    fn init(&self, w: &mut World) {
        let humans = w.flow.race.humans;
        w.modes.elimination = State {
            laps: LAPS,
            humans,
            cars: w.flow.race.cars,
            players: cars_of_players(w, humans),
            by_place: w.car_order.clone(),
            ..Field::zero()
        };
    }

    /// 0x4f2850. The third last car still in makes the cut when it completes a lap; the lap numbers are not compared.
    fn lap(&self, w: &mut World, car: CarId) {
        last_three(w);
        let s = &w.modes.elimination;
        if s.third_last == Some(car) && s.cut == 0 {
            cut(w, car);
        }
        best_lap(w, car);
        let finished = next_lap(w, car, w.modes.elimination.laps);
        w.cars[car.i()].finish = finished;
        if finished != finish::FINISHED {
            return;
        }
        let player = player_of(w, car);
        let s = &mut w.modes.elimination;
        if let Some(p) = player {
            s.finished[p] = 1;
        }
        s.winner = s.winner.or(Some(car));
        ai::hand_over(w, car);
        if humans_done(w, &w.modes.elimination.players) {
            end(w);
        }
    }

    /// 0x4f2a70.
    fn end_tick(&self, w: &mut World) {
        w.modes.elimination.cut = 0;
    }

    /// 0x4f2a90.
    fn result(&self, w: &mut World) {
        let s = w.modes.elimination.clone();
        set_winner(w, s.winner, s.humans);
        for (p, car) in s.players.into_iter().enumerate() {
            if let Some(car) = car {
                set_result(w, p, s.finished[p], car);
            }
        }
        offer_records(w);
    }

    /// 0x4f2caa: every view asks for the list of names once. A car that is out has no HUD any more when its place is behind the cars that are left.
    fn hud_drawn(&self, w: &mut World, car: CarId, player: usize, _dt: f32) {
        let s = &mut w.modes.elimination;
        let [out_before, times, cars] = s.list;
        if i32::from(w.cars[car.i()].place) > s.cars - s.out || times == 0 {
            return;
        }
        s.list[1] -= 1;
        let shown = (cars - out_before).max(0) as usize;
        let names = names(&s.by_place[..shown.min(s.by_place.len())]);
        overlay::eliminated(w, player, &names, if shown < 3 { 1 } else { 2 });
    }
}

/// 0x4f2b00: the last three cars that are still in.
fn last_three(w: &mut World) {
    let by_place = by_place(w);
    let mut last = by_place
        .iter()
        .rev()
        .copied()
        .filter(|c| matches!(w.cars[c.i()].control, control::AI_ACTIVE | control::PLAYER_ACTIVE));
    let found = [last.next(), last.next(), last.next()];
    let s = &mut w.modes.elimination;
    // the original shifts each one it finds through the three places, so the first car is always "third last"
    [s.last, s.second_last, s.third_last] = match found {
        [z, Some(y), Some(x)] => [z, Some(y), Some(x)],
        [z, y, None] => [None, if y.is_some() { z } else { None }, y.or(z)],
        [_, None, Some(_)] => unreachable!("a car without the one before"),
    };
    s.by_place = by_place;
}

/// 0x4f2898: the last two cars are out.
fn cut(w: &mut World, car: CarId) {
    let s = &mut w.modes.elimination;
    s.list = [s.out, s.humans, s.cars];
    s.cut = 1;
    let losers = [s.second_last.take(), s.last.take()];
    for loser in losers.into_iter().flatten() {
        knock_out(w, loser);
    }
    let s = &mut w.modes.elimination;
    if s.cars - s.out == 1 {
        s.winner = Some(car);
        end(w);
    } else if s.taken_out[..s.humans.clamp(0, 2) as usize].contains(&0) {
        match s.out {
            2 => say(w, 0x51),
            4 => say(w, 0x50),
            _ => {}
        }
    } else {
        for player in 0..s.humans.max(0) as usize {
            overlay::banner(w, player, vec![Word::Id(0x229)]);
        }
        end(w);
    }
}

/// 0x4f2ba0.
fn knock_out(w: &mut World, car: CarId) {
    let player = player_of(w, car);
    take_out(w, car, FADE);
    let s = &mut w.modes.elimination;
    if let Some(p) = player {
        (s.finished[p], s.taken_out[p]) = (1, 1);
    }
    s.out += 1;
}
