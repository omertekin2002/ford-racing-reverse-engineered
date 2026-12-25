//! DRAFTING (`modes-special.md` 3) and the speed streaks of a slipstream (1.5). Owner: sim-modes-special.

use super::*;
use crate::overlay;
use crate::world::modes::{Distance, Drafting as State};

/// The target drives so far in front of the player when it comes in, m.
const AHEAD: f32 = 150.0;
/// Length of the bar, s.
const FULL: f32 = 4.0;
/// Clock when the table has none, s.
const DEFAULT_TIME: f32 = 90.0;
/// A target that is caught fades for so long, s.
const FADE: f32 = 0.25;
/// Least strength of a slipstream that empties the bar.
const LEAST: f32 = 0.25;
/// Greatest distance of the target, laps.
const NEAR: f32 = 0.1;
/// Greatest number of opponents after whose catch time is won and announced.
const ANNOUNCED: i32 = 4;

/// The rules.
pub struct Drafting;

impl Mode for Drafting {
    /// 0x4f1970. One opponent at a time is on the track.
    ///
    /// With two humans and rivals the car with participant id 1, the first target, is player 1's own: he becomes a car of the AI (`multiplayer.md` 5.3).
    fn init(&self, w: &mut World) {
        let time = w.session.targets[0];
        let race = &w.flow.race;
        let player = car_of_player(w, 0);
        w.modes.drafting = State {
            humans: race.humans,
            opponents: race.cars - race.humans,
            cars: race.cars,
            target_id: 1,
            extension: match w.session.level {
                1 => 35.0,
                2 => 30.0,
                _ => 25.0,
            },
            clock: if time > 0.0 { time } else { DEFAULT_TIME },
            track_length: w.line.length,
            bar: FULL,
            player,
            ..Field::zero()
        };
        take_out_ai(w);
        next_target(w, false);
    }

    /// 0x4f1b30.
    fn tick(&self, w: &mut World) {
        let dt = w.clock.tick_dt;
        let s = &mut w.modes.drafting;
        s.time_used = (r(s.time_used) + dt).s();
        s.pause = count_down(s.pause, dt, 1.0);
        s.contact_cooldown = count_down(s.contact_cooldown, dt, 1.0);
        s.clock = count_down(s.clock, dt, 100_000.0);
        let player = s.player;
        if s.clock <= 0.0 {
            s.finished = 1;
            out_of_time(w);
        }
        if let Some(player) = player {
            slipstream(w, player);
        }
    }

    /// 0x4f1cf0: the player touches his target.
    fn contact(&self, w: &mut World, car: CarId, other: CarId) {
        let s = &mut w.modes.drafting;
        let pair = [s.player, s.target];
        if s.contact_cooldown != 0.0 || (pair != [Some(car), Some(other)] && pair != [Some(other), Some(car)]) {
            return;
        }
        s.contact_cooldown = 1.0;
        s.bar = clamp((r(s.bar) + 1.0).s(), 0.0, FULL);
        play(w, UiSound::Negative);
    }

    /// 0x4f1da0. The first event after a pause, of any car, only starts the draft.
    fn draft(&self, w: &mut World, car: CarId, target: CarId, strength: f32) {
        let s = &mut w.modes.drafting;
        if s.finished != 0 {
            return;
        }
        if s.pause != 0.0 {
            s.drafting = 0;
            return;
        }
        if s.player != Some(car) || s.target != Some(target) {
            return;
        }
        let apart = (r(w.cars[car.i()].progress) - w.cars[target.i()].progress).abs();
        if apart < NEAR && s.drafting != 0 && strength >= LEAST {
            s.bar = (r(s.bar) - w.clock.tick_dt).s();
            if s.bar <= 0.0 {
                caught(w, target);
            }
        }
        w.modes.drafting.drafting = 1;
    }

    /// 0x4f1ef0, 0x4f2160.
    fn result(&self, w: &mut World) {
        slipstream_off(w);
        let s = w.modes.drafting.clone();
        set_winner(w, s.winner, s.humans);
        set_score(w, s.finished, s.cars - 1, s.caught, s.clock);
    }

