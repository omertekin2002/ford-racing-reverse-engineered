//! RELAY (`modes-special.md` 5). Owner: sim-modes-special.

use super::*;
use crate::world::TriggerId;
use crate::world::modes::Relay as State;
use crate::{camera, overlay, track};

/// A partner is put on the road when the runner is so far from the line, m.
const TRIGGER: f32 = 75.0;
/// Driving in the slipstream of the partner for the change, s.
const DRAFT: f32 = 4.0;
/// The change happens by itself after this time, s.
const LIMIT: f32 = 30.0;
/// The same on [`SHORT_TRACK`].
const SHORT_LIMIT: f32 = 10.0;
const SHORT_TRACK: &str = "OVAL1F";
/// Laps that a team drives between two changes at least.
const APART: f32 = 0.5;
/// The partner waits so far behind the line, laps.
const PLACE: f32 = 0.01;
/// He brakes himself with a boost of this strength, and starts like a car with a super start.
const HELD_BACK: f32 = -0.5;
const SUPER_START: i32 = 4;
/// The runner fades for so long after the change, s.
const FADE: f32 = 0.25;

/// The rules.
pub struct Relay;

impl Mode for Relay {
    /// 0x4f4430.
    fn init(&self, w: &mut World) {
        let race = &w.flow.race;
        w.modes.relay = State {
            laps: race.cars / 2,
            humans: race.humans,
            cars: race.cars,
            track_length: w.line.length,
            change_limit: if race.track == SHORT_TRACK { SHORT_LIMIT } else { LIMIT },
            trigger_u: (1.0 - r(w.line.inverse_length) * TRIGGER).s(),
            draft_left: [DRAFT; 2],
            ..Field::zero()
        };
        let active = |c: &&CarId| {
            let control = w.cars[c.i()].control;
            matches!(control, control::PLAYER_ACTIVE | control::AI_ACTIVE)
        };
        let runners = w.car_order.iter().filter(active);
        // The original writes all of them from `runner` on. Two teams have two; in a race file without waiting cars the third and fourth become partners.
        let relay = &mut w.modes.relay;
        for (to, &car) in relay.runner.iter_mut().chain(&mut relay.partner).zip(runners) {
            *to = Some(car);
        }
        // 0x4f49b0
        for car in w.car_order.clone() {
            if matches!(w.cars[car.i()].control, control::PLAYER_INACTIVE | control::AI_INACTIVE) {
                take_out(w, car, 0.0);
            }
        }
        let u = w.modes.relay.trigger_u;
        track::triggers::create(w, track::triggers::kind::RELAY_PARTNER_START, u, 0.0, 0.0, None);
    }

    /// 0x4f45a0.
    fn tick(&self, w: &mut World) {
        let dt = w.clock.tick_dt;
        for slot in 0..2 {
            let s = &mut w.modes.relay;
            if s.change_open[slot] != 0 {
                s.change_left[slot] = count_down(s.change_left[slot], dt, f32::MAX);
                if s.change_left[slot] == 0.0 {
                    if let Some(player) = driven_by_human(w, slot) {
                        overlay::banner(w, player, vec![Word::Id(0x317)]);
                        say(w, 0x6b);
                    }
                    change(w, slot);
                }
            }
            let Some(runner) = w.modes.relay.runner[slot] else {
                continue;
            };
            if w.modes.relay.drafted[slot] != 0 {
                slipstream(w, runner);
                let s = &mut w.modes.relay;
                s.draft_left[slot] = (r(s.draft_left[slot]) - dt).s();
                if s.draft_left[slot] <= 0.0 {
                    if driven_by_human(w, slot).is_some() {
                        say(w, 0x6d);
                    }
                    change(w, slot);
                }
            } else if let Some(player) = player_of(w, runner) {
                w.effects.streak_views[player].on = 0;
            }
            w.modes.relay.drafted[slot] = 0;
        }
    }

    /// 0x4f4850. Without a human car left on the way the race is over; the other team finishing does not end it.
    fn lap(&self, w: &mut World, car: CarId) {
        if w.cars[car.i()].finish != finish::RACING {
            return;
        }
        best_lap(w, car);
        let finished = next_lap(w, car, w.modes.relay.laps);
        w.cars[car.i()].finish = finished;
        if finished == finish::FINISHED {
            ai::hand_over(w, car);
            let player = player_of(w, car);
            let s = &mut w.modes.relay;
            if let Some(p) = player {
                s.finished[p] = 1;
            }
            s.winner = s.winner.or(Some(car));
        }
        let s = &w.modes.relay;
        let on_the_way = |c: &CarId| {
            let c = &w.cars[c.i()];
            (s.humans > 1 || c.control == control::PLAYER_ACTIVE) && matches!(c.finish, finish::GRID | finish::RACING)
        };
        if s.winner.is_some() && !s.runner.iter().flatten().any(on_the_way) {
            end(w);
        }
    }

