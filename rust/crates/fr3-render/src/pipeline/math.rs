//! Matrices of the renderer: rows right, up, forward, translation; a vector is multiplied from the left. The arithmetic is that of the original (`fr3_base::num`), bit
//! for bit: on the ground near the camera a corner that is off by the last bit moves the texture by a visible step.

use fr3_base::num::{mul_add_s, product};
use fr3_base::{Mat, Vec3, Vec4, r};

/// A 4x4 matrix in the original's layout.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct M4(pub [[f32; 4]; 4]);

impl M4 {
    /// No change.
    pub const IDENTITY: Self = Self([
        [1.0, 0.0, 0.0, 0.0],
        [0.0, 1.0, 0.0, 0.0],
        [0.0, 0.0, 1.0, 0.0],
        [0.0, 0.0, 0.0, 1.0],
    ]);

    /// `self * other`: first `self`, then `other` (0x42c880).
    #[must_use]
    pub fn then(&self, other: &Self) -> Self {
        let mut out = [[0.0; 4]; 4];
        for (row, out) in self.0.iter().zip(&mut out) {
            for (c, out) in out.iter_mut().enumerate() {
                // 0x42c5b0 stores every partial sum
                let sum = product(row[0], other.0[0][c]).s();
                let sum = mul_add_s(row[1], other.0[1][c], sum);
                let sum = mul_add_s(row[2], other.0[2][c], sum);
                *out = mul_add_s(row[3], other.0[3][c], sum);
            }
        }
        Self(out)
    }

    /// Rows become columns (0x42c4a0): the form in which matrices go into constant registers.
    #[must_use]
    pub fn transpose(&self) -> [[f32; 4]; 4] {
        std::array::from_fn(|r| std::array::from_fn(|c| self.0[c][r]))
    }

    /// From three angles in radians and a position (0x42a410).
    pub fn from_angles(a: f32, b: f32, c: f32, position: [f32; 3]) -> Self {
        Self::from(&Mat::from_angles(a, b, c, vec3(position)))
    }

    /// The upper left 3x3 part and the position, without the last column.
    fn narrow(&self) -> Mat {
        let [right, up, forward, pos] = self.0.map(|[x, y, z, _]| Vec3::new(x, y, z));
        Mat {
            right,
            up,
            forward,
            pos,
        }
    }

    /// Position.
    pub fn position(&self) -> [f32; 3] {
        let [x, y, z, _] = self.0[3];
        [x, y, z]
    }

    /// The same axes at another place.
    #[must_use]
    pub fn at(&self, [x, y, z]: [f32; 3]) -> Self {
        let mut m = *self;
        m.0[3] = [x, y, z, 1.0];
        m
    }

    /// `p * self` with translation (0x42c5b0).
    pub fn transform(&self, p: [f32; 3]) -> [f32; 3] {
        let [x, y, z] = p;
        array(self.narrow().combine(Vec4 { x, y, z, w: 1.0 }))
    }

    /// `v * self` without translation (0x42c510).
    pub fn rotate(&self, v: [f32; 3]) -> [f32; 3] {
        array(self.narrow().rotate(vec3(v)))
    }

    /// `v` in the axes of this matrix: the dot products with its rows (0x42c6d0).
    pub fn rotate_back(&self, v: [f32; 3]) -> [f32; 3] {
        array(self.narrow().unrotate(vec3(v)))
    }

    /// Inverse of a matrix of any scale (0x435470).
    #[must_use]
    pub fn inverse(&self) -> Self {
        let m = self.0.map(|row| row.map(f64::from));
        let cofactor = |r: usize, c: usize| {
            let (r1, r2) = ((r + 1) % 3, (r + 2) % 3);
            let (c1, c2) = ((c + 1) % 3, (c + 2) % 3);
            m[r1][c1] * m[r2][c2] - m[r1][c2] * m[r2][c1]
        };
        let det: f64 = (0..3).map(|c| m[0][c] * cofactor(0, c)).sum();
        let mut out = [[0.0f64; 4]; 4];
        for (r, row) in out.iter_mut().enumerate().take(3) {
            for (c, cell) in row.iter_mut().enumerate().take(3) {
                *cell = cofactor(c, r) / det;
            }
        }
        for c in 0..3 {
            out[3][c] = -(0..3).map(|i| m[3][i] * out[i][c]).sum::<f64>();
        }
        out[3][3] = 1.0;
        Self(out.map(|row| row.map(|x| x as f32)))
    }
}

impl From<&Mat> for M4 {
    fn from(m: &Mat) -> Self {
        let row = |v: Vec3, w| [v.x, v.y, v.z, w];
        Self([row(m.right, 0.0), row(m.up, 0.0), row(m.forward, 0.0), row(m.pos, 1.0)])
    }
}

fn vec3([x, y, z]: [f32; 3]) -> Vec3 {
    Vec3::new(x, y, z)
}

fn array(v: Vec3) -> [f32; 3] {
    [v.x, v.y, v.z]
}

/// Dot product (0x42b8f0).
pub fn dot(a: [f32; 3], b: [f32; 3]) -> f32 {
    vec3(a).dot(vec3(b)).s()
}

/// Cross product (0x42b950).
pub fn cross(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    array(vec3(a).cross(vec3(b)))
}

/// Difference.
pub fn sub(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    std::array::from_fn(|i| (r(a[i]) - b[i]).s())
}

/// Length (0x42b830).
pub fn length(v: [f32; 3]) -> f32 {
    vec3(v).length().s()
}

/// Unit vector; zero stays zero (0x42b6d0).
pub fn normalise(v: [f32; 3]) -> [f32; 3] {
    array(vec3(v).unit())
}
