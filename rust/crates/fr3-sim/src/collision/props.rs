//! Movable props (`collision.md` 8). Owner: sim-collision.

use crate::world::{PropId, World};

/// 0x4d9de0 for every prop: pose of the awake ones, and every 5 s rest, reset or removal.
pub fn update(w: &mut World) {
    let _ = w;
    todo!("sim-collision: 0x4d9de0")
}

/// 0x505a00: cars against props at rest.
pub fn first_contacts(w: &mut World) {
    let _ = w;
    todo!("sim-collision: 0x505a00")
}

/// 0x4da7a0: puts a prop of a mode (cone) at a lap fraction and offset.
pub fn add_mode_prop(w: &mut World, name: &str, u: f32, lateral: f32) -> PropId {
    let _ = (w, name, u, lateral);
    todo!("sim-collision: 0x4da7a0")
}

/// 0x4da3a0: creates the props of the track file, and 0x4eaec0: sorts all props into the ten segments.
pub fn create(w: &mut World, models: &[crate::data::PropModel]) {
    let _ = (w, models);
    todo!("sim-collision: 0x4da3a0")
}
