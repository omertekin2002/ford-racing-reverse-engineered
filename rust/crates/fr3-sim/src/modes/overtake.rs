//! OVERTAKE (`modes-special.md` 2). Owner: sim-modes-special.

use super::*;
use crate::overlay;
use crate::world::modes::Overtake as State;
use crate::world::overlay::StepDone;

/// The clock never shows more, s.
const MOST_TIME: f32 = 180.0;
/// Time without a further penalty after one, s. Overtakes do not count for the streak either.
const COOLDOWN: f32 = 2.0;
/// Time won by a streak, s.
const BONUS: f32 = 5.0;
/// A car that was overtaken fades for so long, and fades in again in front of the others, s.
const FADE: f32 = 1.0;
/// Streaks that win time: text and line of the announcer.
const STREAKS: [(i32, u16, u16); 6] = [
    (4, 0x31c, 0x41),
    (8, 0x31d, 0x43),
    (12, 0x31e, 0x45),
    (16, 0x31f, 0x47),
    (20, 0x320, 0x4a),
    (24, 0x586, 0x4b),
];

/// The rules.
pub struct Overtake;

impl Mode for Overtake {
    /// 0x4f2d10. The rivals stand in front of the player, each one place further away from the one before.
    fn init(&self, w: &mut World) {
        let [clock, start_spacing, recycle_distance, needed] = w.session.targets[..] else {
            panic!("OVERTAKE needs four tuning values");
        };
        let player = car_of_player(w, 0);
        w.modes.overtake = State {
            needed: r(needed).to_i32(),
            humans: w.flow.race.humans,
            cars: w.flow.race.cars,
            clock,
            start_spacing,
            recycle_distance,
            player,
            ..Field::zero()
        };
        take_out_ai(w);
        let mut ahead = 0.0;
        for (i, car) in w.car_order.clone().into_iter().enumerate() {
            if w.cars[car.i()].control == control::AI_INACTIVE
                && let Some(player) = player
            {
                // the boost of -0.5 that the original sets here is gone when the car is put on the road
                let gap = r(start_spacing) * w.line.inverse_length * Real::int(i as i32 + 1);
                ahead = (gap + ahead).s();
                put_in(w, player, w.drivers[car.i()].grid_index, ahead, false);
            }
            w.modes.overtake.by_position[i] = Some(car);
        }
    }

    /// 0x4f2ee0.
    fn tick(&self, w: &mut World) {
        let dt = w.clock.tick_dt;
        let s = &mut w.modes.overtake;
        if s.penalty_cooldown > 0.0 {
            s.penalty_cooldown = count_down(s.penalty_cooldown, dt, COOLDOWN);
        }
        for &car in &w.car_order {
            let place = usize::from(w.cars[car.i()].place);
            if let Some(entry) = place.checked_sub(1).and_then(|p| s.by_position.get_mut(p)) {
                *entry = Some(car);
            }
        }
        let place = s.player.map_or(i32::MAX, |p| w.cars[p.i()].place.into());
        if place < s.cars - s.recycling {
            count_passes(w, place);
            let s = &mut w.modes.overtake;
            if s.count == s.needed {
                s.winner = s.player;
                s.finished = 1;
                end(w);
            }
        }
        let s = &mut w.modes.overtake;
        s.clock = count_down(s.clock, dt, MOST_TIME);
        if s.clock == 0.0 {
            s.finished = 1;
            end(w);
        }
    }

    /// 0x4f3090: a car of a human touches any other.
    fn contact(&self, w: &mut World, _car: CarId, _other: CarId) {
        let s = &mut w.modes.overtake;
        s.streak = 0;
        if s.penalty_cooldown > 0.0 {
            return;
        }
        let (seconds, unit) = match w.session.level {
            1 => (1, 0x30e),
            2 => (3, 0x30f),
            _ => (5, 0x30f),
        };
        s.clock = (r(s.clock) - Real::int(seconds)).s();
        s.penalty_cooldown = COOLDOWN;
        // two humans start on the same spot; the original has no HUD yet at their first contact and crashes (0x531ec8)
        if w.flow.race_state != race_state::PRE_RACE {
            let text = vec![Word::Id(0x31b), Word::Raw(format!(" -{seconds} ")), Word::Id(unit)];
            overlay::banner(w, 0, text);
        }
        play(w, UiSound::Negative);
    }

