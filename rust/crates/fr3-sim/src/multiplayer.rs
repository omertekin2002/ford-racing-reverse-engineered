//! Rules for two humans and for network cars (`multiplayer.md`). Owner: multiplayer.

use crate::world::car::control;
use crate::world::{CarId, World};
use fr3_base::r;

/// Flow type of a race of two players on one screen.
const SPLIT_SCREEN: i32 = 3;

/// 0x511fc0: engine power of the two humans of a split screen by their distance: the one in front loses, the other gains. The setting CATCH UP is asked where the engine
/// uses it.
pub fn catch_up(w: &mut World) {
    let [Some(first), Some(second)] = w.session.players else {
        return;
    };
    if w.flow.flow != SPLIT_SCREEN {
        return;
    }
    let s = &w.session;
    let [a, b] = [first, second].map(|c| w.cars[c.i()].progress);
    let apart = (r(a) - b).abs().s();
    let gap = (r(apart) * w.line.length).s().clamp(0.0, s.catch_up_max);
    let part = ((r(gap) - s.catch_up_min) / (r(s.catch_up_max) - s.catch_up_min))
        .s()
        .clamp(0.0, 1.0);
    let (leader, loser) = if a <= b { (second, first) } else { (first, second) };
    let powers = [s.leader_power, s.loser_power].map(|p| (r(p) * part).s());
    w.models[leader.i()].catchup = powers[0];
    w.models[loser.i()].catchup = powers[1];
}

/// 0x4de110: cars of other computers are seen through near one's own, when cars do not touch each other (attribute 3 of the session).
pub fn network_opacity(w: &mut World) {
    let Some(own) = w.session.players[0] else { return };
    if w.session.collisions {
        return;
    }
    let own = w.cars[own.i()].matrix.pos;
    for c in w.cars.iter_mut().filter(|c| c.control == control::NETWORK) {
        c.network_opacity[0] = (own.distance_squared(c.matrix.pos) * 0.0625).s().clamp(0.2, 1.0);
    }
}

/// 0x4e0089..0x4e0188 of the car update: moves the car of another computer between its last two reports, drawn pose, flames and lights.
pub fn remote_car(w: &mut World, car: CarId) {
    let _ = (w, car);
    todo!("multiplayer: 0x4e0089")
}
