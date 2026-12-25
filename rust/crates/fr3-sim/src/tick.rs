//! The tick (0x49a6a0) and the frame table (`race-flow.md` 5). Owner: sim-core.

use crate::world::race::race_state;
use crate::world::{Clock, World};
use crate::{
    ai, camera, collision, core, drivetrain, effects, faders, modes, multiplayer, overlay, replay, session, track,
};
use fr3_base::{Real, r};

/// Number of rows of the frame table 0x592c18; row 0 is not used.
const LAST_RATE: usize = 34;

/// One tick: 0x49a6a0 with step = 1. Drawing happens between ticks, from [`crate::draw::race_draw`].
///
/// Controls that were applied before the tick ([`crate::controls`]) act in it. The caller empties `world.output`.
pub fn game_tick(w: &mut World) {
    replay::select_rate(w);
    if w.clock.frozen == 0 {
        for k in 0..w.frame_rates[w.clock.rate_index as usize].passes {
            core::prologue(w, k);
            core::step(w, k);
            drivetrain::model_step(w, k);
            track::progress::update_cars(w);
            ai::update_drivers(w);
        }
    }
    w.clock.game_time = (fr3_base::r(w.clock.game_time) + w.clock.tick_dt).s();
    track::ghost::update(w);
    // list 7: the session timer may end the intro and unfreeze the physics; then the gameplay queue
    session::update_timer(w);
    modes::update(w);
    if w.clock.frozen == 0 {
        collision::props::update(w);
        collision::props::first_contacts(w);
        modes::tokens::update(w);
        modes::tokens::contacts(w);
    }
    faders::update(w);
    overlay::update(w);
    effects::update(w);
    if w.flow.race_state != race_state::FRONT_END {
        track::positions::update(w);
        ai::catch_up(w);
        multiplayer::catch_up(w);
        multiplayer::network_opacity(w);
    }
    camera::update_directors(w);
    camera::fade_near_cars(w);
}

impl Clock {
    /// 0x4f9140: length of the tick.
    pub fn set_tick(&mut self, dt: f32) {
        self.tick_dt = dt;
        self.inverse_tick_dt = inverse(dt);
    }

    /// 0x5016c0: length of the physics substep.
    pub fn set_substep(&mut self, dt: f32) {
        self.substep = dt;
        self.inverse_substep = inverse(dt);
    }
}

fn inverse(dt: f32) -> f32 {
    if dt == 0.0 { f32::MAX } else { (1.0 / r(dt)).s() }
}

/// Row of the frame table for a measured frame time and a refresh rate, 0 or -1 = unknown (0x4f8f90).
pub fn rate_index(w: &World, measured: f32, refresh: i32) -> usize {
    let target = if measured == 0.0 { 1.0 } else { (1.0 / r(measured)).s() };
    let known = refresh != 0 && refresh != -1;
    let refresh = Real::int(refresh);
    let table = &w.frame_rates;
    let last = LAST_RATE;
    let mut best: Option<(usize, f32)> = None;
    for i in 1..=last {
        let rate = table[i].rate;
        let distance = (r(rate) - target).abs().s();
        if known && refresh < r(rate) && r((refresh - rate).abs().s()) / refresh > r(0.01) {
            continue; // the display cannot show it
        }
        let near = || (r(rate) - table[i + 1].rate).abs() * 0.05f32 >= r(distance);
        if !(target >= rate || i == last || near()) {
            continue;
        }
        if best.is_none_or(|(_, d)| distance < d) {
            best = Some((i, distance));
        }
    }
    best.map_or(0, |(i, _)| i)
}
