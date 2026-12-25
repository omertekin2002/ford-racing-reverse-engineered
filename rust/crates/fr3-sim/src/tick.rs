//! The tick (0x49a6a0) and the frame table (`race-flow.md` 5). Owner: sim-core.

use crate::world::World;
use crate::world::race::race_state;
use crate::{
    ai, camera, collision, core, drivetrain, effects, faders, modes, multiplayer, overlay, replay, session, track,
};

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

/// Row of the frame table for a measured frame time and a refresh rate, 0 or -1 = unknown (0x4f8f90).
pub fn rate_index(w: &World, measured: f32, refresh: i32) -> usize {
    let _ = (w, measured, refresh);
    todo!("sim-core: 0x4f8f90")
}
