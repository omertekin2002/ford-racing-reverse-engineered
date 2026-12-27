//! Vectors and matrices, each function with the original's operation order and stores.
//!
//! World and body axes: **x right, y up, z forward** (left-handed). A matrix is made of rows: row 0 = right, row 1 = up,
//! row 2 = forward, row 3 = position. A body vector `v` in world axes is `v * M`.
//!
//! The original keeps most points and vectors in 16-byte cells whose fourth number has no meaning; they are [`Vec3`]
//! here. [`Vec4`] is for the few real 4-vectors (spheres, quaternions).

use crate::num::{Real, mul_add_s, product, r, sin_cos};

/// Three stored numbers.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Vec3 {
    /// Right.
    pub x: f32,
    /// Up.
    pub y: f32,
    /// Forward.
    pub z: f32,
}

/// Four stored numbers.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Vec4 {
    /// First.
    pub x: f32,
    /// Second.
    pub y: f32,
    /// Third.
    pub z: f32,
    /// Fourth.
    pub w: f32,
}

/// Four rows of three: the fourth column of the original's 4x4 matrices is always (0, 0, 0, 1).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Mat {
    /// Row 0.
    pub right: Vec3,
    /// Row 1.
    pub up: Vec3,
    /// Row 2.
    pub forward: Vec3,
    /// Row 3.
    pub pos: Vec3,
}

/// Shorthand for [`Vec3::new`].
#[inline]
pub const fn vec3(x: f32, y: f32, z: f32) -> Vec3 {
    Vec3 { x, y, z }
}

impl Vec3 {
    /// The zero vector.
    pub const ZERO: Self = vec3(0.0, 0.0, 0.0);
    /// World up.
    pub const UP: Self = vec3(0.0, 1.0, 0.0);

    /// A vector from its three numbers.
    #[inline]
    pub const fn new(x: f32, y: f32, z: f32) -> Self {
        vec3(x, y, z)
    }

    /// Applies `f` to each component.
    #[inline]
    pub fn map(self, mut f: impl FnMut(f32) -> f32) -> Self {
        vec3(f(self.x), f(self.y), f(self.z))
    }

    /// Combines two vectors component by component.
    #[inline]
    pub fn zip(self, o: Self, mut f: impl FnMut(f32, f32) -> f32) -> Self {
        vec3(f(self.x, o.x), f(self.y, o.y), f(self.z, o.z))
    }

    /// Stored sum.
    #[inline]
    pub fn plus(self, o: Self) -> Self {
        self.zip(o, |a, b| (r(a) + b).s())
    }

    /// Stored difference.
    #[inline]
    pub fn minus(self, o: Self) -> Self {
        self.zip(o, |a, b| (r(a) - b).s())
    }

    /// Stored product with a stack value.
    #[inline]
    pub fn times(self, k: impl Into<Real>) -> Self {
        let k = k.into();
        self.map(|a| (a * k).s())
    }

    /// `self + d * k`, each component stored once.
    #[inline]
    pub fn plus_scaled(self, d: Self, k: impl Into<Real>) -> Self {
        let k = k.into();
        self.zip(d, |a, b| (b * k + a).s())
    }

    /// Sign change (exact).
    #[inline]
    pub fn negated(self) -> Self {
        self.map(|a| -a)
    }

    /// 0x42b8f0. The result stays on the stack; y is summed first.
    #[inline]
    pub fn dot(self, o: Self) -> Real {
        product(self.y, o.y) + product(self.x, o.x) + product(self.z, o.z)
    }

    /// Dot product of x and z only (0x42b910).
    #[inline]
    pub fn dot_xz(self, o: Self) -> Real {
        product(self.z, o.z) + product(self.x, o.x)
    }

    /// 0x42b950: the ordinary formula, `cross(a, b)`.
    #[inline]
    pub fn cross(self, o: Self) -> Self {
        vec3(
            (product(self.y, o.z) - product(o.y, self.z)).s(),
            (product(self.z, o.x) - product(o.z, self.x)).s(),
            (product(self.x, o.y) - product(o.x, self.y)).s(),
        )
    }

    /// Squared length, on the stack (0x42b8c0).
    #[inline]
    pub fn length_squared(self) -> Real {
        self.dot(self)
    }

    /// Length, on the stack (0x42b830).
    #[inline]
    pub fn length(self) -> Real {
        self.length_squared().sqrt()
    }

    /// 0x42b6d0: unit vector; the zero vector for a zero length. The length is stored, its reciprocal is not.
    pub fn unit(self) -> Self {
        self.unit_len(self.length().s())
    }

