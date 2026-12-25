//! What the original computes from the ground when it loads a track line (`track-progress.md` 1). Owner: sim-track.

use super::ground::{Geometry, Ground};
use super::line;
use crate::world::TrackLine;
use fr3_base::{Real, Vec3, r};
use fr3_formats::data::tracks::Line;

/// 0x527c10: puts the points of a line file on the ground, and 0x529e10.
pub fn on_ground(file: Line, geometry: &Geometry) -> TrackLine {
    let mut ground = Shared {
        geometry,
        last: Ground::default(),
    };
    let mut points = file.points;
    for p in &mut points {
        p.y = ground.height(**p);
    }
    let mut line = TrackLine {
        points,
        sides: file.sides,
        tangents: file.tangents,
        u: file.u,
        width: file.width,
        line: file.line,
        radius: file.radius,
        camber: Vec::new(),
        spacing: file.spacing,
        count: file.count,
        length: file.length,
        inverse_length: file.inverse_length,
        n: file.n,
    };
    line.camber = camber(&line, &mut ground);
    line
}

/// Ground queries without a cache of the caller's own: they all share one (0x897140), so where there is no ground the height is that of the query before.
struct Shared<'a> {
    geometry: &'a Geometry,
    last: Ground,
}

impl Shared<'_> {
    fn height(&mut self, p: Vec3) -> f32 {
        self.last = self.geometry.query(p.x, p.z, &self.last);
        self.last.height
    }
}

/// 0x529e10: slope across the road at each node, rad, from the heights of its two edges. The edges of node k are taken at its lap fraction, but on
/// the spline of the segment before it, so where the fraction is rounded up they are those of node k - 1.
fn camber(line: &TrackLine, ground: &mut Shared) -> Vec<f32> {
    let edge = |k: usize, u: f32, d: f32| line::at_offset_from(line, k.saturating_sub(1), u, d);
    (0..line.points.len())
        .map(|k| {
            let u = (r(line.spacing) * line.inverse_length * Real::int(k as i32))
                .s()
                .clamp(0.0, 1.0);
            let width = line.width[k];
            let right = ground.height(edge(k, u, (r(width) * 0.5f32).s()));
            let left = ground.height(edge(k, u, (-r(width) * 0.5f32).s()));
            let slope = (r(left) - right) / width;
            let slope = if slope < -1.0 { -1.0 } else { slope.s().min(1.0) };
            r(slope).asin().s()
        })
        .collect()
}
