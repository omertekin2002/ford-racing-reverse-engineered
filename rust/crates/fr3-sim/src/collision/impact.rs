//! What a hit does besides moving bodies: sound, vibration, sparks, messages to the game mode (`collision.md` 9), and the contact flags
//! for the AI (`collision.md` 10).

use crate::core::kind;
use crate::modes;
use crate::world::car::control;
use crate::world::props::prop_flags;
use crate::world::race::event;
use crate::world::{Body, BodyId, CarId, Subject, World};
use fr3_api::input::Rumble;
use fr3_api::sound::SoundEvent;
use fr3_base::{Vec3, r};

/// Bits of [`Body::contact_flags`]: this one is the front, twice it the rear, four times it the left, eight times it the right.
pub mod flag {
    /// A sphere touched a wall.
    pub const WALL: i32 = 0x2;
    /// A wall within 1.5 radii.
    pub const NEAR_WALL: i32 = 0x20;
    /// Touched another body.
    pub const BODY: i32 = 0x200;
    /// Another body within the sum of the radii.
    pub const NEAR_BODY: i32 = 0x2000;
}

/// First of the two samples (0x493f80) of a light, a middle and a hard hit, and of the three of a prop.
const LIGHT: u8 = 14;
const MIDDLE: u8 = 16;
const HARD: u8 = 12;
const PROP: u8 = 9;
/// Seconds until the next hit of a body is heard: cars and walls, props.
const PAUSE: f32 = 0.5;
const PROP_PAUSE: f32 = 0.2;
/// A slower car does not shake the pad, m/s.
const RUMBLE_SPEED: f32 = 2.0;
/// [`crate::world::Clock::replay_mode`] while a replay plays.
const PLAYING: i32 = 3;
/// Wall materials that give sparks.
const METAL: u8 = 2;
const STONE: u8 = 5;

/// Where two things touch.
#[derive(Clone, Copy, Debug)]
pub(super) struct Contact {
    pub point: Vec3,
    pub normal: Vec3,
}

/// 0x5079b0: tells the AI that something is at `to`, `radius` large, and on which side of the car.
pub(super) fn contact_flag(body: &mut Body, to: Vec3, radius: f32, facing: f32, base: i32) {
    let away = to.minus(*body.state.position[0]);
    let distance = away.length().s();
    let away = if distance > 0.0 { away.over(distance) } else { away };
    let m = &body.state.attitude[0];
    let (lo, hi) = (body.box_min, body.box_max);
    let ahead = away.dot(m.forward);
    let front = ahead.s();
    // distance from the origin to the side of the box in that direction
    let (bit, own) = if ahead > 0.707 {
        (base, (1.0 - r(front)) * hi.x + r(front) * hi.z)
    } else if r(front) < fr3_base::Real::new(-0.707) {
        (base * 2, (r(front) + 1.0) * hi.x + -r(front) * -lo.z)
    } else {
        let right = away.dot(m.right).s();
        if right > 0.0 {
            (base * 8, r(right) * hi.x + (1.0 - r(right)) * hi.z)
        } else {
            (base * 4, (r(right) + 1.0) * hi.z + -r(right) * -lo.x)
        }
    };
    let distance = (r((r(distance) - radius).s()) - own).s();
    body.contact_flags |= bit;
    let near = if body.contact_range < distance {
        body.contact_range
    } else {
        distance
    };
    body.contact_range = if near > 0.0 { near } else { 0.0 };
    body.contact_dot = facing;
}

/// 0x508360: 1 below 3 m/s, 2 below 10, else 3, for a human whose own car moves.
fn rumble(w: &mut World, car: CarId, strength: u8) {
    let c = &w.cars[car.i()];
    if w.clock.replay_mode != PLAYING && c.control == control::PLAYER_ACTIVE && c.speed.abs() > RUMBLE_SPEED {
        w.output.rumble.push(Rumble::Start {
            player: w.drivers[car.i()].player as u8,
            id: strength,
            looped: false,
        });
    }
}

