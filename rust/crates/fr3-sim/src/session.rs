//! Pre-race timer, countdown, start and end of a race (`race-flow.md` 6, 8). Owner: sim-modes.

use crate::world::World;

/// 0x4ec900: the pre-race sequence; starts the countdown. The intro waits while
/// `w.speaking`.
pub fn update_timer(w: &mut World) {
    let _ = w;
    todo!("sim-modes: 0x4ec900")
}

/// 0x4ecb60: GO.
pub fn race_go(w: &mut World) {
    let _ = w;
    todo!("sim-modes: 0x4ecb60")
}

/// 0x49ee70: Enter during the intro.
pub fn skip_intro(w: &mut World) {
    let _ = w;
    todo!("sim-modes: 0x49ee70")
}

/// 0x49f120: after the mode's result callback: cars to the AI, TV cameras, race state 1.
pub fn end_race(w: &mut World) {
    let _ = w;
    todo!("sim-modes: 0x49f120")
}

/// Message 5 of the pause menu: END RACE, also EXIT REPLAY (0x49f050).
pub fn request_end(w: &mut World) {
    let _ = w;
    todo!("sim-modes: 0x49f050")
}

/// The mode's result callback before a RESTART (0x4f01a0): fills `flow.results`.
pub fn write_results(w: &mut World) {
    let _ = w;
    todo!("sim-modes: 0x4f01a0")
}
