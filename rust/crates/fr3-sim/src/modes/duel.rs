//! DUEL, shown as GAUNTLET (`modes-standard.md` 9). Owner: sim-modes.

use super::*;
use crate::overlay;
use crate::world::modes::Duel as State;

/// Stages: 1, 2 and 3 opponents.
const STAGES: i32 = 3;
/// Beaten opponents fade for so long, s.
const FADE: f32 = 2.0;
/// The first opponent starts this far in front of the player, m.
const FIRST: f32 = 20.0;
/// The nearest opponent of a new stage, and the distance to the next one, m.
const NEAREST: f32 = 100.0;
const SPACING: f32 = 25.0;

/// The rules.
pub struct Duel;

impl Mode for Duel {
    /// 0x4f2270.
    fn init(&self, w: &mut World) {
        let player = car_of_player(w, 0);
        w.modes.duel = State {
            stage: 1,
            cars: w.car_order.len() as i32,
            track_length: w.line.length,
            humans: w.flow.race.humans,
            player,
            ..Field::zero()
        };
        // 0x4f1200
        for car in w.car_order.clone() {
            if w.cars[car.i()].control == control::AI_ACTIVE {
                take_out(w, car, 0.0);
            }
        }
        let s = &mut w.modes.duel;
        for (i, &car) in w.car_order.iter().enumerate() {
            if w.cars[car.i()].control == control::AI_INACTIVE {
                s.ids[s.opponents as usize] = w.drivers[car.i()].grid_index;
                s.opponents += 1;
            }
            s.listed[i] = Some(car);
        }
        if let Some(player) = player {
            let ahead = (r(w.line.inverse_length) * FIRST).s();
            w.modes.duel.rivals[0] = put_in(w, player, w.modes.duel.ids[0], ahead, false);
        }
    }

    /// 0x4f23c0. Only a car in first place counts, by the places of the last tick.
    fn lap(&self, w: &mut World, car: CarId) {
        if w.cars[car.i()].place != 1 {
            return;
        }
        if w.modes.duel.player != Some(car) {
            overlay::banner(w, 0, vec![Word::Id(0x229)]);
            w.modes.duel.finished = 1;
            end(w);
            return;
        }
        let stage = w.modes.duel.stage;
        for i in 0..stage as usize {
            if let Some(rival) = w.modes.duel.rivals[i] {
                take_out(w, rival, FADE);
            }
            w.modes.duel.beaten += 1;
        }
        let sorted = by_place(w);
        for (to, &car) in w.modes.duel.listed.iter_mut().zip(&sorted) {
            *to = Some(car);
        }
        overlay::beaten(w, &names(&sorted[..(stage as usize + 1).min(sorted.len())]));
        next_stage(w, car);
        let c = &mut w.cars[car.i()];
        c.best_lap = better(c.best_lap, c.lap_time);
        let s = &mut w.modes.duel;
        if s.stage > STAGES {
            s.winner = s.player;
            s.finished = 1;
            end(w);
        } else {
            let laps = s.cars - s.humans;
            next_lap(w, car, laps);
        }
    }

    /// 0x4f25b0.
    fn result(&self, w: &mut World) {
        let s = w.modes.duel.clone();
        set_winner(w, s.winner, s.humans);
        let Some(player) = s.player else { return };
        let place = i32::from(w.cars[player.i()].place);
        let behind = if place > 1 { s.stage + 1 - place } else { 0 };
        w.flow.results.gates_passed = behind + s.beaten;
        set_result(w, 0, s.finished, player);
        offer_records(w);
    }

    /// 0x4f26b5: the names of the new opponents, when the list of the beaten ones is over.
    fn hud_drawn(&self, w: &mut World, _car: CarId, player: usize, _dt: f32) {
        let s = &mut w.modes.duel;
        if std::mem::take(&mut s.list_requested) == 0 {
            return;
        }
        let rivals: Vec<CarId> = s.rivals.iter().take(s.stage as usize).flatten().copied().collect();
        let names = names(&rivals);
        overlay::new_opponents(w, player, &names);
    }
}

/// 0x4f2455: one opponent more, in the order of the ids. After the last stage too, when the race ends in the same tick.
fn next_stage(w: &mut World, player: CarId) {
    let mut metres = NEAREST;
    w.modes.duel.stage += 1;
    for i in 0..w.modes.duel.stage as usize {
        let s = &mut w.modes.duel;
        s.cursor += 1;
        if s.cursor >= s.opponents {
            s.cursor = 0;
        }
        let id = s.ids[s.cursor as usize];
        let ahead = (r(metres) / w.line.length).s();
        w.modes.duel.rivals[i] = put_in(w, player, id, ahead, true);
        metres = (r(metres) + SPACING).s();
    }
}
