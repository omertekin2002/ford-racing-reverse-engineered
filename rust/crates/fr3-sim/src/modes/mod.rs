//! The gameplay event machine, shared helpers and the modes (`modes-standard.md`, `modes-special.md`).
//!
//! Owner of this file and of racing, elimination, duel, time_attack: sim-modes. Owner of overtake, drafting, raceline,
//! relay, skills, seconds_out and tokens: sim-modes-special.

pub mod drafting;
pub mod duel;
pub mod elimination;
pub mod flying;
pub mod overtake;
pub mod raceline;
pub mod racing;
pub mod relay;
pub mod seconds_out;
pub mod skills;
pub mod time_attack;
pub mod tokens;

use crate::replay::request;
use crate::track::line;
use crate::track::progress::offset_from_centre;
use crate::world::camera::group;
use crate::world::car::{CarTick, control, finish};
use crate::world::modes::{BoostKeys, BoostRules, mode};
use crate::world::overlay::{Word, Words};
use crate::world::race::{FadeDone, MAX_EVENTS, Results, event, race_state};
use crate::world::{BodyId, CarId, Event, PropId, RecordOffer, Subject, World};
use crate::{ai, core, create, drivetrain, faders, multiplayer, session};
use fr3_api::sound::{SoundEvent, Speech, UiSound};
use fr3_base::mem::Field;
use fr3_base::num::{clamp, wrap01};
use fr3_base::{Real, r};

pub use drafting::slipstream;

/// The callbacks of a mode (gameplay data +0x33c .. +0x364). A mode implements what it uses.
pub trait Mode {
    /// Puts the cars in place and fills the state block (0x4efee0).
    fn init(&self, w: &mut World);
    /// Event 5, before the race ends: fills `flow.results`. +0x33c.
    fn result(&self, w: &mut World);
    /// Event 7. +0x340.
    fn tick(&self, _w: &mut World) {}
    /// After all events of a tick. +0x344.
    fn end_tick(&self, _w: &mut World) {}
    /// Event 8. +0x348.
    fn lap(&self, _w: &mut World, _car: CarId) {}
    /// Event 13. +0x350.
    fn trigger(&self, _w: &mut World, _car: CarId, _trigger: crate::world::TriggerId) {}
    /// Event 9. +0x354.
    fn contact(&self, _w: &mut World, _car: CarId, _other: CarId) {}
    /// Event 10. +0x358.
    fn bonus(&self, _w: &mut World, _car: CarId, _bonus: crate::world::BonusId) {}
    /// Event 12. +0x35c.
    fn draft(&self, _w: &mut World, _car: CarId, _target: CarId, _strength: f32) {}
    /// Event 11: the speed of the hit. +0x364.
    fn prop(&self, _w: &mut World, _car: CarId, _prop: PropId, _speed: f32) {}
    /// What the mode's HUD function changes while it draws the view of `player` ([`hud_drawn`]). 0x8fa760.
    fn hud_drawn(&self, _w: &mut World, _car: CarId, _player: usize, _dt: f32) {}
    /// The function that a car runs once per substep while its boost burns ([`crate::world::Car::tick`], +0xcc). Called by the car update.
    fn car_tick(&self, _w: &mut World, _car: CarId) {}
    /// Boost newly pressed, still held, not held (0x497210, 0x497250, 0x497230). Runs in the pedal step.
    fn boost_pressed(&self, _w: &mut World, _car: CarId) {}
    /// See [`Mode::boost_pressed`].
    fn boost_held(&self, _w: &mut World, _car: CarId) {}
    /// See [`Mode::boost_pressed`].
    fn boost_released(&self, _w: &mut World, _car: CarId) {}
}

/// The rules of a race: those of its mode number, or of a network race (0x4efee0).
fn rules_of(w: &World) -> &'static dyn Mode {
    if w.flow.flow == multiplayer::NETWORK && w.mode() == mode::RACING {
        &multiplayer::race::Network
    } else {
        rules(w.mode())
    }
}

