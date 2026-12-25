//! Rules for two humans and for network cars (`multiplayer.md`). Owner: multiplayer.

use crate::world::World;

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
