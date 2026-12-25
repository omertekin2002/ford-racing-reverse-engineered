//! Cameras stored in model files: their pose at a time (`camera.md` 7.1).

use crate::data::CameraRecord;
use fr3_base::num::sin_cos;
use fr3_base::{Mat, Real, Vec3, r, vec3};

/// 0x54a744.
const RADIANS: f32 = 0.017_453_292;
/// 0x54aa2c.
const THIRD: f32 = 0.333_333_34;
/// Slope of a tangent without extent in time (0x437e80).
const STEEP: f32 = 5_729_578.0;
/// Width of the film, mm.
const FILM: f32 = 36.0;

impl CameraRecord {
    fn float(&self, word: usize) -> f32 {
        f32::from_bits(self.words[word])
    }

    /// It turns to the car; else it keeps the rotation of the record (+0x20).
    pub fn follows(&self) -> bool {
        self.words[2] != 0
    }

    /// The field of view depends on the distance of the car; else on the focal length (+0x24).
    pub fn zooms(&self) -> bool {
        self.words[3] != 0
    }

    /// Smallest and largest field of view, rad (+0x3c, +0x40).
    pub fn fov_range(&self) -> [f32; 2] {
        [self.float(9), self.float(10)]
    }

    /// Time of the last key (+0x5c; 0x43a5f0).
    pub fn duration(&self) -> f32 {
        let ends = self.curves.iter().filter_map(|(_, keys)| Some(keys.last()?[0]));
        ends.fold(0.0, f32::max)
    }

    /// 0x4380e0: position, axes and horizontal field of view in rad at time `t`.
    pub fn pose(&self, t: f32) -> (Mat, f32) {
        let mut v: [f32; 7] = std::array::from_fn(|i| self.float(15 + i));
        for (channel, keys) in &self.curves {
            if let Some(v) = v.get_mut(usize::from(*channel)) {
                *v = curve(keys, t);
            }
        }
        let [x, y, z, rx, ry, rz, focal] = v;
        let turned = Mat::from_yaw(f32::from_bits(0x4049_0fdb));
        let fov = if focal == 0.0 {
            0.0
        } else {
            (r(2.0) * (r(FILM) / (r(focal) * 2.0f32)).atan2(1.0f32)).s()
        };
        (turned.then(&rotation([rx, ry, rz], vec3(-x, y, z))), fov)
    }
}

/// 0x4350c0 with order 0: rotations in degrees about x, then y, then z.
fn rotation([x, y, z]: [f32; 3], pos: Vec3) -> Mat {
    let (sx, cx) = sin_cos((-(r(x) * RADIANS)).s());
    let (sy, cy) = sin_cos((-(r(y) * RADIANS)).s());
    let (sz, cz) = sin_cos((r(z) * RADIANS).s());
    let p = |a: f32, b: f32| (r(a) * b).s();
    let (sxsy, cxsy) = (p(sx, sy), p(cx, sy));
    Mat {
        right: vec3(p(cy, cz), -p(cy, sz), -sy),
        up: vec3(
            (r(p(cx, sz)) - r(sxsy) * cz).s(),
            (r(sxsy) * sz + p(cx, cz)).s(),
            -p(sx, cy),
        ),
        forward: vec3(
            (r(cxsy) * cz + p(sx, sz)).s(),
            (r(p(sx, cz)) - r(cxsy) * sz).s(),
            p(cx, cy),
        ),
        pos,
    }
}

/// 0x438030: value of a curve of keys (time, value, in x, in y, out x, out y). Before the first key the curve from
/// it to the second one goes on backwards, after the last it has the last one's value; a key without outgoing tangent keeps its value. No camera of the
/// game has a curve of the other, weighted kind.
fn curve(keys: &[[f32; 6]], t: f32) -> f32 {
    // 0x437fa0
    let next = keys.partition_point(|k| k[0] <= t).max(1);
    let Some(key) = keys.get(next - 1) else {
        return 0.0;
    };
    match keys.get(next) {
        Some(to) if key[4] != 0.0 || key[5] != 0.0 => {
            let [c3, c2, c1, c0] = cubic(key, to);
            let x = r(t) - key[0];
            (((x * c3 + c2) * x + c1) * x + c0).s()
        }
        _ => key[1],
    }
}

/// 0x43a0e8 .. 0x43a2ab and 0x437e80: the cubic from one key to the next, highest power first.
fn cubic(from: &[f32; 6], to: &[f32; 6]) -> [f32; 4] {
    let control = |i: usize| {
        [
            from[i],
            (r(from[4 + i]) * THIRD + from[i]).s(),
            (r(to[i]) - r(to[2 + i]) * THIRD).s(),
            to[i],
        ]
    };
    let (x, y) = (control(0), control(1));
    let slope = |a: usize, b: usize| {
        let run = (r(x[b]) - x[a]).s();
        if run == 0.0 {
            STEEP
        } else {
            ((r(y[b]) - y[a]) / run).s()
        }
    };
    let (start, end) = (slope(0, 1), slope(2, 3));
    let run = (r(x[3]) - x[0]).s();
    let run = r(if run.abs() < 1e-6 { 1.0 } else { run });
    let rise = r((r(y[3]) - y[0]).s());
    let (inverse, a, b) = (Real::ONE / (run * run), run * start, run * end);
    [
        ((a + b - rise - rise) * inverse / run).s(),
        ((rise + rise + rise - a - a - b) * inverse).s(),
        start,
        from[1],
    ]
}