    /// 0x42b770: divides by a known length; the zero vector when it is not above 0.
    pub fn unit_len(self, len: f32) -> Self {
        if len > 0.0 { self.over(len) } else { Self::ZERO }
    }

    /// 0x42b740: divides by a length without a test.
    pub fn over(self, len: f32) -> Self {
        self.times(Real::ONE / len)
    }

    /// 0x42b690: unit vector with the length kept on the stack and without a test for zero.
    pub fn unit_fast(self) -> Self {
        self.times(Real::ONE / self.length())
    }

    /// Distance in space, on the stack (0x42ba30). x is summed first.
    pub fn distance(self, o: Self) -> Real {
        self.distance_squared(o).sqrt()
    }

    /// Squared distance (0x42bac0).
    pub fn distance_squared(self, o: Self) -> Real {
        let d = |a: f32, b: f32| (r(a) - b) * (r(a) - b);
        d(self.x, o.x) + d(self.y, o.y) + d(self.z, o.z)
    }

    /// Distance in the ground plane (0x42b9f0).
    pub fn distance_xz(self, o: Self) -> Real {
        self.distance_xz_squared(o).sqrt()
    }

    /// Squared distance in the ground plane (0x42ba80).
    pub fn distance_xz_squared(self, o: Self) -> Real {
        let d = |a: f32, b: f32| (r(a) - b) * (r(a) - b);
        d(self.x, o.x) + d(self.z, o.z)
    }

    /// 0x42b990: `(o - self) * t + self`.
    pub fn lerp(self, o: Self, t: f32) -> Self {
        self.zip(o, |a, b| ((r(b) - a) * t + a).s())
    }

    /// The horizontal unit vector (sin a, 0, cos a) (0x42b030).
    pub fn from_yaw(a: f32) -> Self {
        let (s, c) = sin_cos(a);
        vec3(s, 0.0, c)
    }

    /// The unit vector with this yaw and pitch (0x42afe0).
    pub fn from_yaw_pitch(yaw: f32, pitch: f32) -> Self {
        let ((sy, cy), (sp, cp)) = (sin_cos(yaw), sin_cos(pitch));
        vec3((r(cp) * sy).s(), sp, (r(cp) * cy).s())
    }

    /// Yaw `atan2(x, z)` and pitch `asin(y)` of a unit vector, y limited to -1..1 (0x42aec0).
    pub fn yaw_pitch(self) -> (f32, f32) {
        let y = self.y.clamp(-1.0, 1.0);
        (r(self.x).atan2(self.z).s(), r(y).asin().s())
    }
}

/// The four Hermite weights of the splines: of the two middle points and the two slopes (0x42b1a0).
pub fn hermite_weights(t: f32) -> [f32; 4] {
    let t2 = r(t) * t;
    let t3 = t2 * t;
    [
        (2.0 * t3 - t2 * 3.0 + 1.0).s(),
        (t2 * 3.0 + t3 * -2.0).s(),
        (t + (t3 - t2 * 2.0)).s(),
        (t3 - t2).s(),
    ]
}

/// Catmull-Rom interpolation of numbers between `p[1]` and `p[2]` (0x42b210).
pub fn catmull(p: [f32; 4], t: f32) -> f32 {
    let m1 = ((r(p[2]) - p[0]) * 0.5).s();
    let m2 = (0.5 * (r(p[3]) - p[1])).s();
    let w = hermite_weights(t);
    (r(p[1]) * w[0] + r(p[2]) * w[1] + r(m1) * w[2] + r(m2) * w[3]).s()
}

/// Catmull-Rom interpolation of points between `p[1]` and `p[2]` (0x42b320).
pub fn catmull3(p: [Vec3; 4], t: f32) -> Vec3 {
    let slope = |a: Vec3, b: Vec3| b.zip(a, |b, a| ((r(b) - a) * 0.5).s());
    let rows = Mat {
        right: p[1],
        up: p[2],
        forward: slope(p[0], p[2]),
        pos: slope(p[1], p[3]),
    };
    let w = hermite_weights(t);
    rows.combine(Vec4 {
        x: w[0],
        y: w[1],
        z: w[2],
        w: w[3],
    })
}

impl Default for Mat {
    fn default() -> Self {
        Self::IDENTITY
    }
}

