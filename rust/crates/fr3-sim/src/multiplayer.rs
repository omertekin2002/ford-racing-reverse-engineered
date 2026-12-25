//! Rules for two humans and for network cars (`multiplayer.md`). Owner: multiplayer.

use crate::world::{CarId, World};

/// 0x511fc0: power adjustment by distance, split screen only.
pub fn catch_up(w: &mut World) {
    let _ = w;
    todo!("multiplayer: 0x511fc0")
}

/// 0x4de110: opacity of network cars near the local one.
pub fn network_opacity(w: &mut World) {
    let _ = w;
    todo!("multiplayer: 0x4de110")
}

/// 0x4e0089..0x4e0188 of the car update: moves the car of another computer between its last two reports, drawn pose, flames and lights.
pub fn remote_car(w: &mut World, car: CarId) {
    let _ = (w, car);
    todo!("multiplayer: 0x4e0089")
}
