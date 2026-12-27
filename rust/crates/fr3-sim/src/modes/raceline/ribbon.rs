//! The racing line drawn on the road (`modes-special.md` 4.1): where its vertices are and how they are coloured.

use crate::collision::props::nearest;
use crate::track::ground::{Geometry, Ground};
use crate::track::line;
use crate::world::TrackLine;
use fr3_api::draw::EffectVertex;
use fr3_base::num::clamp;
use fr3_base::{Real, Vec3, r, vec3};

/// Segments per metre: one in ten metres.
const DENSITY: f32 = 0.1;
/// Half the width, m.
const HALF: f32 = 0.3;
/// Height above the ground, m.
const HEIGHT: f32 = 0.08;
/// Most pieces of a segment.
const MOST: usize = 10;
/// Pieces by the cosine of the turn at the start of a segment: less than the number gives 10, 9 .. 2 pieces, for 40, 30, 20, 15, 10, 5, 4, 3 and 2 degrees.
const TURNS: [f32; 9] = [
    f32::from_bits(0x3f44_1b33),
    f32::from_bits(0x3f5d_b37d),
    f32::from_bits(0x3f70_8f86),
    f32::from_bits(0x3f77_4688),
    f32::from_bits(0x3f7c_1bda),
    f32::from_bits(0x3f7f_064f),
    f32::from_bits(0x3f7f_6018),
    f32::from_bits(0x3f7f_a58f),
    f32::from_bits(0x3f7f_d806),
];
/// The ground between the ends of a piece is looked at in so many places.
const LOOKS: i32 = 20;
/// Height of the straight line between the ends over the ground there, m.
const CHORD: f32 = 0.02;
/// The straight line is raised by this much more before it is compared, so that no road is ever too uneven (0x54cc30).
const RAISE: f32 = 5.0;
/// The line is seen so far ahead and behind, m.
const REACH: f32 = 140.0;
/// The picture is repeated so often on a segment.
const REPEAT: f32 = 4.0;

/// Both edges of the ribbon at a lap fraction.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Edge {
    /// The edge to the right of the line and that to the left.
    pub ends: [Vec3; 2],
    /// Lap fraction.
    pub u: f32,
}

/// The ribbon of a track.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Ribbon {
    /// The pieces of each segment.
    pub segments: Vec<Vec<Edge>>,
    /// Length of the lap, m.
    length: f32,
}

/// Ground queries that share the cache of the drawing code (0x897140): without ground the last height stays.
struct Heights<'a> {
    geometry: &'a Geometry,
    last: Ground,
}

impl Heights<'_> {
    fn at(&mut self, p: Vec3) -> f32 {
        self.last = self.geometry.query(p.x, p.z, &self.last);
        self.last.height
    }
}

impl Ribbon {
    /// 0x467f50.
    pub fn new(track: &TrackLine, geometry: &Geometry) -> Self {
        let mut ground = Heights {
            geometry,
            last: Ground::default(),
        };
        let count = (r(track.length) * DENSITY).to_i32();
        let share = Real::ONE / Real::int(count);
        let nodes: Vec<Vec3> = (0..count)
            .map(|i| {
                let p = line::beside(track, (Real::int(i) / Real::int(count)).s(), 0.0);
                vec3(p.x, ground.at(p), p.z)
            })
            .collect();
        let n = nodes.len();
        let start = |i: usize| (Real::int(i as i32) * share).s();
        let step = |pieces: usize| (r(share.s()) / Real::int(pieces as i32)).s();
        let pieces: Vec<usize> = (0..n)
            .map(|i| {
                let from = nodes[i].minus(nodes[(i + n - 1) % n]).unit();
                let to = nodes[(i + 1) % n].minus(nodes[i]).unit();
                let turn = from.dot(to).s();
                let mut pieces = MOST - TURNS.iter().take_while(|&&t| turn >= t).count();
                while pieces < MOST && uneven(track, &mut ground, start(i), step(pieces), pieces) {
                    pieces += 1;
                }
                pieces
            })
            .collect();
        let segments = pieces
            .into_iter()
            .enumerate()
            .map(|(i, pieces)| {
                let mut next = start(i);
                let mut edge = || {
                    let u = clamp(next, 0.0, 1.0);
                    next = (r(u) + step(pieces)).s();
                    let sides = [HALF, -HALF].map(|d| line::beside(track, u, d));
                    let ends = sides.map(|p| vec3(p.x, (r(ground.at(p)) + HEIGHT).s(), p.z));
                    Edge { ends, u }
                };
                (0..pieces).map(|_| edge()).collect()
            })
            .collect();
        Self {
            segments,
            length: track.length,
        }
    }

