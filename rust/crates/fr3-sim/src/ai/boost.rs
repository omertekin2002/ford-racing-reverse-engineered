//! RACING_BOOST: when a rival fires his boost (`ai-driver.md` 10).

use super::unit;
use crate::world::race::race_state;
use crate::world::{CarId, World};
use fr3_base::{Real, r};

/// Burn time of a boost, s.
const BURN: f32 = 7.0;
/// Value of [`crate::world::Model::boost`] while it burns.
const POWER: f32 = 2.0;

/// 0x4ea4a0.
pub(super) fn update(w: &mut World, car: CarId) {
    if decide(w, car) {
        start(w, car);
    }
}

/// 0x4dd650: fires a boost if one is left and none burns.
fn start(w: &mut World, car: CarId) {
    let c = &mut w.cars[car.i()];
    // the count is read as a signed byte
    if w.flow.race_state == race_state::RACING && (c.boosts as i8) > 0 && c.boost_time == 0.0 {
        c.boost_time = BURN;
        c.boosts -= 1;
        w.models[car.i()].boost = POWER;
    }
}

/// 0x4ea110: the human who is nearest by total progress.
fn nearest_human(w: &World, car: CarId) -> Option<CarId> {
    let own = w.cars[car.i()].progress;
    let mut best = (f32::MAX, None);
    for &human in w.session.players.iter().take(w.session.humans.max(0) as usize) {
        let Some(human) = human.filter(|&h| h != car) else {
            continue;
        };
        let distance = (r(own) - w.cars[human.i()].progress).abs();
        if distance < best.0 {
            best = (distance.s(), Some(human));
        }
    }
    best.1
}

/// 0x4ea090: no curve tighter than 50 m within the next 250 m.
fn straight(w: &World, car: CarId) -> bool {
    let line = &w.line;
    let mut node = w.cars[car.i()].node as usize;
    let mut at = 0.0f32;
    loop {
        at = (r(at) + line.spacing).s();
        if line.radius[node].abs() < 50.0 {
            return false;
        }
        if at >= 250.0 {
            return true;
        }
        node = (node + 1) % line.radius.len();
    }
}

/// 0x4ea1e0: charges [`crate::world::Car::boost_charge`]; true when it is full. It runs in every substep but adds the time of the whole tick.
fn decide(w: &mut World, car: CarId) -> bool {
    let c = &w.cars[car.i()];
    if w.models[car.i()].boost != 0.0 || c.progress <= 0.0 {
        return false;
    }
    let mut charge = c.boost_charge;
    // (the original doubles the gain in the last quarter while more than one boost is left, but the gain is still 0 there)
    let factor = if c.boosts >= 1 {
        (r(c.u) / (Real::ONE / Real::int(c.boosts.into()))).s().max(0.5)
    } else {
        1.0
    };
    if let Some(human) = nearest_human(w, car) {
        let dt = r(w.clock.tick_dt);
        let gap = (r(c.progress) - w.cars[human.i()].progress) * w.line.length;
        let far = unit((gap.abs() * 0.0125f32).s());
        let gap = gap.s();
        let near = (1.0 - r(far)).s();
        let mut gain = 0.0f32;
        if near > 0.0 {
            gain = (dt * 0.125f32 + gain).s();
        }
        let last = (r(w.line.inverse_length) * 250.0f32).s();
        if r(c.progress) > Real::int(w.flow.race.laps) - last {
            gain = (dt * near + gain).s();
        }
        if w.models[human.i()].boost > 0.0 {
            gain = (dt * 0.5f32 * near + gain).s();
        }
        let mut duel = true;
        if gap > 0.0 && gap < 50.0 {
            gain = (dt * 0.222_222_22f32 * near + gain).s();
        } else if gap > -50.0 {
            gain = (dt * 0.25f32 * near + gain).s();
        } else {
            duel = false;
            if gap < -75.0 {
                gain = (dt * 1.333_333_4f32 + gain).s();
            }
        }
        let gain = (r(gain) * factor).s();
        let sum = r(charge) + gain;
        if sum <= 0.9f32 || (straight(w, car) && (!duel || (gap > -150.0 && gap < 100.0))) {
            charge = sum.s();
        }
    }
    let full = charge >= 1.0;
    if full {
        charge = (r(charge) - 10.0f32).s();
    }
    w.cars[car.i()].boost_charge = charge;
    full
}
