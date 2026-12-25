//! Key-framed curves, object paths and skeletons of the scene files (modules `3djoint.c`, `3dcamera.c`).

use fr3_formats::scene::{SceneCamera, SceneNamedRecord, SceneRangeBand};

use super::math::M4;

const THIRD: f32 = 0.333_333_34;

/// Shape of a curve between a key and the next one.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Segment {
    /// The value of the key.
    Step,
    /// Cubic in the time since the key: c3, c2, c1, c0 (0x437e80, 0x437f70).
    Hermite([f32; 4]),
    /// Cubic curves for time (0..1 between the keys) and value over a parameter (0x437c40, 0x437dc0).
    Bezier {
        /// The time is the parameter itself.
        even: bool,
        /// c3, c2, c1, c0 of the time.
        time: [f32; 4],
        /// c3, c2, c1, c0 of the value.
        value: [f32; 4],
    },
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
                        let time = [k[0], k[4] * THIRD + k[0], next[0] - THIRD * next[2], next[0]];
                        let value = [k[1], k[5] * THIRD + k[1], next[1] - THIRD * next[3], next[1]];
                        if band.option0 & 1 == 0 {
                            hermite(time, value)
                        } else {
                            bezier(time, value)
                        }
                    }
                };
                (k[0], k[1], segment)
            })
            .collect();
        Some(Self { channel, keys })
    }

    /// The value at a time: the first key's before it, the last key's after the end (0x438030).
    pub fn at(&self, t: f32) -> f32 {
        let next = self.keys.partition_point(|k| k.0 <= t);
        let Some(&(start, value, segment)) = self.keys.get(next.saturating_sub(1)) else {
            return 0.0;
        };
        if next == 0 {
            return value;
        }
        match segment {
            Segment::Step => value,
            Segment::Hermite(c) => cubic(c, t - start),
            Segment::Bezier { even, time, value } => {
                let end = self.keys.get(next).map_or(start, |k| k.0);
                let x = if end == start { 0.0 } else { (t - start) / (end - start) };
                cubic(value, if even { x } else { solve(time, x) })
            }
        }
    }

    /// Time of the last key.
    pub fn end(&self) -> f32 {
        self.keys.last().map_or(0.0, |k| k.0)
    }
}

fn cubic([c3, c2, c1, c0]: [f32; 4], x: f32) -> f32 {
    ((c3 * x + c2) * x + c1) * x + c0
}

/// 0x437e80
fn hermite(x: [f32; 4], y: [f32; 4]) -> Segment {
    let slope = |a: usize, b: usize| {
        if x[a] == x[b] {
            5_729_578.0
        } else {
            (y[b] - y[a]) / (x[b] - x[a])
        }
    };
    let (start, end) = (slope(0, 1), slope(2, 3));
    let mut dx = x[3] - x[0];
    if dx.abs() < 1e-5 {
        dx = 1.0;
    }
    let dy = y[3] - y[0];
    let (inverse, a, b) = (1.0 / (dx * dx), dx * start, dx * end);
    Segment::Hermite([
        (a + b - dy - dy) * inverse / dx,
        (dy + dy + dy - a - a - b) * inverse,
        start,
        y[0],
    ])
}

/// Power form of a Bezier curve (0x4374f0).
fn power(p: [f32; 4]) -> [f32; 4] {
    let first = p[1] - p[0];
    let second = p[2] - p[1] - first;
    [p[3] - p[2] - (p[2] - p[1]) - second, second * 3.0, first * 3.0, p[0]]
}

