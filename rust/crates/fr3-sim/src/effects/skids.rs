//! Skid marks and dents (`effects.md` 5).

use super::wheels::Contact;
use crate::track::ground::Geometry;
use crate::world::effects::{Effects, STRIPS, SkidStrip, StripId, WheelEffects};
use fr3_base::mem::Field;
use fr3_base::rng::Lcg16;
use fr3_base::{Real, Vec3, r, vec3};

/// Kinds of marks.
pub const NONE: i32 = 0;
/// `TYRE_SKID`: black rubber.
pub const BLACK: i32 = 1;
/// `TYRE_DENT`: a groove, shaded.
pub const DENT: i32 = 2;

/// Seconds between two pairs of points.
const INTERVAL: f32 = 0.066_666_67;
/// Points of a full strip.
const POINTS: i32 = 16;
/// Height above the ground.
const LIFT: f32 = 0.02;

/// Kind of mark by surface id: when the tyre rolls, when it slides (0x8b0990, set by 0x5173a0).
const MARKS: [[i32; 2]; 45] = {
    const fn all(kind: i32, rolls: bool, slides: bool) -> [i32; 2] {
        [if rolls { kind } else { NONE }, if slides { kind } else { NONE }]
    }
    let mut t = [[NONE; 2]; 45];
    let black = [6, 7, 14, 15, 18, 19, 23, 33, 34, 35, 38, 39, 41, 43];
    let dent = [1, 3, 4, 9, 16, 22, 24, 27, 36, 37];
    let only_rolling = [2, 10, 11, 12, 17, 20, 25, 40];
    let only_sliding = [28, 29, 30];
    let mut i = 0;
    while i < black.len() {
        t[black[i]] = all(BLACK, false, true);
        i += 1;
    }
    i = 0;
    while i < dent.len() {
        t[dent[i]] = all(DENT, true, true);
        i += 1;
    }
    i = 0;
    while i < only_rolling.len() {
        t[only_rolling[i]] = all(DENT, true, false);
        i += 1;
    }
    i = 0;
    while i < only_sliding.len() {
        t[only_sliding[i]] = all(DENT, false, true);
        i += 1;
    }
    t
};

/// 0x46f030: the mark that a tyre leaves on a surface.
pub fn mark(surface: u8, sliding: bool) -> i32 {
    MARKS.get(surface as usize).map_or(NONE, |m| m[usize::from(sliding)])
}

/// Both edges of a mark, left edge of the picture first.
type Pair = [Vec3; 2];

/// 0x517e60: the mark of a wheel in this tick.
pub fn mark_ground(
    e: &mut Effects,
    geometry: &Geometry,
    rng: &mut Lcg16,
    dt: f32,
    wheel: &mut WheelEffects,
    c: &Contact,
    kind: i32,
) {
    if kind == NONE && wheel.skid == NONE {
        return;
    }
    let (part, shade) = if kind == DENT {
        (0.6, slope(c.direction, e.sun.direction.x, e.sun.direction.z))
    } else {
        (0.5, 0.5)
    };
    let half = (r(part) * c.width).s();
    let facing = c.direction.dot(c.basis.forward).abs().s();
    let normal = wheel.ground.ground.normal;
    let side = normal.cross(c.basis.right).cross(normal);
    let middle = vec3(c.position.x, (r(wheel.ground.ground.height) + LIFT).s(), c.position.z);
    let reach = r(half) * normal.y;
    let pair = [
        middle.plus_scaled(side, reach),
        middle.plus_scaled(side, r((-reach).s())),
    ];
    let mut pen = Pen {
        e,
        geometry,
        shade,
        pair,
        wheel,
    };
    if kind == NONE {
        pen.close();
    } else if kind != pen.wheel.skid {
        if pen.wheel.skid != NONE {
            pen.close();
        }
        pen.open(kind, colour(kind, c.ground));
    } else {
        let dark = if kind == BLACK {
            rng.unit() * 64.0f32 + 96.0f32
        } else {
            r(64.0)
        };
        pen.go_on((dark * facing).to_i32() as u8, dt);
    }
}

/// 0x519ac0: how far a groove looks to the light: v in the shading picture.
fn slope(direction: Vec3, light_x: f32, light_z: f32) -> f32 {
    let across = vec3(light_z, 0.0, -light_x).unit();
    (0.5f32 + vec3(direction.x, 0.0, direction.z).dot(across) * 0.5f32).s()
}

/// 0x519c80: black, or the ground halfway to white; A = 0.
fn colour(kind: i32, ground: u32) -> u32 {
    if kind != DENT {
        return 0;
    }
    let [_, red, green, blue] = ground.to_be_bytes().map(|c| c / 2 + 128);
    u32::from_be_bytes([0, red, green, blue])
}

