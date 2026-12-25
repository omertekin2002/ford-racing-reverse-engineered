//! Sampling the track line (`track-progress.md` 2). Owner: sim-track.
//!
//! `u` is a lap fraction. The originals take the node of `u` as an argument, which every caller but the camber gets
//! from 0x5284d0 with the same `u`; here the functions look it up themselves.

use crate::world::TrackLine;
use fr3_base::num::wrap01;
use fr3_base::vec::{catmull, catmull3};
use fr3_base::{Real, Vec3, r, vec3};

/// Length of the piece whose direction [`across`] measures, 0x580768. Read as metres by the code, used as parts of a segment.
const ACROSS_STEP: f32 = 5.0;
/// Least step of [`across`], 0x58076c.
const ACROSS_LEAST: f32 = 0.001;
/// Distance of a limited [`line_plus`] from the road's edge, 0x580764.
const EDGE_MARGIN: f32 = -1.0;
/// Greatest offset of an unlimited [`line_plus`].
const WIDEST: f32 = 50.0;

/// 0x42b0c0: node `i` between its neighbours.
fn neighbours(line: &TrackLine, i: usize) -> [usize; 4] {
    let n = line.u.len();
    [(i + n - 1) % n, i, (i + 1) % n, (i + 2) % n]
}

/// Place of `u` between node `i` and the next, 0..=1.
fn place(line: &TrackLine, i: usize, u: f32) -> f32 {
    wrap01(((r(u) - line.u[i]) * line.count).s())
}

/// Spline through what `f` gives for the four nodes around segment `i`.
fn spline(line: &TrackLine, i: usize, u: f32, f: impl Fn(usize) -> Vec3) -> Vec3 {
    catmull3(neighbours(line, i).map(f), place(line, i, u))
}

/// Node `k` moved `d` metres to the right.
fn moved(line: &TrackLine, k: usize, d: f32) -> Vec3 {
    line.sides[k].times(d).plus(*line.points[k])
}

/// 0x5284d0: the node whose segment holds lap fraction `u`.
pub fn node(line: &TrackLine, u: f32) -> usize {
    // the original searches the same place by halves; the last node when `u` is not below it
    line.u.partition_point(|&v| v <= u).saturating_sub(1)
}

/// 0x5293a0: point of the centre line.
pub fn centre(line: &TrackLine, u: f32) -> Vec3 {
    spline(line, node(line, u), u, |k| *line.points[k])
}

/// 0x529640: unit vector to the right.
pub fn side(line: &TrackLine, u: f32) -> Vec3 {
    spline(line, node(line, u), u, |k| *line.sides[k]).unit()
}

/// 0x5296e0: unit vector along the road, from `side`.
pub fn forward(line: &TrackLine, u: f32) -> Vec3 {
    forward_in(line, node(line, u), u)
}

/// 0x5296e0 in the segment of node `i`. The progress of an entity (0x4d2770) gives its stored node, which is not always the one of its `u`: a prop
/// may lie before its node.
pub fn forward_in(line: &TrackLine, i: usize, u: f32) -> Vec3 {
    let s = spline(line, i, u, |k| *line.sides[k]).unit();
    vec3(s.z, s.y, -s.x)
}

/// 0x529440: point `d` metres to the right of the centre line.
pub fn at_offset(line: &TrackLine, u: f32, d: f32) -> Vec3 {
    at_offset_from(line, node(line, u), u, d)
}

/// 0x529440 with a node of the caller's choice.
pub(super) fn at_offset_from(line: &TrackLine, i: usize, u: f32, d: f32) -> Vec3 {
    spline(line, i, u, |k| moved(line, k, d))
}

/// 0x5286d0: point of the racing line.
pub fn racing_line(line: &TrackLine, u: f32) -> Vec3 {
    spline(line, node(line, u), u, |k| moved(line, k, line.line[k]))
}

/// 0x529ae0: offset of the racing line, with its fault in the last segment: the next node is at 0 there, not at 1, so the
/// place in the segment is a wrapped wrong value.
pub fn line_offset(line: &TrackLine, u: f32) -> f32 {
    let i = node(line, u);
    let nodes = neighbours(line, i);
    let from = line.u[i];
    let t = wrap01(((r(u) - from) / (r(line.u[nodes[2]]) - from)).s());
    catmull(nodes.map(|k| line.line[k]), t)
}

/// 0x528950: point `d` metres to the right of the racing line; `limited` keeps it on the road.
pub fn line_plus(line: &TrackLine, u: f32, d: f32, limited: bool) -> Vec3 {
    let i = node(line, u);
    let widest = if limited {
        (r(line.width[i]) * 0.5 + EDGE_MARGIN).s()
    } else {
        WIDEST
    };
    spline(line, i, u, |k| {
        let offset = r(line.line[k]) + d;
        let offset = if offset < -widest {
            -widest
        } else if offset.s() > widest {
            widest
        } else {
            offset.s()
        };
        moved(line, k, offset)
    })
}

/// 0x528d40: point `d` metres to the right of the racing line, without a limit; the offset of a node is not stored.
pub fn beside(line: &TrackLine, u: f32, d: f32) -> Vec3 {
    spline(line, node(line, u), u, |k| {
        line.sides[k].times(r(line.line[k]) + d).plus(*line.points[k])
    })
}

/// 0x529350: unit vector across the racing line, from its direction (0x528f70) at `u`.
pub fn across(line: &TrackLine, u: f32) -> Vec3 {
    let step = r(line.inverse_length) * ACROSS_STEP;
    let step = if step > ACROSS_LEAST { step.s() } else { ACROSS_LEAST };
    let i = node(line, u);
    let nodes = neighbours(line, i).map(|k| moved(line, k, line.line[k]));
    let last = (Real::ONE - step).s();
    let t = place(line, i, u);
    let (from, to) = if t >= last { (last, 1.0) } else { (t, (r(t) + step).s()) };
    let along = catmull3(nodes, to).minus(catmull3(nodes, from)).unit();
    vec3(along.z, along.y, -along.x)
}

/// 0x529d10: metres to lap fraction; `wrap` brings the metres into 0..=length first. The original leaves the quotient on the stack.
pub fn to_u(line: &TrackLine, mut metres: f32, wrap: bool) -> Real {
    if wrap {
        while metres > line.length {
            metres = (r(metres) - line.length).s();
        }
        while metres < 0.0 {
            metres = (r(metres) + line.length).s();
        }
    }
    r(metres) / line.length
}

/// 0x529c40: distance of `at` from the racing line in the ground plane, positive to the right.
pub fn distance_from_line(line: &TrackLine, u: f32, at: Vec3) -> f32 {
    let on_line = racing_line(line, u);
    let distance = at.distance_xz(on_line).s();
    if at.minus(on_line).dot(side(line, u)) < 0.0 {
        -distance
    } else {
        distance
    }
}
