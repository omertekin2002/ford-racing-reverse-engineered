//! Pre-race timer, countdown, start, pause and end of a race (`race-flow.md` 6, 7, 8). Owner: sim-modes.

use crate::core::MIN_RATE;
use crate::multiplayer::{self, NETWORK, race::Message};
use crate::replay::{self, request};
use crate::world::World;
use crate::world::modes::mode;
use crate::world::race::race_state;
use crate::{ai, camera, drivetrain, modes, overlay};
use fr3_api::sound::{Balance, Music, SoundEvent, Speech};
use fr3_base::{Real, r};

/// Length of the pre-race timer, s. It releases nothing.
pub const PRE_RACE_TIME: f32 = 2.25;
/// Bit of `Session::flags`: the countdown has started.
const COUNTDOWN_STARTED: i32 = 1;
/// Stages of the gameflow object that the race itself sets.
pub mod stage {
    /// A menu page is open: the race is paused, or the demo is over.
    pub const UI: i32 = 0x18;
    /// The race runs.
    pub const RACE: i32 = 0xf;
    /// The race is over; the results come next.
    pub const RACE_OVER: i32 = 0x10;
}

/// 0x49edd0, when the race has been loaded: cameras of the intro, race state 6, physics frozen, and the mode's introduction by the announcer. When a
/// replay is watched the TV cameras film and nobody speaks.
pub fn enter_pre_race(w: &mut World) {
    if w.flow.race.humans > 0 {
        w.session.flags &= !COUNTDOWN_STARTED;
        w.flow.race_state = race_state::PRE_RACE;
        if w.clock.replay_request == request::WATCH {
            camera::set_tv_mode(w, true, false);
            camera::single_view(w, 0);
        } else {
            camera::play_intro(w);
            introduce(w);
        }
    } else {
        w.flow.race_state = race_state::RACING;
    }
    w.clock.frozen = 1;
}

/// 0x51d9c0.
fn introduce(w: &mut World) {
    let line = match w.mode() {
        mode::DRAFTING => 0x3f,
        mode::DRIVING_SKILLS => 0x4c,
        mode::RACELINE => 0x6a,
        mode::SECONDS_OUT => 0x6f,
        _ => return,
    };
    w.output.sounds.push(SoundEvent::Speech {
        line: Speech(line),
        in_race: false,
        force: false,
    });
}

/// 0x4ec900: the pre-race sequence; starts the countdown. The intro waits while
/// `w.speaking`.
pub fn update_timer(w: &mut World) {
    if w.flow.race_state != race_state::PRE_RACE || w.speaking || intro_runs(w) {
        return;
    }
    if w.session.flags & COUNTDOWN_STARTED == 0 {
        if w.flow.flow != NETWORK {
            start_countdown(w);
            if w.clock.replay_request == request::WATCH {
                replay::start_playing(w);
            } else {
                replay::start_recording(w);
            }
        } else if w.session.network_ready {
            w.network.messages.push(Message::StartCountdown);
            start_countdown(w);
        }
    }
    let left = (r(w.session.pre_race_timer) - w.clock.tick_dt).s();
    w.session.pre_race_timer = left.clamp(0.0, 100_000.0);
}

/// 0x4eb890: a director still plays a sequence.
pub fn intro_runs(w: &World) -> bool {
    w.directors.iter().any(|d| d.sequence_running == 1)
}

/// 0x4ecc80, and 0x4ecc10 of a network race: the cars stand on the grid with free engines, the physics runs, 3, 2, 1. From here on the driving keys
/// work. A computer that joined a network race calls it when the host's message comes.
pub fn start_countdown(w: &mut World) {
    drivetrain::hold_grid(w);
    w.clock.frozen = 0;
    overlay::countdown(w);
    w.session.flags |= COUNTDOWN_STARTED;
}

/// 0x4ecb60: GO.
pub fn race_go(w: &mut World) {
    drivetrain::release_grid(w);
}

/// 0x49ee70: Enter during the intro. Its key is only bound then.
pub fn skip_intro(w: &mut World) {
    if w.flow.race_state != race_state::PRE_RACE || w.session.flags & COUNTDOWN_STARTED != 0 {
        return;
    }
    // 0x4eb810
    for i in (0..w.directors.len()).rev() {
        if w.directors[i].sequence_running == 1 {
            camera::end_sequence(w, i);
        }
    }
    w.session.pre_race_timer = PRE_RACE_TIME;
    w.session.flags &= !2;
    if std::mem::take(&mut w.speaking) {
        w.output.sounds.push(SoundEvent::SpeechStop);
    }
}