impl Mat {
    /// 0x42c430.
    pub const IDENTITY: Self = Self {
        right: vec3(1.0, 0.0, 0.0),
        up: Vec3::UP,
        forward: vec3(0.0, 0.0, 1.0),
        pos: Vec3::ZERO,
    };
    /// 0x42c310.
    pub const ZERO: Self = Self {
        right: Vec3::ZERO,
        up: Vec3::ZERO,
        forward: Vec3::ZERO,
        pos: Vec3::ZERO,
    };

    /// Row 0, 1, 2 or 3.
    pub fn row(&self, i: usize) -> Vec3 {
        [self.right, self.up, self.forward, self.pos][i]
    }

    fn each_row(&self, f: impl Fn(Vec3) -> Vec3) -> Self {
        Self {
            right: f(self.right),
            up: f(self.up),
            forward: f(self.forward),
            pos: self.pos,
        }
    }

    /// Body to world: `v * M`, the position is not added (0x42c510).
    pub fn rotate(&self, v: Vec3) -> Vec3 {
        let f = |a: f32, b: f32, c: f32| {
            // (r(x) * a).s(), (r(y) * b + o).s(), (r(z) * c + o).s()
            let o = product(v.x, a).s();
            let o = mul_add_s(v.y, b, o);
            mul_add_s(v.z, c, o)
        };
        let (a, b, c) = (self.right, self.up, self.forward);
        vec3(f(a.x, b.x, c.x), f(a.y, b.y, c.y), f(a.z, b.z, c.z))
    }

    /// World to body: `M * v` (0x42c6d0).
    pub fn unrotate(&self, v: Vec3) -> Vec3 {
        self.transposed().rotate(v)
    }

    /// `v * M` with all four rows (0x42c5b0): with `w` = 1 a point from body to world.
    pub fn combine(&self, v: Vec4) -> Vec3 {
        self.rotate(vec3(v.x, v.y, v.z))
            .zip(self.pos, |o, p| mul_add_s(v.w, p, o))
    }

    /// A point from body to world, position included.
    pub fn point(&self, v: Vec3) -> Vec3 {
        self.combine(Vec4 {
            x: v.x,
            y: v.y,
            z: v.z,
            w: 1.0,
        })
    }

    /// The 3x3 part mirrored at its diagonal; the position is kept (0x42c4a0 for rotations).
    pub fn transposed(&self) -> Self {
        let (a, b, c) = (self.right, self.up, self.forward);
        Self {
            right: vec3(a.x, b.x, c.x),
            up: vec3(a.y, b.y, c.y),
            forward: vec3(a.z, b.z, c.z),
            pos: self.pos,
        }
    }

    /// 3x3 product `self * b` (0x42a6f0); the position stays that of `self`.
    pub fn times(&self, b: &Self) -> Self {
        self.each_row(|v| b.rotate(v))
    }

    /// 3x3 product with the transposed second matrix (0x42a720).
    pub fn times_transposed(&self, b: &Self) -> Self {
        self.times(&b.transposed())
    }

    /// 4x4 product `self * b` (0x42c880): first `self`, then `b`.
    pub fn then(&self, b: &Self) -> Self {
        // the last column of `self` is 0, but 0 times the position of `b` still decides the sign of a sum that is zero
        let none = b.pos.map(|p| (r(p) * 0.0).s());
        Self {
            pos: b.point(self.pos),
            ..self.each_row(|v| b.rotate(v).zip(none, |a, n| a + n))
        }
    }

    /// 0x42a770: forward is kept, up = forward x right, right = up x forward.
    pub fn orthonormalised(&self) -> Self {
        let forward = self.forward.unit();
        let up = forward.cross(self.right).unit();
        let right = up.cross(forward).unit();
        Self {
            right,
            up,
            forward,
            pos: self.pos,
        }
    }

    /// Inverse of the 3x3 part by cofactors (0x42c920). The determinant is not tested.
    pub fn inverse3(&self) -> Self {
        let (a, b, c) = (self.right, self.up, self.forward);
        let f = |p: f32, q: f32, u: f32, v: f32| (r(p) * q - r(u) * v).s();
        let c00 = f(b.y, c.z, b.z, c.y);
        let c01 = f(a.y, c.z, a.z, c.y);
        let c02 = f(a.y, b.z, a.z, b.y);
        let c10 = f(b.x, c.z, b.z, c.x);
        let c11 = f(a.x, c.z, a.z, c.x);
        let c12 = f(a.x, b.z, a.z, b.x);
        let c20 = f(b.x, c.y, b.y, c.x);
        let c21 = f(a.x, c.y, a.y, c.x);
        let c22 = f(a.x, b.y, a.y, b.x);
        let k = Real::ONE / (r(a.x) * c00 - r(b.x) * c01 + r(c.x) * c02);
        let m = |x: f32| (x * k).s();
        Self {
            right: vec3(m(c00), m(-c01), m(c02)),
            up: vec3(m(-c10), m(c11), m(-c12)),
            forward: vec3(m(c20), m(-c21), m(c22)),
            pos: self.pos,
        }
    }