/// The rules of a mode number.
pub fn rules(id: i32) -> &'static dyn Mode {
    match id {
        mode::RACING | mode::RACING_BOOST => &racing::Racing,
        mode::ELIMINATION => &elimination::Elimination,
        mode::OVERTAKE => &overtake::Overtake,
        mode::DUEL => &duel::Duel,
        mode::DRAFTING => &drafting::Drafting,
        mode::RACELINE => &raceline::Raceline,
        mode::RELAY => &relay::Relay,
        mode::DRIVING_SKILLS => &skills::Skills,
        mode::SECONDS_OUT => &seconds_out::SecondsOut,
        mode::TIMEATTACK => &time_attack::TimeAttack,
        _ => panic!("no game mode {id}"),
    }
}

/// The rules are at work. The result callback of every mode ends with 0x4f04c0, which removes all callbacks; from then on laps and ticks change nothing
/// in the mode's block. (The burn of a boost is not one of them: it goes on.)
fn at_work(w: &World) -> bool {
    !w.session.rules_gone && w.flow.race_state != race_state::OVER
}

/// 0x4f01a0: the mode's result callback, once. Returns whether there was one.
pub fn write_results(w: &mut World) -> bool {
    let there = at_work(w);
    if there {
        rules_of(w).result(w);
        w.session.rules_gone = true;
    }
    there
}

/// 0x4efee0, when the race is made: the mode puts its cars in place, and the queue is emptied.
pub fn init(w: &mut World) {
    w.modes = Field::zero();
    w.boost_keys = BoostKeys::of_mode(w.mode());
    w.session.rules_gone = false;
    rules_of(w).init(w);
    w.events.clear();
}

/// What the modes leave behind for the next race, `old` being the world of the race before. The result callbacks of RACING_BOOST and RACELINE take the functions of
/// the boost buttons away, so there is something left only of a race that ended without results: a network race that was abandoned. After such a race of RACELINE
/// the button burns what was left of its charge, and in RACING_BOOST it ends the burn that it has just begun. After one of RACING_BOOST the button says in all other
/// modes that there is no boost.
pub fn carry_on(w: &mut World, old: &World) {
    let kept = |new, old| if new == BoostRules::None { old } else { new };
    let (new, before) = (&mut w.boost_keys, old.boost_keys);
    new.pressed = kept(new.pressed, before.pressed);
    new.held = kept(new.held, before.held);
    new.released = kept(new.released, before.released);
    if w.boost_keys.held == BoostRules::Raceline && w.mode() != mode::RACELINE {
        let (new, old) = (&mut w.modes.raceline, &old.modes.raceline);
        (new.charging, new.charge, new.bar_state) = (old.charging, old.charge, old.bar_state);
    }
}

/// The function of a boost button (0x497210, 0x497250, 0x497230), if it has one.
pub fn boost_rules(rules: BoostRules) -> Option<&'static dyn Mode> {
    match rules {
        BoostRules::None => None,
        BoostRules::Racing => Some(&racing::Racing),
        BoostRules::Raceline => Some(&raceline::Raceline),
    }
}

/// 0x4dfe50: the function that a car runs in each update as long as its boost burns (+0xcc).
pub fn car_tick(w: &mut World, car: CarId) {
    match w.cars[car.i()].tick {
        CarTick::None => {}
        CarTick::BoostBurn => racing::Racing.car_tick(w, car),
        CarTick::RacelineBoost => raceline::Raceline.car_tick(w, car),
    }
}

/// 0x4ee650 -> 0x4f0040: appends an event. A full queue loses it.
pub fn send(w: &mut World, kind: i32, a: Subject, b: Subject, value: f32) {
    if w.events.len() < MAX_EVENTS {
        w.events.push(Event { kind, a, b, value });
    }
}

/// 0x4f1940: queues the tick event, sorts by type, dispatches, clears, runs `end_tick`. Events that a rule sends while the queue is dispatched still run
/// in the same tick, behind all others.
pub fn update(w: &mut World) {
    send(w, event::TICK, Subject::None, Subject::None, 0.0);
    sort(&mut w.events);
    if w.flow.race_state == race_state::PRE_RACE {
        drop_early(&mut w.events);
        sort(&mut w.events);
    }
    let mut i = 0;
    while let Some(&event) = w.events.get(i) {
        i += 1;
        if at_work(w) {
            dispatch(w, event);
        } else if event.kind == event::END_RACE {
            w.events.clear();
        }
    }
    w.events.clear();
    if at_work(w) {
        rules_of(w).end_tick(w);
    }
}

/// 0x4f00b0: by type, descending; equal ones stay in order.
fn sort(events: &mut [Event]) {
    events.sort_by_key(|e| std::cmp::Reverse(e.kind));
}

