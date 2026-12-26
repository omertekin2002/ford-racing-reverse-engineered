//! Key-framed curves, object paths and skeletons of the scene files (modules `3djoint.c`, `3dcamera.c`).

use fr3_formats::scene::{SceneCamera, SceneNamedRecord, SceneRangeBand};

use fr3_base::num::{Real, product, r, sin_cos};

use super::math::M4;

/// 0x54aa2c. Numbers are chopped as on the original's x87: long curves drift by centimetres otherwise.
const THIRD: f32 = 0.333_333_34;

/// Shape of a curve between a key and the next one. The original also has Bezier pieces (0x437c40, 0x437dc0) for curves
/// whose first option has bit 0 set; no shipped file has such a curve.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Segment {
    /// The value of the key.
    Step,
    /// Cubic in the time since the key: c3, c2, c1, c0 (0x437e80, 0x437f70).
    Hermite([f32; 4]),
}

/// Which number of a pose a curve drives.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Channel {
    /// Position x, y, z.
    Position(usize),
    /// Angles 0..2 in degrees.
    Angle(usize),
    /// Zoom of a camera; objects ignore it.
    Zoom,
}

/// One curve.
#[derive(Clone, Debug, PartialEq)]
pub struct Curve {
    /// What it drives.
    pub channel: Channel,
    keys: Vec<(f32, f32, Segment)>,
}

impl Curve {
    /// 0x43a0e8..0x43a2ab: the keys of the file and the shape of each piece.
    fn new(band: &SceneRangeBand<'_>) -> Option<Self> {
        let channel = match band.option1 {
            c @ 0..=2 => Channel::Position(usize::from(c)),
            c @ 3..=5 => Channel::Angle(usize::from(c) - 3),
            6 => Channel::Zoom,
            _ => return None,
        };
        // time, value, incoming tangent (time, value), outgoing tangent (time, value)
        let raw: Vec<[f32; 6]> = band
            .ranges
            .iter()
            .map(|r| {
                let v = |i| r.values.get(i).unwrap_or(0.0);
                let [out_time, out_value] = r.trailing_words.map(f32::from_bits);
                [v(0), v(1), v(2), v(3), out_time, out_value]
            })
            .collect();
        let keys = (0..raw.len())
            .map(|i| {
                let k = raw[i];
                let segment = match raw.get(i + 1) {
                    None => Segment::Step,
                    Some(_) if k[4] == 0.0 && k[5] == 0.0 => Segment::Step,
                    Some(next) => {
                        let after = |x: f32, d: f32| (Real::from(d) * THIRD + x).s();
                        let before = |x: f32, d: f32| (Real::from(x) - Real::from(d) * THIRD).s();
                        let time = [k[0], after(k[0], k[4]), before(next[0], next[2]), next[0]];
                        let value = [k[1], after(k[1], k[5]), before(next[1], next[3]), next[1]];
                        hermite(time, value)
                    }
                };
                (k[0], k[1], segment)
            })
            .collect();
        Some(Self { channel, keys })
    }

    /// The value at a time (0x438030): the last key's after the end; before the first key (0x437fa0 finds it there too) its piece goes on backwards.
    pub fn at(&self, t: f32) -> f32 {
        let next = self.keys.partition_point(|k| k.0 <= t);
        let Some(&(start, value, segment)) = self.keys.get(next.saturating_sub(1)) else {
            return 0.0;
        };
        match segment {
            Segment::Step => value,
            Segment::Hermite(c) => cubic(c, Real::from(t) - start).s(),
        }
    }

    /// Time of the last key.
    pub fn end(&self) -> f32 {
        self.keys.last().map_or(0.0, |k| k.0)
    }
}

/// 0x437f70
fn cubic([c3, c2, c1, c0]: [f32; 4], x: Real) -> Real {
    ((x * c3 + c2) * x + c1) * x + c0
}

/// 0x437e80
fn hermite(x: [f32; 4], y: [f32; 4]) -> Segment {
    let slope = |a: usize, b: usize| {
        let run = (Real::from(x[b]) - x[a]).s();
        if run == 0.0 {
            5_729_578.0
        } else {
            ((Real::from(y[b]) - y[a]) / run).s()
        }
    };
    let (start, end) = (slope(0, 1), slope(2, 3));
    let mut dx = (Real::from(x[3]) - x[0]).s();
    if dx.abs() < 1e-6 {
        dx = 1.0;
    }
    let dy = (Real::from(y[3]) - y[0]).s();
    let dx = Real::from(dx);
    let (inverse, a, b) = (Real::from(1.0) / (dx * dx), dx * start, dx * end);
    let dy = Real::from(dy);
    Segment::Hermite([
        ((a + b - dy - dy) * inverse / dx).s(),
        ((dy + dy + dy - a - a - b) * inverse).s(),
        start,
        y[0],
    ])
}