    /// The matrix of a rotation speed: `dM/dt = skew(w) * M` (0x42cbb0).
    pub fn skew(w: Vec3) -> Self {
        Self {
            right: vec3(0.0, -w.z, w.y),
            up: vec3(w.z, 0.0, -w.x),
            forward: vec3(-w.y, w.x, 0.0),
            pos: Vec3::ZERO,
        }
    }

    /// Yaw `a`, pitch `b`, roll `c` and a position (0x42a410; without the position 0x42a0c0, where an
    /// angle of -0 also changes the sign of zeros in the result).
    pub fn from_angles(a: f32, b: f32, c: f32, pos: Vec3) -> Self {
        // an angle of -0 is taken as 0: the sine is not computed then
        let ((s1, c1), (s2, c2), (s3, c3)) = (sin_cos(a + 0.0), sin_cos(b + 0.0), sin_cos(c + 0.0));
        Self {
            right: vec3(
                (r(s3) * s1 * s2 + r(c3) * c1).s(),
                (r(-s3) * c2).s(),
                (r(s3) * c1 * s2 - r(c3) * s1).s(),
            ),
            up: vec3(
                (r(s3) * c1 - r(c3) * s1 * s2).s(),
                (r(c3) * c2).s(),
                (-(r(s3) * s1) - r(c3) * c1 * s2).s(),
            ),
            forward: vec3((r(c2) * s1).s(), s2, (r(c2) * c1).s()),
            pos,
        }
    }

    /// Yaw and pitch only (0x42a1b0).
    pub fn from_yaw_pitch(a: f32, b: f32) -> Self {
        let ((s1, c1), (s2, c2)) = (sin_cos(a), sin_cos(b));
        Self {
            right: vec3(c1, 0.0, -s1),
            up: vec3((-(r(s1) * s2)).s(), c2, (-(r(c1) * s2)).s()),
            forward: vec3((r(c2) * s1).s(), s2, (r(c2) * c1).s()),
            pos: Vec3::ZERO,
        }
    }

    /// Yaw only (0x42a260).
    pub fn from_yaw(a: f32) -> Self {
        let (s, c) = sin_cos(a);
        Self {
            right: vec3(c, 0.0, -s),
            up: Vec3::UP,
            forward: vec3(s, 0.0, c),
            pos: Vec3::ZERO,
        }
    }

    /// The basis whose forward axis is the unit vector `d`, turned by `roll` about it (0x42cb50, 0x42ca90).
    pub fn from_direction(d: Vec3, roll: f32, pos: Vec3) -> Self {
        Self::from_angles(r(d.x).atan2(d.z).s(), r(d.y).asin().s(), roll, pos)
    }

    /// Up along the ground normal `n`, forward in the vertical plane of the heading `a` (0x42a800). The identity when
    /// the ground is vertical.
    pub fn from_up_heading(n: Vec3, a: f32) -> Self {
        if r(n.y).abs() <= 1e-4f32 {
            return Self::IDENTITY;
        }
        let (s, c) = sin_cos(a);
        let forward = vec3(s, (-(r(n.x) * s + r(n.z) * c) / n.y).s(), c).unit_fast();
        Self {
            right: n.cross(forward),
            up: n,
            forward,
            pos: Vec3::ZERO,
        }
    }

    /// Rotation by `a` about the unit axis `u` (0x42cc40).
    pub fn from_axis_angle(u: Vec3, a: f32) -> Self {
        let (s, c) = sin_cos(a);
        let p = |x: f32, y: f32| (r(x) * y).s();
        let (xx, xy, xz) = (p(u.x, u.x), p(u.x, u.y), p(u.x, u.z));
        let (yz, yy, zz) = (p(u.y, u.z), p(u.y, u.y), p(u.z, u.z));
        let (xyc, xzc, yzc) = (p(xy, c), p(xz, c), p(yz, c));
        let diagonal = |q: f32| (r(q) + ((1.0 - r(q)) * c).s()).s();
        let zs = p(u.z, s);
        Self {
            right: vec3(diagonal(xx), (r(xy) - xyc - zs).s(), (r(xz) - xzc + r(u.y) * s).s()),
            up: vec3(
                (r((r(xy) - xyc).s()) + zs).s(),
                diagonal(yy),
                (r(yz) - yzc - r(u.x) * s).s(),
            ),
            forward: vec3(
                (r((r(xz) - xzc).s()) - r(u.y) * s).s(),
                (r(u.x) * s + (r(yz) - yzc)).s(),
                diagonal(zz),
            ),
            pos: Vec3::ZERO,
        }
    }

