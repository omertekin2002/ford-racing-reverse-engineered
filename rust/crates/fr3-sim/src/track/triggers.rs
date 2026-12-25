//! Triggers (`track-progress.md` 5). Owner: sim-track.

use super::line;
use crate::collision::props::{self, PropShape};
use crate::modes;
use crate::world::race::event;
use crate::world::{Car, CarId, Subject, Trigger, TriggerId, World};
use fr3_base::{Vec3, r};

/// Values of [`Trigger::kind`].
pub mod kind {
    /// A gate that only shows the way: two `LEADERCONE`s, no event. In no shipped file.
    pub const GATE_LEAD: i32 = 1;
    /// A gate of DRIVING_SKILLS: two `MARKER_CONE`s.
    pub const GATE_MAIN: i32 = 2;
    /// Where the next car of a RELAY team starts.
    pub const RELAY_PARTNER_START: i32 = 3;
    /// The lap line.
    pub const START_FINISH_LINE: i32 = 4;
    /// A point that a car must touch. Nothing makes one.
    pub const TARGET_POINT: i32 = 5;
}

/// Laps that a car must have driven since its last lap event (0x56032c).
const LEAST_LAP: f32 = 0.1;

/// 0x4ef940: a car that moves forward passed lap fraction `at` in this substep.
pub fn passed(c: &Car, at: f32) -> bool {
    if c.progress <= c.previous_progress {
        false
    } else if c.previous_u > c.u {
        at > c.previous_u || at <= c.u
    } else {
        at > c.previous_u && at <= c.u
    }
}

/// 0x4ef7a0: tests the next trigger of a car and sends event 8 or 13. `forced`: it counts as passed without a test (a network car, whose own computer
/// has seen it).
pub fn check(w: &mut World, car: CarId, forced: bool) {
    let c = &w.cars[car.i()];
    let Some(id) = c.next_trigger else { return };
    let trigger = &w.triggers[id.i()];
    let subject = (Subject::Car(car), Subject::Trigger(id));
    let next = Some(TriggerId::new((id.i() + 1) % w.triggers.len()));
    if trigger.kind == kind::TARGET_POINT {
        let distance = c.matrix.pos.distance_squared(trigger.position).s();
        if forced || distance < trigger.radius_squared {
            modes::send(w, event::TRIGGER, subject.0, subject.1, 0.0);
            for c in &mut w.cars {
                c.next_trigger = next;
            }
        }
        return;
    }
    if !(forced || passed(c, trigger.u)) {
        return;
    }
    let total = c.progress;
    match trigger.kind {
        kind::GATE_MAIN | kind::RELAY_PARTNER_START => modes::send(w, event::TRIGGER, subject.0, subject.1, 0.0),
        kind::START_FINISH_LINE if forced || r(c.last_lap_progress) + LEAST_LAP < total => {
            w.cars[car.i()].last_lap_progress = total;
            modes::send(w, event::LAP, subject.0, Subject::None, 0.0);
        }
        _ => {}
    }
    w.cars[car.i()].next_trigger = next;
}

/// 0x4ef490: adds a trigger in order of `u`, before those with the same one. `cone` is the shape that marks the ends of a gate; other kinds ignore it.
///
/// The cars get their first trigger by [`start`], after all triggers have been made.
pub fn create(w: &mut World, kind: i32, u: f32, offset: f32, radius: f32, cone: Option<&PropShape>) -> TriggerId {
    let mut cones = [None; 2];
    let mut position = Vec3::ZERO;
    match kind {
        kind::GATE_LEAD | kind::GATE_MAIN => {
            if let Some(shape) = cone {
                let ends = [(r(offset) - radius).s(), (r(offset) + radius).s()];
                cones = ends.map(|end| Some(props::add_mode_prop(w, shape, u, end)));
            }
        }
        kind::START_FINISH_LINE | kind::TARGET_POINT => position = line::at_offset(&w.line, u, offset),
        _ => {}
    }
    let place = w.triggers.partition_point(|t| t.u < u);
    w.triggers.insert(
        place,
        Trigger {
            offset,
            radius,
            radius_squared: (r(radius) * radius).s(),
            u,
            position,
            kind,
            cones,
        },
    );
    TriggerId::new(place)
}

/// 0x4ef710: every car waits for the first trigger.
pub fn start(w: &mut World) {
    if w.triggers.is_empty() {
        return;
    }
    for c in &mut w.cars {
        c.next_trigger = Some(TriggerId::new(0));
    }
}