/// One of `count` samples from `first` on, chosen with the game's generator.
fn sound(w: &mut World, first: u8, count: u32, position: Vec3, velocity: Vec3, volume: f32) {
    let id = first + (w.rng.game.draw() % count) as u8;
    w.output.sounds.push(SoundEvent::Place {
        id,
        position,
        velocity,
        volume,
    });
}

fn velocity(w: &mut World, id: BodyId) -> Vec3 {
    *super::body(&mut w.bodies, id).state.velocity[0]
}

/// 0x507c40 and the end of 0x503ff0: two bodies have hit each other. Of a pair of a car and a prop only the order prop, car is heard and
/// reported (sic).
pub(super) fn bodies(w: &mut World, a: BodyId, b: BodyId, contact: Contact) {
    let Contact { point, normal } = contact;
    let (va, vb) = (velocity(w, a), velocity(w, b));
    let speed = (r(normal.dot(va).s()) - normal.dot(vb)).abs().s();
    let prop = |w: &mut World, id| {
        let body = super::body(&mut w.bodies, id);
        (body.kind != kind::CAR).then_some(body.prop).flatten()
    };
    let is_car = |w: &mut World, id| super::body(&mut w.bodies, id).kind == kind::CAR;
    let (prop_a, prop_b) = (prop(w, a), prop(w, b));
    let (car_a, car_b) = (CarId::new(a.i()), CarId::new(b.i()));
    let human = |w: &World, car: CarId| w.cars[car.i()].control == control::PLAYER_ACTIVE;
    let strength = match speed {
        v if v < 3.0 => 1,
        v if v < 10.0 => 2,
        _ => 3,
    };

    if is_car(w, a) {
        w.slots[a.i()].car_hit = 1;
        if is_car(w, b) {
            if w.slots[a.i()].impact_timer == 0.0 {
                let share = |k: f32, least: f32| (r(speed) * k).s().clamp(least, 1.0);
                let (first, volume) = match strength {
                    1 => (LIGHT, share(1.0 / 3.0, 0.0)),
                    2 => (MIDDLE, share(0.1, 0.8)),
                    // meant to grow up to 17 m/s, but the comparison is the wrong way round
                    _ => (HARD, 1.0),
                };
                sound(w, first, 2, point, va, volume);
                rumble(w, car_b, strength);
                rumble(w, car_a, strength);
                w.slots[a.i()].impact_timer = PAUSE;
            }
            if human(w, car_a) || human(w, car_b) {
                modes::send(w, event::CONTACT, Subject::Car(car_a), Subject::Car(car_b), 0.0);
            }
        }
    }
    if let Some(prop) = prop_a
        && is_car(w, b)
        && human(w, car_b)
    {
        if w.slots[b.i()].impact_timer == 0.0 {
            let volume = (r(speed) * 0.1f32).s().clamp(0.0, 1.0);
            sound(w, PROP, 3, point, va, volume);
            rumble(w, car_b, strength);
            w.slots[b.i()].impact_timer = PROP_PAUSE;
        }
        w.props[prop.i()].flags |= prop_flags::TOUCHED;
        modes::send(w, event::PROP, Subject::Car(car_b), Subject::Prop(prop), speed);
    }
    let sparkable = |p: Option<crate::world::PropId>| {
        p.and_then(|p| w.props[p.i()].material)
            .is_some_and(|m| w.db.materials[m.i()].sparkable != 0)
    };
    if sparkable(prop_a) || sparkable(prop_b) {
        // the faster of the two was meant; it is always the second
        sparks(w, a, point, vb.times(0.8f32));
    }
}

/// 0x46bd50 with the up axis of a body and the ground under its first point.
fn sparks(w: &mut World, id: BodyId, point: Vec3, velocity: Vec3) {
    let body = super::body(&mut w.bodies, id);
    let (up, ground) = (body.state.attitude[0].up, body.points[0].ground);
    #[cfg(test)]
    {
        let _ = w;
        tests::note([point, up, velocity, ground]);
    }
    #[cfg(not(test))]
    crate::effects::sparks(w, point, up, velocity, ground.y);
}