    /// The rotation of a quaternion (0x42a8b0), rows brought to unit length.
    pub fn from_quaternion(q: Vec4) -> Self {
        let p = |x: f32, y: f32| (r(x) * y).s();
        let (x2, y2, z2) = ((r(q.x) + q.x).s(), (r(q.y) + q.y).s(), (r(q.z) + q.z).s());
        let (xx, xy, xz) = (p(q.x, x2), p(q.x, y2), p(q.x, z2));
        let (yy, yz, zz) = (p(q.y, y2), p(q.y, z2), p(q.z, z2));
        let (wy, wz) = (p(q.w, y2), p(q.w, z2));
        let wx = r(q.w) * x2;
        Self {
            right: vec3((1.0 - (r(q.y) * y2 + zz)).s(), (r(xy) - wz).s(), (r(xz) + wy).s()).unit_fast(),
            up: vec3((r(xy) + wz).s(), (1.0 - (r(xx) + zz)).s(), (yz - wx).s()).unit_fast(),
            forward: vec3((r(xz) - wy).s(), (wx + yz).s(), (1.0 - (r(xx) + yy)).s()).unit_fast(),
            pos: Vec3::ZERO,
        }
    }

    /// The quaternion of a rotation (0x42aa00).
    pub fn to_quaternion(&self) -> Vec4 {
        let m = [self.right, self.up, self.forward].map(|v| [v.x, v.y, v.z]);
        let trace = (r(m[0][0]) + m[1][1] + m[2][2]).s();
        if trace > 0.0 {
            let q = (1.0 + r(trace)).sqrt();
            let k = 0.5 / q;
            let d = |a: f32, b: f32| ((r(a) - b).s() * k).s();
            return Vec4 {
                x: d(m[2][1], m[1][2]),
                y: d(m[0][2], m[2][0]),
                z: d(m[1][0], m[0][1]),
                w: (0.5 * q).s(),
            };
        }
        let mut i = usize::from(m[1][1] > m[0][0]);
        if m[2][2] > m[i][i] {
            i = 2;
        }
        let (j, k) = ((i + 1) % 3, (i + 2) % 3);
        let q = (r(m[i][i]) - (r(m[j][j]) + m[k][k]) + 1.0).sqrt();
        let mut s = q.s();
        let mut v = [0.0f32; 4];
        v[i] = (q * 0.5).s();
        if s != 0.0 {
            s = (0.5 / r(s)).s();
        }
        v[3] = ((r(m[k][j]) - m[j][k]) * s).s();
        v[j] = ((r(m[i][j]) + m[j][i]) * s).s();
        v[k] = (s * (r(m[i][k]) + m[k][i])).s();
        Vec4 {
            x: v[0],
            y: v[1],
            z: v[2],
            w: v[3],
        }
    }
}

impl Vec4 {
    /// Four-dimensional dot product (0x42b930).
    pub fn dot(self, o: Self) -> Real {
        r(self.y) * o.y + r(self.x) * o.x + r(self.z) * o.z + r(self.w) * o.w
    }

    /// Interpolation of quaternions (0x42b540). The result is not normalised.
    pub fn slerp(self, o: Self, t: f32) -> Self {
        let mut d = self.dot(o).s();
        let mut e = o;
        if d < 0.0 {
            d = -d;
            e = Self {
                x: -o.x,
                y: -o.y,
                z: -o.z,
                w: -o.w,
            };
        }
        let u = (1.0 - r(t)).s();
        let (a, b) = if 1.0 - r(d) > 1e-5f32 {
            let angle = r(d).acos();
            let k = 1.0 / angle.sin();
            (((r(u) * angle).sin() * k).s(), (k * (angle * t).sin()).s())
        } else {
            (u, t)
        };
        let f = |p: f32, q: f32| (r(q) * b + (r(p) * a).s()).s();
        Self {
            x: f(self.x, e.x),
            y: f(self.y, e.y),
            z: f(self.z, e.z),
            w: f(self.w, e.w),
        }
    }
}
