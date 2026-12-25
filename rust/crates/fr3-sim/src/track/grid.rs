//! Places on the starting grid (`track-progress.md` 6). Owner: sim-track.
//!
//! Which car starts how many metres before the line is decided with the race setup (`fr3_career::race_setup`, 0x5267d0); here
//! the metres become a place on the track line.

use super::line;
use crate::world::{CarId, TrackLine, World};
use fr3_base::num::wrap01;
use fr3_base::{Mat, r};

/// The cars on the grid point to the racing line this far ahead, m (0x55d428).
const LOOK_AHEAD: f32 = 15.0;

/// Start progress in laps of a place `metres` behind the line, a negative number (0x5268f0, 0x5267d0).
pub fn start_progress(line: &TrackLine, metres: f32) -> f32 {
    line::to_u(line, metres, false).s()
}

/// 0x4dea40: gives a new car its progress, and the direction in which it will stand: from the racing line to the racing line 15 m ahead, up or down
/// the slope as well. The position is still that of the racing line; the car model then puts the car beside it (0x50b1f0).
pub fn put(w: &mut World, car: CarId, progress: f32, lateral: f32) {
    let track = &w.line;
    let u = wrap01(progress);
    let offset = line::line_offset(track, u);
    let at = line::racing_line(track, u);
    let ahead = wrap01((r(LOOK_AHEAD) / track.length + u).s());
    let direction = line::racing_line(track, ahead).minus(at).unit();
    let c = &mut w.cars[car.i()];
    (c.progress, c.previous_progress) = (progress, progress);
    (c.u, c.previous_u) = (u, u);
    c.node = line::node(track, u) as i16;
    c.line_offset = offset;
    c.line_distance = (r(lateral) - offset).s();
    c.matrix = Mat::from_direction(direction, 0.0, at);
}