/// 0x4f0202: before GO no event of a type above 6 shall run. The original counts the N first ones but clears 4 N bytes, not N events: one event loses its
/// type, of more only the first quarter.
fn drop_early(events: &mut [Event]) {
    let early = events.iter().take_while(|e| e.kind > 6).count();
    for word in 0..early {
        let e = &mut events[word / 4];
        match word % 4 {
            0 => e.kind = 0,
            1 => e.a = Subject::None,
            2 => e.b = Subject::None,
            _ => e.value = 0.0,
        }
    }
}

/// 0x4f0243.
fn dispatch(w: &mut World, e: Event) {
    let mode = rules_of(w);
    match (e.kind, e.a, e.b) {
        (event::END_RACE, ..) => {
            w.flow.results = Results {
                winner: -1,
                ..Field::zero()
            };
            write_results(w);
            session::end_race(w);
            w.events.clear();
        }
        (event::TICK, ..) => mode.tick(w),
        (event::LAP, Subject::Car(car), _) => mode.lap(w, car),
        (event::TRIGGER, Subject::Car(car), Subject::Trigger(trigger)) => mode.trigger(w, car, trigger),
        (event::CONTACT, Subject::Car(car), Subject::Car(other)) => mode.contact(w, car, other),
        (event::BONUS, Subject::Car(car), Subject::Bonus(bonus)) => mode.bonus(w, car, bonus),
        (event::DRAFT, Subject::Car(car), Subject::Car(target)) => mode.draft(w, car, target, e.value),
        (event::PROP, Subject::Car(car), Subject::Prop(prop)) => mode.prop(w, car, prop, e.value),
        _ => {}
    }
}

/// What the mode's HUD callback (0x8fa760, called by 0x52bcd0) changes in the state while it draws. Once per drawn frame **after** the HUD was drawn, with
/// the game time since the last drawn frame: `clock.tick_dt` of each tick since then, 0 for a picture between two ticks. Then [`crate::overlay::drawn`].
///
/// The HUD of a view is drawn when its camera is a driving camera and no replay or demo runs.
pub fn hud_drawn(w: &mut World, dt: f32) {
    if w.clock.replay_mode == crate::replay::mode::PLAYING || w.clock.attract_demo != 0 {
        return;
    }
    // the session's list of directors begins with the one made last
    for i in (0..w.directors.len()).rev() {
        let d = &w.directors[i];
        let group = d.active.map(|c| w.cameras[c.i()].group);
        let (Some(car), Ok(player)) = (d.subject, usize::try_from(d.player)) else {
            continue;
        };
        if matches!(group, Some(group::BONNET | group::CHASE_HIGH | group::CHASE_LOW)) {
            view_drawn(w, car, player, dt);
        }
    }
}

/// [`hud_drawn`] for the view of one player: he looks at `car`.
pub fn view_drawn(w: &mut World, car: CarId, player: usize, dt: f32) {
    if at_work(w) {
        rules_of(w).hud_drawn(w, car, player, dt);
    }
}

/// The mode still has its callbacks, that of the HUD too: its panels are drawn until its results are written.
pub fn has_panels(w: &World) -> bool {
    at_work(w)
}

/// The player who drives a car: 0 or 1 ([`crate::world::Driver::player`]).
pub fn player_of(w: &World, car: CarId) -> Option<usize> {
    let player = w.drivers[car.i()].player;
    (0..2).contains(&player).then_some(player as usize)
}

/// 0x4f1090: counts a lap. Returns 1 when the car has finished, else its `finish`.
pub fn next_lap(w: &mut World, car: CarId, laps: i32) -> i32 {
    let c = &mut w.cars[car.i()];
    let lap = i32::from(c.lap) + 1;
    c.lap = lap as u8;
    c.last_lap = c.lap_time;
    c.lap_time = 0.0;
    if lap > laps { finish::FINISHED } else { c.finish }
}

/// 0x4f16a0: keeps the best lap of a human.
pub fn best_lap(w: &mut World, car: CarId) {
    if player_of(w, car).is_some() {
        let c = &mut w.cars[car.i()];
        c.best_lap = better(c.best_lap, c.lap_time);
    }
}

/// 0x4f0ac0: the shorter of two times; 0 = no best yet.
fn better(best: f32, time: f32) -> f32 {
    if best == 0.0 || time < best { time } else { best }
}