/// What draws the strips of a wheel.
struct Pen<'a> {
    e: &'a mut Effects,
    geometry: &'a Geometry,
    /// v of the new points.
    shade: f32,
    pair: Pair,
    wheel: &'a mut WheelEffects,
}

impl Pen<'_> {
    /// 0x519b30: a new strip. Where the grid of the track has no cell there is none.
    fn open(&mut self, kind: i32, colour: u32) {
        self.wheel.skid_timer = 0.0;
        let [first, _] = self.pair;
        if !self.geometry.has_cell(first.x, first.z) {
            self.wheel.skid = NONE;
            return;
        }
        // 0x46f0a0, 0x46f360: the oldest strip is used again
        let next = self.e.next_strip;
        self.e.next_strip = if next + 1 == STRIPS as i32 { 0 } else { next + 1 };
        let id = StripId::new(next as usize);
        let strip = &mut self.e.strips[id.i()];
        *strip = SkidStrip {
            box_min: first,
            box_max: first,
            kind,
            colour,
            first_vertex: strip.first_vertex,
            ..SkidStrip::zero()
        };
        bounds(strip);
        self.wheel.strip = self.add(id, colour);
        self.wheel.skid = kind;
    }

    /// 0x519ba0: the mark fades out here.
    fn close(&mut self) {
        if let Some(id) = self.wheel.strip.take() {
            let colour = self.e.strips[id.i()].colour & 0x00ff_ffff;
            self.add(id, colour);
        }
        self.wheel.skid = NONE;
        self.wheel.skid_timer = 0.0;
    }

    /// 0x519bf0: the last pair moves along with the wheel until it is time for the next one.
    fn go_on(&mut self, alpha: u8, dt: f32) {
        let Some(id) = self.wheel.strip else { return };
        if self.wheel.skid_timer > 0.0 {
            self.move_last(id);
            self.wheel.skid_timer = (r(self.wheel.skid_timer) - dt).s();
            return;
        }
        self.wheel.skid_timer = INTERVAL;
        let colour = self.e.strips[id.i()].colour & 0x00ff_ffff | u32::from(alpha) << 24;
        self.wheel.strip = self.add(id, colour);
        if self.wheel.strip.is_none() {
            self.open(self.wheel.skid, colour);
        }
    }

    /// 0x46f130: another pair; `None` when the strip is full.
    fn add(&mut self, id: StripId, colour: u32) -> Option<StripId> {
        let strip = &mut self.e.strips[id.i()];
        if strip.points > POINTS - 2 {
            return None;
        }
        grow(strip, self.pair[0]);
        let at = (strip.first_vertex + strip.points) as usize;
        for (i, v) in self.e.strip_vertices[at..at + 2].iter_mut().enumerate() {
            v.position = self.pair[i];
            v.colour = colour;
            v.uv = [i as f32, self.shade];
        }
        strip.points += 2;
        (strip.points < POINTS).then_some(id)
    }

    /// 0x46f270.
    fn move_last(&mut self, id: StripId) {
        let strip = &mut self.e.strips[id.i()];
        grow(strip, self.pair[0]);
        let at = (strip.first_vertex + strip.points - 2) as usize;
        for (v, p) in self.e.strip_vertices[at..at + 2].iter_mut().zip(self.pair) {
            v.position = p;
        }
    }
}

/// The box of a strip only knows the first point of each pair.
fn grow(s: &mut SkidStrip, p: Vec3) {
    s.box_max = s.box_max.zip(p, |a, b| if a > b { a } else { b });
    s.box_min = s.box_min.zip(p, |a, b| if a < b { a } else { b });
    bounds(s);
}

/// 0x46f860: the sphere around the box.
fn bounds(s: &mut SkidStrip) {
    s.centre = s.box_min.zip(s.box_max, |a, b| ((r(a) + b) * 0.5f32).s());
    s.radius = s.centre.distance(s.box_max).s();
}

/// Strips without points, and the place of each in the list of vertices (0x46f050).
pub fn empty() -> Vec<SkidStrip> {
    (0..STRIPS)
        .map(|i| SkidStrip {
            first_vertex: i as i32 * POINTS,
            ..SkidStrip::zero()
        })
        .collect()
}

/// Marks fade between these distances from the eye, m (0x46f496): the renderer multiplies A by this factor.
pub fn fade(distance: f32) -> Real {
    1.0 - r(((r(distance) - 50.0f32) / 25.0f32).s()).clamp(0.0, 1.0)
}
