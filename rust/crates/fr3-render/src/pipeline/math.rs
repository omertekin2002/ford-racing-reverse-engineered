//! Matrices of the renderer: rows right, up, forward, translation; a vector is multiplied from the left. Products are
//! formed in double precision and stored as `f32`, which is as close to the original's x87 as a picture can show.

use fr3_base::Mat;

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
        Self(self.0.map(|row| {
            std::array::from_fn(|c| {
                (0..4)
                    .map(|i| f64::from(row[i]) * f64::from(other.0[i][c]))
                    .sum::<f64>() as f32
            })
        }))
    }

    /// Rows become columns (0x42c4a0): the form in which matrices go into constant registers.
    #[must_use]
    pub fn transpose(&self) -> [[f32; 4]; 4] {
        std::array::from_fn(|r| std::array::from_fn(|c| self.0[c][r]))
    }

    /// From three angles in radians and a position (0x42a410). An angle of 0 is exact.
    pub fn from_angles(a: f32, b: f32, c: f32, position: [f32; 3]) -> Self {
        let ((s1, c1), (s2, c2), (s3, c3)) = (f64::from(a).sin_cos(), f64::from(b).sin_cos(), f64::from(c).sin_cos());
        let [x, y, z] = position;
        Self([
            [
                (s3 * s1 * s2 + c3 * c1) as f32,
                (-s3 * c2) as f32,
                (s3 * c1 * s2 - c3 * s1) as f32,
                0.0,
            ],
            [
                (s3 * c1 - c3 * s1 * s2) as f32,
                (c3 * c2) as f32,
                (-(s3 * s1) - c3 * c1 * s2) as f32,
                0.0,
            ],
            [(c2 * s1) as f32, s2 as f32, (c2 * c1) as f32, 0.0],
            [x, y, z, 1.0],
        ])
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

    /// `p * self` with translation.
    pub fn transform(&self, p: [f32; 3]) -> [f32; 3] {
        let r = self.rotate(p);
        std::array::from_fn(|c| r[c] + self.0[3][c])
    }

    /// `v * self` without translation (0x42c510).
    pub fn rotate(&self, v: [f32; 3]) -> [f32; 3] {
        std::array::from_fn(|c| (0..3).map(|i| f64::from(v[i]) * f64::from(self.0[i][c])).sum::<f64>() as f32)
    }

    /// `v` in the axes of this matrix: the dot products with its rows (0x42c6d0).
    pub fn rotate_back(&self, v: [f32; 3]) -> [f32; 3] {
        std::array::from_fn(|r| dot(v, [self.0[r][0], self.0[r][1], self.0[r][2]]))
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
        let row = |v: fr3_base::Vec3, w| [v.x, v.y, v.z, w];
        Self([row(m.right, 0.0), row(m.up, 0.0), row(m.forward, 0.0), row(m.pos, 1.0)])
    }
}

/// Dot product.
pub fn dot(a: [f32; 3], b: [f32; 3]) -> f32 {
    (0..3).map(|i| f64::from(a[i]) * f64::from(b[i])).sum::<f64>() as f32
}

/// Cross product (0x42b950).
pub fn cross(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    let [ax, ay, az] = a.map(f64::from);
    let [bx, by, bz] = b.map(f64::from);
    [
        (ay * bz - az * by) as f32,
        (az * bx - ax * bz) as f32,
        (ax * by - ay * bx) as f32,
    ]
}

/// Difference.
pub fn sub(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    std::array::from_fn(|i| a[i] - b[i])
}

/// Length.
pub fn length(v: [f32; 3]) -> f32 {
    v.iter().map(|x| f64::from(*x) * f64::from(*x)).sum::<f64>().sqrt() as f32
}

/// Unit vector; zero stays zero.
pub fn normalise(v: [f32; 3]) -> [f32; 3] {
    let l = length(v);
    if l == 0.0 { v } else { v.map(|x| x / l) }
}