/// The curves of one object, joint or camera.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Animation {
    /// Curves in file order.
    pub curves: Vec<Curve>,
}

impl Animation {
    /// From an animation group of the file.
    pub fn new(bands: &[SceneRangeBand<'_>]) -> Self {
        Self {
            curves: bands.iter().filter_map(Curve::new).collect(),
        }
    }

    /// Time of the last key of any curve, at least 0.
    pub fn length(&self) -> f32 {
        self.curves.iter().map(Curve::end).fold(0.0, f32::max)
    }

    fn apply(&self, t: f32, position: &mut [f32; 3], angles: &mut [f32; 3]) {
        for curve in &self.curves {
            match curve.channel {
                Channel::Position(i) => position[i] = curve.at(t),
                Channel::Angle(i) => angles[i] = curve.at(t),
                Channel::Zoom => {}
            }
        }
    }
}

/// Rotation about three axes in the order that the exporter wrote down, angles in degrees; the position has its x
/// mirrored (0x4350c0).
pub fn joint_matrix(order: u8, angles: [f32; 3], position: [f32; 3]) -> M4 {
    let radians = angles.map(|a| r(a) * 0.017_453_292f32);
    let (s1, c1) = sin_cos((-radians[0]).s());
    let (s2, c2) = sin_cos((-radians[1]).s());
    let (s3, c3) = sin_cos(radians[2].s());
    let of = |a: f32, b: f32| product(a, b).s();
    let (ss12, sc12, cs12, cc12) = (of(s1, s2), of(s1, c2), of(c1, s2), of(c1, c2));
    let (ss13, sc13, cs13, cc13) = (of(s1, s3), of(s1, c3), of(c1, s3), of(c1, c3));
    let (ss23, sc23, cs23, cc23) = (of(s2, s3), of(s2, c3), of(c2, s3), of(c2, c3));
    // a + b * c, a - b * c
    let plus = |a: f32, b: f32, c: f32| (product(b, c) + a).s();
    let minus = |a: f32, b: f32, c: f32| (r(a) - product(b, c)).s();
    let rows = match order {
        1 => [
            [cc23, minus(-ss12, s3, cc12), minus(-cs12, sc12, -s3)],
            [s3, cc13, -sc13],
            [sc23, minus(sc12, cs12, s3), plus(cc12, ss12, s3)],
        ],
        2 => [
            [plus(cc23, ss12, s3), -cs13, minus(-sc23, sc12, -s3)],
            [minus(cs23, ss12, c3), cc13, minus(-ss23, sc12, c3)],
            [cs12, s1, cc12],
        ],
        3 => [
            [cc23, -s3, -sc23],
            [minus(-ss12, cc12, -s3), cc13, minus(-sc12, cs12, s3)],
            [plus(cs12, sc12, s3), sc13, minus(cc12, ss12, s3)],
        ],
        4 => [
            [minus(cc23, ss12, s3), minus(-cs23, ss12, c3), -cs12],
            [cs13, cc13, -s1],
            [plus(sc23, sc12, s3), minus(-ss23, sc12, -c3), cc12],
        ],
        5 => [
            [cc23, minus(-cs13, ss12, c3), minus(ss13, cs12, c3)],
            [cs23, minus(cc13, ss12, s3), minus(-sc13, cs12, s3)],
            [s2, sc12, cc12],
        ],
        _ => [
            [cc23, -cs23, -s2],
            [minus(cs13, ss12, c3), plus(cc13, ss12, s3), -sc12],
            [plus(ss13, cs12, c3), minus(sc13, cs12, s3), cc12],
        ],
    };
    let mut m = M4::IDENTITY;
    for (to, row) in m.0.iter_mut().zip(rows) {
        to[..3].copy_from_slice(&row);
    }
    m.at([-position[0], position[1], position[2]])
}

/// 0x434750: the matrix of a joint at rest is mirrored in x: taken apart into angles, built again and turned round.
pub fn rest_inverse(rest: &M4) -> M4 {
    let m = |row: usize, column: usize| r(rest.0[row][column]);
    let [x, y, z] = rest.position();
    M4::from_angles(
        (-m(2, 0).atan2(m(2, 2))).s(),
        m(2, 1).asin().s(),
        (-(-m(0, 1)).atan2(m(1, 1))).s(),
        [-x, y, z],
    )
    .inverse()
}

/// A named path of a shape (0x68-byte records of the original): a camera or the movement of an object.
#[derive(Clone, Debug, PartialEq)]
pub struct Path {
    /// Name.
    pub name: String,
    /// Group of triangles that starts it, by its number in the file.
    pub trigger: Option<usize>,
    /// Curves.
    pub animation: Option<usize>,
    /// Position and angles where no curve drives them.
    pub position: [f32; 3],
    /// Degrees.
    pub angles: [f32; 3],
}

impl Path {
    /// From the file.
    pub fn new(record: &SceneNamedRecord<'_>) -> Self {
        let word = |i: usize| {
            u32::from_le_bytes(
                record.fields[i * 4..i * 4 + 4]
                    .try_into()
                    .expect("four bytes of the 88"),
            )
        };
        let float = |i| f32::from_bits(word(i));
        Self {
            name: record.name.to_owned(),
            trigger: (record.identifier & 0xffff != 0xffff).then_some((record.identifier & 0xffff) as usize),
            animation: (word(0) != u32::MAX).then_some(word(0) as usize),
            position: [float(15), float(16), float(17)],
            angles: [float(18), float(19), float(20)],
        }
    }