    /// 0x4f3210, 0x4f35b0.
    fn result(&self, w: &mut World) {
        let s = w.modes.overtake.clone();
        set_winner(w, s.winner, s.humans);
        set_score(w, s.finished, s.needed, s.count, s.clock);
    }
}

/// 0x4f3220: the player at position `place` has more cars behind him than were counted.
///
/// Of several cars passed in one tick the original counts and fades the first one behind him again and again; so does this.
fn count_passes(w: &mut World, place: i32) {
    while place < w.modes.overtake.cars - w.modes.overtake.recycling {
        let s = &mut w.modes.overtake;
        let out = s.needed - s.cars < s.count;
        s.count += 1;
        s.recycling += 1;
        if let Some(car) = s.by_position[place as usize] {
            w.body_mut(car).may_collide = 0;
            let done = if out {
                w.cars[car.i()].finish = finish::OUT;
                FadeDone::OvertakeOut
            } else {
                FadeDone::OvertakeRecycle
            };
            faders::create(w, car, faders::kind::OUT, FADE, 1, [0.0, 1.0], done);
        }
        let s = &mut w.modes.overtake;
        if s.penalty_cooldown != 0.0 {
            continue;
        }
        s.streak += 1;
        if let Some(&(_, text, line)) = STREAKS.iter().find(|b| b.0 == s.streak) {
            s.clock = (r(s.clock) + BONUS).s();
            overlay::bonus(w, vec![Word::Id(text)], StepDone::OvertakeBonus);
            say(w, line);
        }
    }
    play(w, UiSound::Positive);
}

/// 0x4f3480, at the end of the fade of an overtaken car: it goes in front of the others again.
pub fn recycle(w: &mut World, car: CarId) {
    let s = &w.modes.overtake;
    let Some(leader) = s.by_position[0] else { return };
    let ahead = (r(w.line.inverse_length) * s.recycle_distance).s();
    let (u, laps, lateral) = in_front(w, leader, ahead);
    let speed = w.cars[leader.i()].speed;
    place_ahead(w, leader, car, laps, u, lateral, speed);
    faders::create(w, car, faders::kind::IN, FADE, 1, [0.0, 1.0], FadeDone::NetworkBack);
    w.body_mut(car).may_collide = 1;
    w.modes.overtake.recycling -= 1;
}

/// Lap fraction, total progress and lateral place `ahead` laps in front of a car, as [`put_in`] has them. The lap fraction is not brought below 1
/// before its whole part is taken away.
fn in_front(w: &World, anchor: CarId, ahead: f32) -> (f32, f32, f32) {
    let a = &w.cars[anchor.i()];
    let sum = r(a.u) + ahead;
    let mut u = sum.s();
    let whole = sum.to_i32();
    if whole > 0 {
        u = (r(u) - Real::int(whole)).s();
    }
    let laps = (r(a.progress) + ahead).s();
    let lateral = if r(ahead) < Real::new(-0.01) || ahead > 0.01 {
        0.0
    } else if offset_from_centre(w, anchor) >= 0.0 {
        -2.0
    } else {
        2.0
    };
    (wrap01(u), laps, lateral)
}

/// 0x4f0d20, the same when no more cars are needed: it is out.
pub fn out(w: &mut World, car: CarId) {
    core::set_active(w, BodyId::new(car.i()), false);
    stop_car(w, car);
    let c = &mut w.cars[car.i()];
    c.control = match c.control {
        control::PLAYER_ACTIVE | control::PLAYER_INACTIVE => control::PLAYER_INACTIVE,
        _ => control::AI_INACTIVE,
    };
    c.hidden = true;
}