    /// 0x4f4710: a runner comes to the line.
    fn trigger(&self, w: &mut World, car: CarId, _trigger: TriggerId) {
        let Some(slot) = w.modes.relay.runner.iter().position(|&c| c == Some(car)) else {
            return;
        };
        let progress = w.cars[car.i()].progress;
        if r(w.modes.relay.last_change[slot]) + APART > progress {
            return;
        }
        let partner = place_partner(w, car);
        w.modes.relay.partner[slot] = partner;
        if let Some(partner) = partner {
            w.models[partner.i()].boost = HELD_BACK;
            let s = &mut w.modes.relay;
            s.change_open[slot] = 1;
            s.change_left[slot] = s.change_limit;
            if w.cars[car.i()].lap != 3
                && let Some(player) = driven_by_human(w, slot)
            {
                overlay::banner(w, player, vec![Word::Id(0x318)]);
                say(w, 0x6c);
            }
        }
        w.modes.relay.last_change[slot] = progress;
    }

    /// 0x4f4810: a runner drives in the slipstream of his partner.
    fn draft(&self, w: &mut World, car: CarId, target: CarId, _strength: f32) {
        let s = &mut w.modes.relay;
        let pair = |&slot: &usize| s.runner[slot] == Some(car) && s.partner[slot] == Some(target);
        if let Some(slot) = (0..2).filter(pair).find(|&slot| s.change_open[slot] != 0) {
            s.drafted[slot] = 1;
        }
    }

    /// 0x4f4980, 0x4f5160.
    fn result(&self, w: &mut World) {
        drafting::slipstream_off(w);
        let s = w.modes.relay.clone();
        set_winner(w, s.winner, s.humans);
        for car in s.runner.into_iter().flatten() {
            if let Some(player) = player_of(w, car) {
                set_result(w, player, s.finished[player], car);
            }
        }
    }
}

/// The player whose car runs for a team, `None` for the AI, and after his finish.
fn driven_by_human(w: &World, slot: usize) -> Option<usize> {
    let car = w.modes.relay.runner[slot]?;
    let human = w.cars[car.i()].control == control::PLAYER_ACTIVE;
    human.then(|| player_of(w, car)).flatten()
}

/// 0x4f50e0: the side of a team, m right of the centre.
fn lane(w: &World, car: CarId) -> f32 {
    if w.cars[car.i()].team % 2 == 0 { -2.0 } else { 2.0 }
}

/// 0x4f4a20 with 0x4f4b80: the next car of the runner's team stands behind the line. It is a ghost until the change and has no position.
fn place_partner(w: &mut World, runner: CarId) -> Option<CarId> {
    let c = &w.cars[runner.i()];
    let waiting = match c.control {
        control::PLAYER_ACTIVE => control::PLAYER_INACTIVE,
        control::AI_ACTIVE => control::AI_INACTIVE,
        other => other,
    };
    let (team, lap) = (c.team, c.lap);
    let partner = w.car_order.iter().copied().find(|p| {
        let p = &w.cars[p.i()];
        p.control == waiting && p.team == team
    })?;
    let laps = (Real::int(lap.into()) + PLACE).s();
    w.cars[partner.i()].lap = lap.wrapping_add(1);
    place_ahead(w, runner, partner, laps, wrap01(laps), lane(w, runner), 0.0);
    drivetrain::set_super_start(w, partner, SUPER_START);
    w.body_mut(partner).may_collide = 0;
    activate_up_to(w, partner, true, 0.5);
    w.cars[partner.i()].finish = finish::OUT;
    Some(partner)
}

/// 0x4f4d90: the partner of a team runs on, driven by whoever drove the runner.
fn change(w: &mut World, slot: usize) {
    let s = &mut w.modes.relay;
    let (Some(runner), Some(partner)) = (s.runner[slot], s.partner[slot]) else {
        return;
    };
    s.draft_left[slot] = DRAFT;
    let driver = w.drivers[runner.i()].player;
    let driven = w.cars[runner.i()].control;
    take_out(w, runner, FADE);
    if let Some(off) = player_of(w, runner).and_then(|p| w.session.feedback_off.get_mut(p)) {
        *off = true;
    }
    w.cars[runner.i()].control = control::NONE;
    w.drivers[runner.i()].player = -1;
    if driven == control::PLAYER_ACTIVE {
        continue_as(w, slot, runner, partner, driver);
    }
    let c = &mut w.cars[partner.i()];
    c.finish = finish::RACING;
    c.control = driven;
    faders::create(w, partner, faders::kind::IN, 2.0, 1, [0.5, 1.0], FadeDone::None);
    w.body_mut(partner).may_collide = 1;
    w.models[partner.i()].boost = 0.0;
    ai::release_controls(w, partner);
    let s = &mut w.modes.relay;
    s.change_open[slot] = 0;
    s.change_left[slot] = 0.0;
    s.runner[slot] = Some(partner);
    s.partner[slot] = None;
}

/// The part of [`change`] for a human: his camera, his lap clock.
fn continue_as(w: &mut World, slot: usize, runner: CarId, partner: CarId, driver: i32) {
    w.models[partner.i()].power = 1.0;
    w.drivers[partner.i()].player = driver;
    if let Ok(player) = usize::try_from(driver) {
        w.session.players[player] = Some(partner);
        if w.directors.iter().any(|d| d.player == driver) {
            let moving = w.modes.relay.change_left[slot] > 0.0;
            camera::change_subject(w, player, partner, moving);
        }
    }
    let [old, new] = w
        .cars
        .get_disjoint_mut([runner.i(), partner.i()])
        .expect("two different cars");
    new.behaviour = 0;
    new.lap_time = old.lap_time;
    new.best_lap = old.best_lap;
    new.last_lap = old.last_lap;
    w.modes.relay.last_change[slot] = old.progress;
}
