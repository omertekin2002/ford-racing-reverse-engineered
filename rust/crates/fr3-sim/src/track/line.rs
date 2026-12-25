//! Sampling the track line (`track-progress.md` 2). Owner: sim-track.

use crate::world::TrackLine;
use fr3_base::Vec3;

/// 0x5284d0: the node whose segment holds lap fraction `u`.
pub fn node(line: &TrackLine, u: f32) -> usize {
    let _ = (line, u);
    todo!("sim-track: 0x5284d0")
}

/// 0x5293a0: point of the centre line.
pub fn centre(line: &TrackLine, u: f32) -> Vec3 {
    let _ = (line, u);
    todo!("sim-track: 0x5293a0")
}

/// 0x529640: unit vector to the right.
pub fn side(line: &TrackLine, u: f32) -> Vec3 {
    let _ = (line, u);
    todo!("sim-track: 0x529640")
}

/// 0x5296e0: unit vector along the road, from `side`.
pub fn forward(line: &TrackLine, u: f32) -> Vec3 {
    let _ = (line, u);
    todo!("sim-track: 0x5296e0")
}

/// 0x529440: point `d` metres to the right of the centre line.
pub fn at_offset(line: &TrackLine, u: f32, d: f32) -> Vec3 {
    let _ = (line, u, d);
    todo!("sim-track: 0x529440")
}

/// 0x5286d0: point of the racing line.
pub fn racing_line(line: &TrackLine, u: f32) -> Vec3 {
    let _ = (line, u);
    todo!("sim-track: 0x5286d0")
}

/// 0x529ae0: offset of the racing line, with its fault in the last segment.
pub fn line_offset(line: &TrackLine, u: f32) -> f32 {
    let _ = (line, u);
    todo!("sim-track: 0x529ae0")
}

/// 0x528950: point `d` metres to the right of the racing line; `limited` keeps it on the road.
pub fn line_plus(line: &TrackLine, u: f32, d: f32, limited: bool) -> Vec3 {
    let _ = (line, u, d, limited);
    todo!("sim-track: 0x528950")
}

/// 0x529350: unit vector across the racing line.
pub fn across(line: &TrackLine, u: f32) -> Vec3 {
    let _ = (line, u);
    todo!("sim-track: 0x529350")
}

/// 0x529d10: metres to lap fraction.
pub fn to_u(line: &TrackLine, metres: f32, wrap: bool) -> f32 {
    let _ = (line, metres, wrap);
    todo!("sim-track: 0x529d10")
}
