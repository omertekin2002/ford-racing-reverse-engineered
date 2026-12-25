//! Tokens of SECONDS_OUT (`modes-special.md` 7). Owner: sim-modes-special.

use crate::collision::place_spheres;
use crate::collision::props::{PropShape, body_record};
use crate::core::kind::CAR;
use crate::modes;
use crate::track::ground::Ground;
use crate::track::line;
use crate::world::car::control;
use crate::world::race::event;
use crate::world::{Bonus, BonusId, CarId, Subject, World};
use fr3_base::{Mat, Real, Vec3, r, vec3};

/// Values of [`Bonus::kind`]. The files of the game use only the first and the last.
#[allow(missing_docs)]
pub mod kind {
    pub const GOOD_1: i32 = 1;
    pub const GOOD_2: i32 = 2;
    pub const GOOD_3: i32 = 3;
    pub const BAD: i32 = 4;
}
/// Bits of [`Bonus::flags`].
pub const VISIBLE: i32 = 1;
/// See [`VISIBLE`].
pub const TAKEN: i32 = 2;
/// Shape of all tokens in the set of the cones.
pub const MODEL: &str = "TIMER5";
/// Its origin is so much higher above the ground than half the height of the model, m.
const LIFT: f32 = 0.25;

/// It stands on the road and nobody has taken it.
pub(super) fn in_play(token: &Bonus) -> bool {
    token.flags & (VISIBLE | TAKEN) == VISIBLE
}

/// 0x4ecd30 for every token of the race (kind, lap fraction, metres right of the centre), in the order of the file. `model`: the measures of
/// [`MODEL`]. The original turns the order round when it reads the file and again when it makes the tokens, so the last one of the file is made first and the list has the order of the file.
pub fn create(w: &mut World, tokens: &[(i32, f32, f32)], model: &PropShape) {
    let (record, scale) = body_record(w, model.bounds);
    // where the original finds no ground it goes on with height and normal of the token before, which are still on its stack
    let mut ground = Ground::default();
    for &(kind, u, lateral) in tokens.iter().rev() {
        let at = line::at_offset(&w.line, u, lateral);
        ground = w.geometry.query(at.x, at.z, &ground);
        let height = r(model.bounds[1].y) - model.bounds[0].y;
        let foot = vec3(at.x, ground.height, at.z);
        let token = Bonus {
            kind,
            flags: VISIBLE,
            lateral,
            u,
            matrix: Mat {
                pos: foot.plus_scaled(ground.normal, height * 0.5f32 + LIFT),
                ..Mat::IDENTITY
            },
            scale,
            radius: model.radius,
            record,
        };
        w.bonuses.push(token);
    }
    w.bonuses.reverse();
}

/// 0x4ed490 for every token: they turn, once in a second.
pub fn update(w: &mut World) {
    let angle = (r(r(w.clock.tick_dt).frac()) * std::f32::consts::TAU).s();
    let turn = Mat::from_angles(angle, 0.0, 0.0, Vec3::ZERO);
    for token in &mut w.bonuses {
        token.matrix = turn.then(&token.matrix);
    }
}

/// 0x506520: human cars against tokens; sends event 10 for every pair of spheres that touch. The rules see them in the next tick.
pub fn contacts(w: &mut World) {
    for i in 0..w.bonuses.len() {
        if !in_play(&w.bonuses[i]) {
            continue;
        }
        let cars: Vec<CarId> = w.physics.lists.iter().flatten().filter_map(|b| car(w, b.i())).collect();
        for car in cars {
            for _ in 0..touching(w, BonusId::new(i), car) {
                let (car, token) = (Subject::Car(car), Subject::Bonus(BonusId::new(i)));
                modes::send(w, event::BONUS, car, token, 0.0);
            }
        }
    }
}

fn car(w: &World, slot: usize) -> Option<CarId> {
    let body = w.bodies[slot].as_ref()?;
    (body.kind == CAR).then(|| CarId::new(slot))
}

/// The number of touching pairs: the token's spheres against those of the car and their mirror images. Only the car of a human collects.
fn touching(w: &mut World, token: BonusId, car: CarId) -> usize {
    let t = &w.bonuses[token.i()];
    let slot = &mut w.slots[car.i()];
    let body = w.bodies[car.i()].as_deref().expect("a car has a body");
    let reach = r(slot.radius) + t.radius;
    if reach * reach < t.matrix.pos.distance_squared(*body.state.position[0]) {
        return 0;
    }
    if slot.spheres_placed == 0 {
        place_spheres(slot, body);
    }
    if w.cars[car.i()].control != control::PLAYER_ACTIVE {
        return 0;
    }
    let mut count = 0;
    for s in t.record.map_or(&[][..], |id| &w.db.bodies[id.i()].spheres) {
        let own = vec3(
            (r(s.x) * t.scale.x).s(),
            (r(s.y) * t.scale.y).s(),
            (r(s.z) * t.scale.z).s(),
        );
        let centre = t.matrix.rotate(own).plus(t.matrix.pos);
        let radius = (r(s.w) * t.scale.w).s();
        // 0x5042b0
        let touches = |at: Vec3, other: f32| {
            let reach = r(radius) + other;
            at.distance_squared(centre) <= (reach * reach).s()
        };
        for (placed, s) in slot.placed_spheres.iter().zip(&slot.spheres) {
            let at = vec3(placed.x, placed.y, placed.z);
            let across: Real = r(s.x) * -2.0f32 * body.scale.x;
            let mirrored = at.plus_scaled(body.state.attitude[0].right, across);
            count += usize::from(touches(at, placed.w)) + usize::from(touches(mirrored, placed.w));
        }
    }
    count
}