    /// 0x4f21e2: the line with the distance to the target, once per second. The HUD draws what [`distance`] says.
    fn hud_drawn(&self, w: &mut World, _car: CarId, _player: usize, dt: f32) {
        let (shown, renewed) = (distance(w), writes_distance(w));
        let s = &mut w.modes.drafting;
        if renewed {
            s.distance_timer = 1.0;
        }
        s.shown = shown;
        s.distance_timer = (r(s.distance_timer) - dt).s();
    }
}

/// 0x4f21e2: the distance line is written anew in the picture that is drawn now.
pub fn writes_distance(w: &World) -> bool {
    let s = &w.modes.drafting;
    s.distance_timer <= 0.0 && s.player.is_some() && s.target.is_some()
}

/// 0x4f0f10: what the distance line shows in the picture that is drawn now. `None` before the first target.
pub fn distance(w: &World) -> Option<Distance> {
    let s = &w.modes.drafting;
    let (Some(player), Some(target)) = (s.player, s.target) else {
        return s.shown;
    };
    if s.distance_timer > 0.0 {
        return s.shown;
    }
    let (p, t) = (&w.cars[player.i()], &w.cars[target.i()]);
    let apart = (r(t.progress) - p.progress).s();
    let length = |c: &crate::world::Car| dimensions(w, c).z;
    let between = (r(apart.abs()) * s.track_length).s();
    let metres = (r(between) - (r(length(p)) + length(t)) * 0.5f32).s();
    let metres = if metres < 0.0 { 0.0 } else { metres };
    Some(Distance {
        behind: apart < 0.0,
        metres,
        feet: (r(metres) * 3.280_84_f32).s(),
    })
}

/// Width, height and length in the body record of a car.
pub(super) fn dimensions(w: &World, c: &crate::world::Car) -> fr3_base::Vec3 {
    let body = c.record.and_then(|id| w.db.cars[id.i()].body);
    body.map(|id| w.db.bodies[id.i()].dimensions).unwrap_or_default()
}

/// Puts the car with the participant id `target_id` in front of the player.
fn next_target(w: &mut World, fade: bool) {
    let ahead = (r(AHEAD) / w.line.length).s();
    let s = &w.modes.drafting;
    let target = s
        .player
        .and_then(|player| put_in(w, player, w.modes.drafting.target_id, ahead, fade));
    w.modes.drafting.target = target;
}

/// The rest of 0x4f1da0 and 0x4f1f20: the bar is empty.
fn caught(w: &mut World, target: CarId) {
    take_out(w, target, FADE);
    let s = &mut w.modes.drafting;
    s.time_used = 0.0;
    s.caught += 1;
    s.target_id += 1;
    next_target(w, true);
    let s = &mut w.modes.drafting;
    s.pause = 1.0;
    let caught = s.caught;
    if s.target.is_none() {
        s.finished = 1;
        s.winner = s.player;
        end(w);
    } else {
        s.bar = FULL;
        s.clock = (r(s.extension) + s.clock).s();
        let seconds = format!("+{} ", r(s.extension).to_i32());
        overlay::banner2(w, 0, vec![Word::Id(0x312)], vec![Word::Raw(seconds), Word::Id(0x30f)]);
        say(w, 0x5d);
    }
    if (1..=ANNOUNCED).contains(&caught) {
        say(w, 0x5d);
    }
    play(w, UiSound::Positive);
}

/// 0x4f2000: speed streaks in the view of a human who drives in a slipstream, by its strength and his speed. A replay does not change them.
pub fn slipstream(w: &mut World, car: CarId) {
    if w.clock.replay_mode == crate::replay::mode::PLAYING || w.cars[car.i()].control != control::PLAYER_ACTIVE {
        return;
    }
    let Some(player) = player_of(w, car) else { return };
    let m = &w.models[car.i()];
    let speed = (r(m.axle_speed) * 0.05f32).s();
    let strength = ((r(m.slipstream) + -0.25f32) * 1.333_333_4_f32).s();
    let strength = (r(strength) * clamp(speed, 0.0, 1.0)).s();
    let view = &mut w.effects.streak_views[player];
    view.on = i32::from(strength > 0.0);
    view.colour = u32::MAX;
    if view.on != 0 {
        view.strength = clamp(strength, 0.1, 1.0);
    }
}

/// 0x51a490 with 0, for both players.
pub(super) fn slipstream_off(w: &mut World) {
    for view in &mut w.effects.streak_views {
        view.on = 0;
    }
}