/// 0x49f120: after the mode's result callback: cars to the AI, TV cameras, race state 1.
///
/// The end of the attract demo (0x49a2c0) is the caller's: `output.demo_over` is set, and nothing else happens here.
pub fn end_race(w: &mut World) {
    if w.network.paused {
        // The host's 90 s are over, or his message comes, behind the pause menu. The original leaves the menu open without its keys, for good (`deviations.md`).
        multiplayer::resume(w);
    }
    if w.flow.race_state == race_state::PRE_RACE {
        if w.session.pre_race_timer >= PRE_RACE_TIME {
            skip_intro(w);
        }
        race_go(w);
        w.session.pre_race_timer = 0.0;
    }
    if w.clock.attract_demo != 0 {
        w.output.demo_over = true;
        // 0x49a384: the page START again
        w.flow.stage = stage::UI;
        return;
    }
    // the first director of the session's list is the one made last
    if let Some(player) = w.directors.iter().map(|d| d.player).max() {
        camera::play_outro(w);
        camera::single_view(w, player.max(0) as usize);
        camera::set_tv_mode(w, true, false);
    }
    ai::hand_over_all(w);
    // 0x49eeb0
    w.flow.stage = stage::RACE_OVER;
    w.flow.race_state = race_state::OVER;
    w.output.sounds.push(SoundEvent::Balance(Balance::Ui));
    w.output.sounds.push(SoundEvent::Music(Music::Menu));
}

/// 0x49ef00: the key PAUSE. A network race goes on behind the menu ([`crate::multiplayer`], 0x49f1c0), any other one stands still.
pub fn pause(w: &mut World) -> bool {
    if w.flow.flow == NETWORK {
        return multiplayer::pause(w);
    }
    stop(w)
}

/// 0x49ef30: the race stands still behind the pause menu: time scale 0, sounds paused, vibration off. False when it does already. This is also what the
/// loss of the window's focus does (0x499eee), even in a network race: the others see the car stand where it was.
pub fn stop(w: &mut World) -> bool {
    if w.session.paused != 0 {
        return false;
    }
    set_time_scale(w, 0.0);
    w.flow.stage = stage::UI;
    // 0x49ef7f, 0x49ef84, 0x49ef89
    w.output
        .sounds
        .extend([SoundEvent::MusicPause, SoundEvent::PauseAll, SoundEvent::Mix]);
    // 0x498510 for each human
    let humans = w.flow.race.humans.clamp(0, 2) as usize;
    w.session.feedback_off[..humans].fill(true);
    w.session.paused = 1;
    true
}

/// 0x49f000: CONTINUE. Nothing when the race is not paused.
pub fn resume(w: &mut World) {
    if w.session.paused != 0 {
        go_on(w);
        w.session.feedback_off = [false; 2];
    }
}

/// 0x49f080: the race runs again; without vibration, which only CONTINUE switches on.
///
/// The original asks for the kind of game: in a network race that was stopped by the focus it then takes the pause back that it never told, and leaves the time
/// standing for good (seen live; `deviations.md`).
fn go_on(w: &mut World) {
    if w.network.paused {
        return multiplayer::resume(w);
    }
    w.session.paused = 0;
    set_time_scale(w, 1.0);
    w.flow.stage = stage::RACE;
    // 0x49f0c4, 0x49f0c9
    w.output.sounds.extend([SoundEvent::MusicResume, SoundEvent::ResumeAll]);
}

/// 0x4f8ee0: 0 stops the time, 1 is normal. The next tick sets its length from the frame table; until then it is the measured one, with the longest substep.
pub fn set_time_scale(w: &mut World, scale: f32) {
    let scale = scale.clamp(0.0, 100.0);
    w.clock.time_scale = scale;
    let (tick, substep) = if scale == 0.0 {
        (0.0, 0.0)
    } else {
        (w.clock.frame_dt, (Real::ONE / Real::int(MIN_RATE)).s())
    };
    w.clock.set_tick(tick);
    w.clock.set_substep(substep);
    if scale == 0.0 {
        // 0x4f8d50: no force for each human. It counts for the mean that the device gets
        let humans = w.flow.race.humans.clamp(0, 2) as u8;
        w.output.wheel_forces.extend((0..humans).map(|player| (player, 0.0)));
    }
}

/// 0x4f90f0: ticks in a pass of the main loop. None while the race stands still.
pub fn passes(time_scale: f32) -> i32 {
    if 0.0 < time_scale && time_scale < 1.0 {
        1
    } else {
        r(time_scale).to_i32()
    }
}

/// Message 5 of the pause menu: END RACE, also EXIT REPLAY (0x49f050, 0x4f0530). The race ends in the next tick.
pub fn request_end(w: &mut World) {
    if w.session.paused != 0 {
        go_on(w);
    }
    modes::end(w);
}

/// The mode's result callback before a RESTART (0x49d9d7): fills `flow.results`. The race is made again after it.
pub fn write_results(w: &mut World) {
    modes::write_results(w);
}