/// 0x437c40. The inner points are kept between the keys.
fn bezier(time: [f32; 4], value: [f32; 4]) -> Segment {
    let length = time[3] - time[0];
    if length == 0.0 {
        return Segment::Step;
    }
    let raw = [(time[1] - time[0]) / length, (time[2] - time[0]) / length];
    let inner = [raw[0].clamp(0.0, 1.0), raw[1].clamp(0.0, 1.0)];
    let mut value = value;
    if inner[0] != raw[0] && raw[0] != 0.0 {
        value[1] = (value[1] - value[0]) * inner[0] / raw[0] + value[0];
    }
    if inner[1] != raw[1] && raw[1] != 1.0 {
        value[2] = value[3] - (1.0 - inner[1]) * (value[3] - value[2]) / (1.0 - raw[1]);
    }
    Segment::Bezier {
        even: raw == [0.333_333_3, 0.666_666_7],
        time: power([0.0, inner[0], inner[1], 1.0]),
        value: power(value),
    }
}

/// The parameter in 0..1 at which a rising cubic reaches `x`.
fn solve(c: [f32; 4], x: f32) -> f32 {
    let (mut low, mut high) = (0.0f32, 1.0f32);
    for _ in 0..30 {
        let middle = (low + high) * 0.5;
        if cubic(c, middle) < x {
            low = middle;
        } else {
            high = middle;
        }
    }
    (low + high) * 0.5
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
    let radians = angles.map(|a| f64::from(a * 0.017_453_293));
    let (s1, c1) = (-radians[0]).sin_cos();
    let (s2, c2) = (-radians[1]).sin_cos();
    let (s3, c3) = radians[2].sin_cos();
    let rows = match order {
        1 => [
            [c2 * c3, -s3 * c1 * c2 - s1 * s2, s1 * c2 * s3 - c1 * s2],
            [s3, c1 * c3, -s1 * c3],
            [s2 * c3, s1 * c2 - c1 * s2 * s3, s1 * s2 * s3 + c1 * c2],
        ],
        2 => [
            [s1 * s2 * s3 + c2 * c3, -c1 * s3, s1 * c2 * s3 - s2 * c3],
            [c2 * s3 - s1 * s2 * c3, c1 * c3, -s2 * s3 - s1 * c2 * c3],
            [c1 * s2, s1, c1 * c2],
        ],
        3 => [
            [c2 * c3, -s3, -s2 * c3],
            [c1 * c2 * s3 - s1 * s2, c1 * c3, -c1 * s2 * s3 - s1 * c2],
            [s1 * c2 * s3 + c1 * s2, s1 * c3, c1 * c2 - s1 * s2 * s3],
        ],
        4 => [
            [c2 * c3 - s1 * s2 * s3, -c2 * s3 - s1 * s2 * c3, -c1 * s2],
            [c1 * s3, c1 * c3, -s1],
            [s1 * c2 * s3 + s2 * c3, s1 * c2 * c3 - s2 * s3, c1 * c2],
        ],
        5 => [
            [c2 * c3, -c1 * s3 - s1 * s2 * c3, s1 * s3 - c1 * s2 * c3],
            [c2 * s3, c1 * c3 - s1 * s2 * s3, -s1 * c3 - c1 * s2 * s3],
            [s2, s1 * c2, c1 * c2],
        ],
        _ => [
            [c2 * c3, -c2 * s3, -s2],
            [c1 * s3 - s1 * s2 * c3, s1 * s2 * s3 + c1 * c3, -s1 * c2],
            [c1 * s2 * c3 + s1 * s3, s1 * c3 - c1 * s2 * s3, c1 * c2],
        ],
    };
    let mut m = M4::IDENTITY;
    for (r, row) in rows.iter().enumerate() {
        for (c, x) in row.iter().enumerate() {
            m.0[r][c] = *x as f32;
        }
    }
    m.at([-position[0], position[1], position[2]])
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
        // The matrix at rest is mirrored in x: taken apart into angles and built again (0x434750).
        let m = |i: usize| f64::from(float(5 + i));
        let rest = M4::from_angles(
            -m(8).atan2(m(10)) as f32,
            m(9).asin() as f32,
            -(-m(1)).atan2(m(5)) as f32,
            [-float(17), float(18), float(19)],
        );
        Self {
            index: word(1) as usize,
            order,
            animation: (word(4) != u32::MAX).then_some(word(4) as usize),
            unbind: rest.inverse(),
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
