//! The gameplay event machine, shared helpers and the modes (`modes-standard.md`, `modes-special.md`).
//!
//! Owner of this file and of racing, elimination, duel, time_attack: sim-modes. Owner of overtake, drafting, raceline,
//! relay, skills, seconds_out and tokens: sim-modes-special.

pub mod drafting;
pub mod duel;
pub mod elimination;
pub mod overtake;
pub mod raceline;
pub mod racing;
pub mod relay;
pub mod seconds_out;
pub mod skills;
pub mod time_attack;
pub mod tokens;

use crate::world::modes::mode;
use crate::world::{CarId, Event, Subject, World};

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
    /// Boost newly pressed, still held, not held (0x497210, 0x497250, 0x497230). Runs in the pedal step.
    fn boost_pressed(&self, _w: &mut World, _car: CarId) {}
    /// See [`Mode::boost_pressed`].
    fn boost_held(&self, _w: &mut World, _car: CarId) {}
    /// See [`Mode::boost_pressed`].
    fn boost_released(&self, _w: &mut World, _car: CarId) {}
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

/// 0x4ee650 -> gameplay queue: appends an event; a full queue loses its last one.
pub fn send(w: &mut World, kind: i32, a: Subject, b: Subject, value: f32) {
    let event = Event { kind, a, b, value };
    if w.events.len() < crate::world::race::MAX_EVENTS {
        w.events.push(event);
    } else if let Some(last) = w.events.last_mut() {
        *last = event;
    }
}

/// 0x4f1940: queues the tick event, sorts by type (descending, 0x4f00b0), dispatches, clears, runs `end_tick`.
pub fn update(w: &mut World) {
    let _ = w;
    todo!("sim-modes: 0x4f1940")
}

/// 0x4f1090: counts a lap. Returns 1 when the car has finished, else its `finish`.
pub fn next_lap(w: &mut World, car: CarId, laps: i32) -> i32 {
    let _ = (w, car, laps);
    todo!("sim-modes: 0x4f1090")
}

/// 0x4f16a0: keeps the best lap of a human.
pub fn best_lap(w: &mut World, car: CarId) {
    let _ = (w, car);
    todo!("sim-modes: 0x4f16a0")
}

/// 0x4f0c00: takes a car out of the race, fading over `fade` seconds.
pub fn take_out(w: &mut World, car: CarId, fade: f32) {
    let _ = (w, car, fade);
    todo!("sim-modes: 0x4f0c00")
}

/// 0x4f1270: puts the car with participant id `id` `ahead` laps in front of `anchor`. Returns it.
pub fn put_in(w: &mut World, anchor: CarId, id: i32, ahead: f32, fade: bool) -> CarId {
    let _ = (w, anchor, id, ahead, fade);
    todo!("sim-modes: 0x4f1270")
}

/// 0x4f0900: the car of human 0 or 1.
pub fn car_of_player(w: &World, player: usize) -> Option<CarId> {
    w.session.players[player]
}