    /// Length in seconds.
    pub fn length(&self, animations: &[Animation]) -> f32 {
        self.animation
            .and_then(|a| animations.get(a))
            .map_or(0.0, Animation::length)
    }

    /// Pose of an object that follows it (0x438280).
    pub fn pose(&self, animations: &[Animation], t: f32) -> M4 {
        let (mut position, mut angles) = (self.position, self.angles);
        if let Some(animation) = self.animation.and_then(|a| animations.get(a)) {
            animation.apply(t, &mut position, &mut angles);
        }
        const TURN: M4 = M4([
            [-1.0, 0.0, 0.0, 0.0],
            [0.0, 1.0, 0.0, 0.0],
            [0.0, 0.0, -1.0, 0.0],
            [0.0, 0.0, 0.0, 1.0],
        ]);
        TURN.then(&joint_matrix(0, angles, position))
    }
}

/// A joint of a skeleton (0xa0-byte records of the original).
#[derive(Clone, Debug, PartialEq)]
pub struct Joint {
    /// Place in the palette.
    pub index: usize,
    order: u8,
    animation: Option<usize>,
    /// From the model to the joint at rest.
    unbind: M4,
    /// Turn of the joint itself; its position at rest.
    base: M4,
    position: [f32; 3],
    /// Joints that hang on this one.
    pub children: Vec<Joint>,
}

impl Joint {
    /// 0x43a7b0
    pub fn new(record: &SceneCamera<'_>) -> Self {
        let word =
            |i: usize| u32::from_le_bytes(record.raw[i * 4..i * 4 + 4].try_into().expect("four bytes of the 108"));
        let float = |i| f32::from_bits(word(i));
        let order = (word(0) >> 1 & 0xf) as u8;
        let row = |i: usize| [float(i), float(i + 1), float(i + 2), 0.0];
        let rest = M4([row(5), row(9), row(13), [float(17), float(18), float(19), 1.0]]);
        Self {
            index: word(1) as usize,
            order,
            animation: (word(4) != u32::MAX).then_some(word(4) as usize),
            unbind: rest_inverse(&rest),
            base: joint_matrix(order, [float(24), float(25), float(26)], [0.0; 3]),
            position: [float(21), float(22), float(23)],
            children: record.children.iter().map(Self::new).collect(),
        }
    }

    /// Number of palette places that this joint and its children need.
    pub fn palette_len(&self) -> usize {
        self.children
            .iter()
            .map(Self::palette_len)
            .fold(self.index + 1, usize::max)
    }

    /// 0x434ec0
    fn local(&self, animations: &[Animation], t: f32) -> M4 {
        let (mut position, mut angles) = (self.position, [0.0; 3]);
        if let Some(animation) = self.animation.and_then(|a| animations.get(a)) {
            animation.apply(t, &mut position, &mut angles);
        }
        let base = self.base.at([-position[0], position[1], position[2]]);
        joint_matrix(self.order, angles, [0.0; 3]).then(&base)
    }

    /// Writes the matrices of this joint and its children into the palette (0x4347d0, 0x434c20).
    pub fn pose(&self, animations: &[Animation], t: f32, parent: Option<&M4>, palette: &mut [M4]) {
        let mut pose = self.local(animations, t);
        if let Some(parent) = parent {
            pose = pose.then(parent);
        }
        for child in &self.children {
            child.pose(animations, t, Some(&pose), palette);
        }
        if let Some(cell) = palette.get_mut(self.index) {
            *cell = self.unbind.then(&pose);
        }
    }

    /// Time of the last key of the curves of this joint alone. The original takes the length of an animation from the
    /// roots only (0x434690).
    pub fn length(&self, animations: &[Animation]) -> f32 {
        self.animation
            .and_then(|a| animations.get(a))
            .map_or(0.0, Animation::length)
    }
}