    /// Lap fraction from which a view shows the ribbon: that of the place of its car (0x529fa0), as the car is drawn.
    pub fn viewer(track: &TrackLine, car: Vec3) -> f32 {
        nearest(track, car)
    }

    /// 0x468b20: the part that is seen from lap fraction `u`, in `colour`. Each pair of vertices makes a quad with the next one; the texture `RACELINE` of
    /// `3DDATA/MISC`, multiplied by the colour, is added to the picture.
    pub fn visible(&self, u: f32, colour: u32) -> Vec<[EffectVertex; 2]> {
        let n = self.segments.len() as i32;
        if n == 0 {
            return Vec::new();
        }
        let d = (r(self.length) / Real::int(n)).s();
        let reach = r((r(REACH) / d).s()).to_i32() + 1;
        let first = (Real::int(n) * u).to_i32() - reach;
        let mut out = Vec::new();
        for k in 0..=2 * reach {
            if out.len() as i32 >= n {
                break;
            }
            let segment = &self.segments[(first + k).rem_euclid(n) as usize];
            let colour = shade(colour, self.brightness(segment[0].u, u));
            let pair = |edge: &Edge, v: f32| {
                [0, 1].map(|side| EffectVertex {
                    position: edge.ends[side],
                    colour,
                    uv: [side as f32, v],
                })
            };
            if k != 0 {
                out.push(pair(&segment[0], REPEAT));
            }
            let step = (r(REPEAT) / Real::int(segment.len() as i32)).s();
            let mut v = 0.0;
            for edge in segment {
                if out.len() as i32 >= n {
                    break;
                }
                out.push(pair(edge, v));
                v = (r(v) + step).s();
            }
        }
        out
    }

    /// 0x468890: 1 up to 100 m from the viewer, 0 from 140 m on.
    fn brightness(&self, u: f32, viewer: f32) -> f32 {
        let mut away = r(u) - viewer;
        if away.abs() > 0.5 {
            away = if viewer < u {
                r(u) - (Real::ONE + viewer)
            } else {
                Real::ONE + u - viewer
            };
        }
        let metres = (r(away.s()) * self.length).s().abs();
        let faded = clamp((r(metres) + -100.0f32).s(), 0.0, 40.0);
        (Real::ONE - r(faded) * 0.025f32).s()
    }
}

/// The ground between the ends of a piece is higher than the straight line between them.
fn uneven(track: &TrackLine, ground: &mut Heights, start: f32, step: f32, pieces: usize) -> bool {
    let mut next = start;
    for _ in 0..pieces {
        let u = clamp(next, 0.0, 1.0);
        next = (r(u) + step).s();
        let ends = [u, clamp(next, 0.0, 1.0)].map(|u| line::beside(track, u, 0.0));
        let [a, b] = ends.map(|p| vec3(p.x, (r(ground.at(p)) + CHORD).s(), p.z));
        for look in 0..LOOKS {
            let part = Real::int(look) * 0.05f32;
            let p = a.zip(b, |a, b| (r(((r(b) - a) * part).s()) + a).s());
            if ground.at(p) > (r(p.y) + RAISE).s() {
                return true;
            }
        }
    }
    false
}

/// 0x468820.
fn shade(colour: u32, brightness: f32) -> u32 {
    let [_, channels @ ..] = colour.to_be_bytes();
    let [red, green, blue] = channels.map(|c| (Real::int(c.into()) * brightness).to_i32() as u8);
    u32::from_be_bytes([0xff, red, green, blue])
}