/// Every human has finished or is out. True without humans.
fn humans_done(w: &World, players: &[Option<CarId>; 2]) -> bool {
    let done = |c: &CarId| !matches!(w.cars[c.i()].finish, finish::GRID | finish::RACING);
    players.iter().flatten().all(done)
}

/// Event 5 (0x4f0530).
pub fn end(w: &mut World) {
    send(w, event::END_RACE, Subject::None, Subject::None, 0.0);
}

/// 0x51d600 without force: a line of the announcer; silent in split screen and in replays.
pub fn say(w: &mut World, line: u16) {
    w.output.sounds.push(SoundEvent::Speech {
        line: Speech(line),
        in_race: true,
        force: false,
    });
}

/// 0x51ce20.
pub fn play(w: &mut World, sound: UiSound) {
    w.output.sounds.push(SoundEvent::UiInRace(sound));
}

/// 0x512860: takes speed, wheel speeds and controls away from a car that is taken out.
pub fn stop_car(w: &mut World, car: CarId) {
    w.models[car.i()].axle_speed = 0.0;
    let body = w.body_mut(car);
    body.state.velocity = Default::default();
    for point in &mut body.points[..4] {
        if let Some(wheel) = &mut point.wheel {
            wheel.rpm = 0.0;
        }
        point.grounded = 1;
    }
    ai::release_controls(w, car);
}

/// 0x4f0c00: takes a car out of the race, fading over `fade` seconds; up to 0.1 it is gone at once.
pub fn take_out(w: &mut World, car: CarId, fade: f32) {
    core::set_active(w, BodyId::new(car.i()), false);
    stop_car(w, car);
    let c = &mut w.cars[car.i()];
    c.control = match c.control {
        control::AI_ACTIVE | control::AI_INACTIVE => control::AI_INACTIVE,
        control::PLAYER_ACTIVE | control::PLAYER_INACTIVE => control::PLAYER_INACTIVE,
        other => other,
    };
    c.finish = finish::OUT;
    if fade <= 0.1 {
        c.hidden = true;
    } else {
        faders::create(w, car, faders::kind::OUT, fade, 1, [0.0, 1.0], FadeDone::Hide);
    }
}

/// 0x4f0b40: the AI drives the car again, at once or fading in for two seconds.
pub fn activate(w: &mut World, car: CarId, fade: bool) {
    activate_up_to(w, car, fade, 1.0);
}

/// [`activate`] with the opacity at the end of the fading.
fn activate_up_to(w: &mut World, car: CarId, fade: bool, opacity: f32) {
    let c = &mut w.cars[car.i()];
    c.hidden = false;
    c.control = control::AI_ACTIVE;
    c.finish = finish::RACING;
    core::set_active(w, BodyId::new(car.i()), true);
    if fade {
        faders::create(w, car, faders::kind::IN, 2.0, 1, [0.0, opacity], FadeDone::None);
    } else {
        w.cars[car.i()].opacity = 1.0;
    }
}

/// 0x4f1270: puts the car with participant id `id` `ahead` laps in front of `anchor`. Returns it.
pub fn put_in(w: &mut World, anchor: CarId, id: i32, ahead: f32, fade: bool) -> Option<CarId> {
    let car = w
        .car_order
        .iter()
        .copied()
        .find(|c| w.drivers[c.i()].grid_index == id)?;
    let a = &w.cars[anchor.i()];
    let mut u = wrap01((r(a.u) + ahead).s());
    let whole = r(u).to_i32();
    if whole > 0 {
        u = (r(u) - Real::int(whole)).s();
    }
    let u = wrap01(u);
    let laps = (r(a.progress) + ahead).s();
    // next to the anchor, not in front of him
    let lateral = if r(ahead) < Real::new(-0.01) || ahead > 0.01 {
        0.0
    } else if offset_from_centre(w, anchor) >= 0.0 {
        -2.0
    } else {
        2.0
    };
    let speed = w.cars[anchor.i()].speed;
    let start = w.models[car.i()].super_start;
    place_ahead(w, anchor, car, laps, u, lateral, speed);
    if start != 0 {
        drivetrain::set_super_start(w, car, start);
    }
    activate(w, car, fade);
    Some(car)
}

