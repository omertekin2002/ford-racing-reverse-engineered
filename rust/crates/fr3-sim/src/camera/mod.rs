//! Cameras, mountings, directors, TV mode (`camera.md`). Owner: sim-camera.

use crate::world::{CarId, World};
use fr3_api::draw::View;

/// 0x4e57a0 for every director, once per tick after the cars. The listener of 0x4e4ba0 is read by `sound`.
pub fn update_directors(w: &mut World) {
    let _ = w;
    todo!("sim-camera: 0x4e57a0")
}

/// 0x4ddfd0: publishes the opacity of cars near a camera.
pub fn fade_near_cars(w: &mut World) {
    let _ = w;
    todo!("sim-camera: 0x4ddfd0")
}

/// 0x4e3e60: directors, cameras, zones (0x4e3fa0).
pub fn create(w: &mut World, set: &crate::data::CameraSet) {
    let _ = (w, set);
    todo!("sim-camera: 0x4e3e60")
}

/// 0x4eb700: the intro and the driving camera after it.
pub fn play_intro(w: &mut World) {
    let _ = w;
    todo!("sim-camera: 0x4eb700")
}

/// 0x4e4a70: ends the running sequence.
pub fn end_sequence(w: &mut World, player: usize) {
    let _ = (w, player);
    todo!("sim-camera: 0x4e4a70")
}

/// 0x4eb7a0: every director is asked for group OUTRO, then for the cameras along the track (0x4e49b0), at the end of a race.
pub fn play_outro(w: &mut World) {
    let _ = w;
    todo!("sim-camera: 0x4eb7a0")
}

/// 0x4ebc60: only the views of this player's director stay on.
pub fn single_view(w: &mut World, player: usize) {
    let _ = (w, player);
    todo!("sim-camera: 0x4ebc60")
}

/// 0x4ebc00: TV mode of all directors.
pub fn set_tv_mode(w: &mut World, tv: bool, automatic_subject: bool) {
    let _ = (w, tv, automatic_subject);
    todo!("sim-camera: 0x4ebc00")
}

/// 0x4e4e40: another car; `transition` = the RELAY hand-over (0x4e3390).
pub fn set_subject(w: &mut World, player: usize, car: CarId, transition: bool) {
    let _ = (w, player, car, transition);
    todo!("sim-camera: 0x4e4e40")
}

/// 0x50cef0, last part: field of view after a good start. Called by the model step.
pub fn start_pulse(w: &mut World, car: CarId) {
    let _ = (w, car);
    todo!("sim-camera: 0x50cef0")
}

/// The views for the renderer (0x51a710).
pub fn views(w: &World) -> Vec<View> {
    let _ = w;
    todo!("sim-camera: 0x51a710")
}
