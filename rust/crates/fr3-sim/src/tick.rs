//! The tick (0x49a6a0) and the frame table (`race-flow.md` 5). Owner: sim-core.

use crate::core::MIN_RATE;
use crate::world::race::race_state;
use crate::world::{Clock, FrameRate, World};
use crate::{
    ai, camera, collision, core, draw, drivetrain, effects, faders, modes, multiplayer, overlay, replay, session, track,
};
use fr3_base::mem::Field;
use fr3_base::{Real, r};

/// Number of rows of the frame table 0x592c18; row 0 is not used.
const LAST_RATE: usize = 34;

/// One tick: 0x49a6a0 with step = 1. Drawing happens between ticks, from [`crate::draw::race_draw`] or, when [`World::draws`] is false, by
/// [`crate::draw::picture`].
///
/// Controls that were applied before the tick ([`crate::controls`]) act in it. The caller empties `world.output`.
pub fn game_tick(w: &mut World) {
    replay::select_rate(w);
    // [`crate::create::create_race`] has done it for the first picture
    if w.draws && w.ticks > 0 {
        draw::mark_visible_cars(w);
    }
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
    if w.draws {
        pose_picture(w);
    }
    camera::update_directors(w);
    camera::fade_near_cars(w);
    w.ticks += 1;
}

/// 0x49a6a0 with step = 0, the pass of a race that stands still, after its picture: the cameras are updated without time, `rate_index` is what the menus
/// would take.
pub fn standing_pass(w: &mut World, rate_index: usize) {
    w.clock.rate_index = rate_index as i32;
    camera::update_directors(w);
    camera::fade_near_cars(w);
}

/// What the original changes in the state while it draws, for the picture of this tick: markers, moving parts of the cars, exhaust smoke, light. The original does it at
/// the start of the next tick.
pub(crate) fn pose_picture(w: &mut World) {
    draw::bounce_markers(w);
    effects::after_tick(w);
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

/// 0x4f8c60: the frame table, made at program start from the wanted rates (0x592c1c). Row 0 is empty.
pub fn frame_table() -> Vec<FrameRate> {
    /// 1e4 and 1e-4 (0x562db0, 0x562db4): times are whole tenths of a millisecond.
    const UNITS: f32 = 10_000.0;
    const UNIT: f32 = 0.0001;
    let steps = |from: f32, step: f32, n: i32| (0..n).map(move |i| from - step * i as f32);
    let fast = steps(120.0, 5.0, 15).chain(steps(47.5, 2.5, 12));
    let slow = [16.666, 15.0, 12.5, 10.0, 5.0, 2.0, 1.0];
    let row = |wanted: f32| {
        let passes = (Real::int(MIN_RATE) / wanted).ceil().to_i32();
        let tick = Real::int((1.0 / r(wanted) * UNITS).to_i32()) * UNIT;
        FrameRate {
            passes,
            rate: (1.0 / r(tick.s())).s(),
            tick_dt: tick.s(),
            substep: (r(tick.s()) / Real::int(passes)).s(),
        }
    };
    std::iter::once(FrameRate::zero())
        .chain(fast.chain(slow).map(row))
        .collect()
}

/// Row of the frame table for a measured frame time and a refresh rate, 0 or -1 = unknown (0x4f8f90).
pub fn rate_index(w: &World, measured: f32, refresh: i32) -> usize {
    pick_row(&w.frame_rates, measured, refresh)
}

/// [`rate_index`] for a frame table without a race: the menus choose their row in the same way.
pub fn pick_row(table: &[FrameRate], measured: f32, refresh: i32) -> usize {
    let target = if measured == 0.0 { 1.0 } else { (1.0 / r(measured)).s() };
    let known = refresh != 0 && refresh != -1;
    let refresh = Real::int(refresh);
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