/// 0x4f1400: puts a car on the track at `speed`, or slower when the road there or 1.5 s further is too narrow a curve. The grip for that is the one
/// `anchor` has now.
pub fn place_ahead(w: &mut World, anchor: CarId, car: CarId, laps: f32, u: f32, lateral: f32, speed: f32) {
    let grip = ai::corner_grip(w, anchor).s();
    w.cars[car.i()].cornering_limit = grip;
    let limit = |u: f32| {
        let node = line::node(&w.line, u);
        ai::corner_speed(w, car, node, w.line.radius[node], grip)
    };
    let further = limit(wrap01((r(speed) * 1.5f32 / w.line.length + u).s())).s();
    let here = limit(u);
    let slowest = if here < further { here.s() } else { further };
    let speed = if slowest < speed { slowest } else { speed };
    let next = wrap01((r(w.line.inverse_length) * 50.0f32 + u).s());
    let direction = line::centre(&w.line, next).minus(line::centre(&w.line, u)).unit_fast();
    let velocity = direction.times(r(speed));
    create::put_on_track(w, car, laps, lateral, Some(direction), Some(velocity));
}

/// 0x4f1600: humans, winner and whether he is a human.
pub fn set_winner(w: &mut World, winner: Option<CarId>, humans: i32) {
    let player = winner.and_then(|c| player_of(w, c));
    let results = &mut w.flow.results;
    results.humans = humans;
    if let Some(player) = player {
        results.winner = player as i32;
    }
    results.won = player.is_some().into();
}

/// 0x4f1670: result of a human: finished, place and best lap.
pub fn set_result(w: &mut World, player: usize, finished: i32, car: CarId) {
    let c = &w.cars[car.i()];
    let results = &mut w.flow.results;
    results.finished[player] = finished;
    results.position[player] = c.place.into();
    results.best_lap[player] = c.best_lap;
}

/// 0x4ec810: offers the best laps of the humans to the track records, not after watching a replay.
pub fn offer_records(w: &mut World) {
    if w.clock.replay_request == request::WATCH || w.clock.replay_mode == crate::replay::mode::PLAYING {
        return;
    }
    for car in w.session.players.into_iter().flatten() {
        let c = &w.cars[car.i()];
        if let Some(record) = c.record {
            let time_ms = (r(c.best_lap) * 1000.0f32).to_i32();
            w.output.records.push(RecordOffer { car: record, time_ms });
        }
    }
}

/// 0x4f0a00 with the library's sort: the cars by position. No two have the same one.
fn by_place(w: &World) -> Vec<CarId> {
    let mut cars = w.car_order.clone();
    cars.sort_by_key(|c| w.cars[c.i()].place);
    cars
}

/// The names of cars for a list of the HUD.
fn names(cars: &[CarId]) -> Vec<Words> {
    cars.iter().map(|&c| vec![Word::CarName(c)]).collect()
}

/// 0x4f0900: the car of human 0 or 1.
pub fn car_of_player(w: &World, player: usize) -> Option<CarId> {
    w.car_order
        .iter()
        .copied()
        .find(|c| w.drivers[c.i()].player == player as i32)
}

/// [`car_of_player`] of all humans of the race.
fn cars_of_players(w: &World, humans: i32) -> [Option<CarId>; 2] {
    [0, 1].map(|p| (p < humans).then(|| car_of_player(w, p as usize)).flatten())
}

/// 0x4f1200: takes all cars of the AI out.
fn take_out_ai(w: &mut World) {
    for car in w.car_order.clone() {
        if w.cars[car.i()].control == control::AI_ACTIVE {
            take_out(w, car, 0.0);
        }
    }
}

/// A clock that runs down to 0.
fn count_down(time: f32, dt: f32, max: f32) -> f32 {
    clamp((r(time) - dt).s(), 0.0, max)
}

/// Clock 0: the banner "OUT OF TIME!", and the race is over.
fn out_of_time(w: &mut World) {
    crate::overlay::banner(w, 0, vec![Word::Id(0x22a)]);
    end(w);
}

/// 0x49c840, 0x49c850 and 0x49c860: what the results of the special modes have in common.
fn set_score(w: &mut World, finished: i32, needed: i32, done: i32, time_left: f32) {
    let results = &mut w.flow.results;
    results.finished[0] = finished;
    (results.needed, results.done) = (needed, done);
    results.time_left = time_left;
}