/// 0x508010: a car has hit a wall. Only a human's car is heard and gives sparks.
pub(super) fn wall(w: &mut World, id: BodyId, contact: Contact, material: u8) {
    let car = CarId::new(id.i());
    if w.cars[car.i()].control != control::PLAYER_ACTIVE {
        return;
    }
    let velocity = velocity(w, id);
    let speed = contact.normal.dot(velocity).abs().s();
    if w.slots[id.i()].impact_timer == 0.0 {
        let (first, volume, strength) = if speed < 1.0 {
            (LIGHT, speed.clamp(0.0, 1.0), 1)
        } else if speed < 3.0 {
            (MIDDLE, (r(speed) * (1.0f32 / 3.0)).s().clamp(0.8, 1.0), 2)
        } else {
            (HARD, 1.0, 3)
        };
        sound(w, first, 2, contact.point, velocity, volume);
        w.slots[id.i()].impact_timer = PAUSE;
        rumble(w, car, strength);
    }
    if material == METAL || material == STONE {
        sparks(w, id, contact.point, velocity);
    }
}

#[cfg(test)]
#[path = "../../tests/track/mod.rs"]
mod track;

/// The sparks of hits: what 0x46bd50 is called with, and the world around it, against single calls of the original
/// (`scripts/reference/probes/sim-collision_data.py`, `spark_walls` and `spark_pairs`). In these tests the function itself is not run, as in the recording.
#[cfg(test)]
mod tests {
    use super::track;
    use crate::collision;
    use crate::world::{BodyId, World};
    use fr3_base::Vec3;
    use fr3_base::mem::{Image, differences};
    use serde_json::{Value, json};
    use std::cell::RefCell;
    use std::collections::HashMap;

    thread_local! {
        static CALLS: RefCell<Vec<[Vec3; 4]>> = const { RefCell::new(Vec::new()) };
    }

    pub(super) fn note(call: [Vec3; 4]) {
        CALLS.with_borrow_mut(|c| c.push(call));
    }

    fn check(scene: &str, call: fn(&mut World, &Value)) {
        let data: Value = serde_json::from_str(include_str!("../../tests/data/sim-collision_sparks.json")).unwrap();
        let states = Image::parse(include_bytes!("../../tests/data/sim-collision_sparks.bin")).unwrap();
        let states: HashMap<String, Image> = states.into_iter().collect();
        let geometry = track::geometry("FLORB", data["default"].as_u64().unwrap() as u8);
        let load = |name: String| {
            let mut w = World::load(&states[&name]).unwrap();
            track::attach(&mut w, &geometry);
            w
        };
        let (mut cases, mut sparks) = (0, 0);
        for case in data["cases"].as_array().unwrap() {
            let name = case["name"].as_str().unwrap();
            if name.split(' ').next() != Some(scene) {
                continue;
            }
            let mut w = load(format!("{name} a"));
            CALLS.take();
            call(&mut w, case);
            let log = case["log"].as_array().unwrap().iter().filter(|l| l[0] == "sparks");
            let want: Vec<Value> = log.map(|l| json!(l.as_array().unwrap()[1..])).collect();
            let bits = |v: &Vec3| [v.x, v.y, v.z].map(f32::to_bits);
            let got: Vec<Value> = CALLS.take().iter().map(|c| json!(c.each_ref().map(bits))).collect();
            assert_eq!(got, want, "{name}");
            let d = differences(&w, &load(format!("{name} b")));
            assert!(d.is_empty(), "{name}:\n{}", d.join("\n"));
            cases += 1;
            sparks += want.len();
        }
        assert!(cases >= 20 && sparks >= cases);
    }

    fn body(v: &Value) -> BodyId {
        BodyId::new(v.as_u64().unwrap() as usize)
    }

    #[test]
    fn walls_give_the_sparks_of_the_original() {
        check("spark_walls", |w, c| collision::walls(w, body(&c["body"])));
    }

    #[test]
    fn bodies_give_the_sparks_of_the_original() {
        check("spark_pairs", |w, c| {
            collision::pairs(w, body(&c["a"]), &[body(&c["b"])])
        });
    }
}
