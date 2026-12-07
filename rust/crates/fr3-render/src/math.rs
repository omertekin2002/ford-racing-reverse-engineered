//! The matrix helpers `engine/src/math/mat4.ts` gives the scene renderer, on `glam`'s column-major `f32` matrices.

use glam::{Mat3, Mat4, Quat, Vec3, Vec4};

/// `fromEulerYXZ`: yaw about Y, then pitch about X, then roll about Z.
pub fn from_euler_yxz(yaw: f32, pitch: f32, roll: f32) -> Mat4 {
    let (sy, cy) = yaw.sin_cos();
    let (sx, cx) = pitch.sin_cos();
    let (sz, cz) = roll.sin_cos();
    Mat4::from_cols(
        Vec4::new(cy * cz + sy * sx * sz, cx * sz, cy * sx * sz - sy * cz, 0.0),
        Vec4::new(sy * sx * cz - cy * sz, cx * cz, sy * sz + cy * sx * cz, 0.0),
        Vec4::new(sy * cx, -sx, cy * cx, 0.0),
        Vec4::W,
    )
}

/// `mat4FromQuatTranslation`: a physics body's pose (quaternion `[x, y, z, w]`).
pub fn from_quat_translation(rotation: [f64; 4], translation: [f64; 3]) -> Mat4 {
    let q = Quat::from_xyzw(
        rotation[0] as f32,
        rotation[1] as f32,
        rotation[2] as f32,
        rotation[3] as f32,
    );
    let t = Vec3::new(translation[0] as f32, translation[1] as f32, translation[2] as f32);
    let [x, y, z, w] = q.to_array();
    let (xx, xy, xz) = (2.0 * x * x, 2.0 * x * y, 2.0 * x * z);
    let (yy, yz, zz) = (2.0 * y * y, 2.0 * y * z, 2.0 * z * z);
    let (wx, wy, wz) = (2.0 * w * x, 2.0 * w * y, 2.0 * w * z);
    Mat4::from_cols(
        Vec4::new(1.0 - yy - zz, xy + wz, xz - wy, 0.0),
        Vec4::new(xy - wz, 1.0 - xx - zz, yz + wx, 0.0),
        Vec4::new(xz + wy, yz - wx, 1.0 - xx - yy, 0.0),
        t.extend(1.0),
    )
}

/// The determinant of the upper 3×3 (`matrixHandedness`): negative for a mirroring transform.
pub fn handedness(m: &Mat4) -> f32 {
    Mat3::from_mat4(*m).determinant()
}

/// `mat3NormalFromMat4`: the inverse transpose of the upper 3×3, or `None` when it is singular.
pub fn normal_matrix(m: &Mat4) -> Option<Mat3> {
    let a = m.x_axis.truncate();
    let b = m.y_axis.truncate();
    let c = m.z_axis.truncate();
    let n = b.cross(c);
    let det = a.dot(n);
    if !det.is_finite() || det == 0.0 {
        return None;
    }
    let scale = 1.0 / det;
    Some(Mat3::from_cols(n * scale, c.cross(a) * scale, a.cross(b) * scale))
}

/// `lookAtLH`: +X to the right and positive depth along `target - eye`.
pub fn look_at_lh(eye: Vec3, target: Vec3, up: Vec3) -> Mat4 {
    let mut f = target - eye;
    let length = f.length();
    f = if length == 0.0 { Vec3::Z } else { f / length };
    let mut r = up.cross(f);
    let mut right_length = r.length();
    if right_length <= 1e-8 * up.length() {
        // Use a world axis away from forward when up cannot define a right vector.
        r = if f.y.abs() < 0.9 {
            Vec3::new(f.z, 0.0, -f.x)
        } else {
            Vec3::new(0.0, -f.z, f.y)
        };
        right_length = r.length();
    }
    r /= right_length;
    let u = f.cross(r);
    Mat4::from_cols(
        Vec4::new(r.x, u.x, f.x, 0.0),
        Vec4::new(r.y, u.y, f.y, 0.0),
        Vec4::new(r.z, u.z, f.z, 0.0),
        Vec4::new(-r.dot(eye), -u.dot(eye), -f.dot(eye), 1.0),
    )
}

/// `perspectiveLH` with WebGPU's 0..1 clip depth (TypeScript's maps to WebGL's -1..1); `far` may be infinite.
pub fn perspective_lh(fov_y: f32, aspect: f32, near: f32, far: f32) -> Mat4 {
    let cot = 1.0 / (fov_y * 0.5).tan();
    let (z, w) = if far.is_infinite() {
        (1.0, -near)
    } else {
        (far / (far - near), -near * far / (far - near))
    };
    Mat4::from_cols(
        Vec4::new(cot / aspect, 0.0, 0.0, 0.0),
        Vec4::new(0.0, cot, 0.0, 0.0),
        Vec4::new(0.0, 0.0, z, 1.0),
        Vec4::new(0.0, 0.0, w, 0.0),
    )
}

/// The six clip planes of a view-projection matrix (WebGPU clip space: -w <= x, y <= w, 0 <= z <= w).
pub fn frustum_planes(m: &Mat4) -> [Vec4; 6] {
    let row = |i: usize| m.row(i);
    let (r0, r1, r2, r3) = (row(0), row(1), row(2), row(3));
    [r3 + r0, r3 - r0, r3 + r1, r3 - r1, r2, r3 - r2]
}

/// `outsideFrustum`: whether a box (centre in world space, half extents along `world`'s axes) is wholly outside a
/// plane.
pub fn outside_frustum(planes: &[Vec4; 6], world: &Mat4, center: Vec3, half: Vec3) -> bool {
    let (ax, ay, az) = (
        world.x_axis.truncate(),
        world.y_axis.truncate(),
        world.z_axis.truncate(),
    );
    planes.iter().any(|plane| {
        let n = plane.truncate();
        let distance = n.dot(center) + plane.w;
        let radius = n.dot(ax).abs() * half.x + n.dot(ay).abs() * half.y + n.dot(az).abs() * half.z;
        distance < -radius
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn look_at_puts_the_target_at_positive_depth() {
        let view = look_at_lh(Vec3::new(1.0, 2.0, 3.0), Vec3::new(1.0, 2.0, 10.0), Vec3::Y);
        let p = view.transform_point3(Vec3::new(1.0, 2.0, 10.0));
        assert!((p - Vec3::new(0.0, 0.0, 7.0)).length() < 1e-5);
        let right = view.transform_point3(Vec3::new(2.0, 2.0, 3.0));
        assert!(right.x > 0.0);
    }

    #[test]
    fn perspective_maps_near_and_far_to_zero_and_one() {
        let p = perspective_lh(1.0, 1.5, 0.5, 100.0);
        let near = p * Vec4::new(0.0, 0.0, 0.5, 1.0);
        let far = p * Vec4::new(0.0, 0.0, 100.0, 1.0);
        assert!((near.z / near.w).abs() < 1e-6);
        assert!((far.z / far.w - 1.0).abs() < 1e-6);
    }

    #[test]
    fn normal_matrix_is_the_inverse_transpose() {
        let m = Mat4::from_scale_rotation_translation(Vec3::new(2.0, 3.0, 4.0), Quat::from_rotation_y(0.7), Vec3::ONE);
        let expected = Mat3::from_mat4(m).inverse().transpose();
        let got = normal_matrix(&m).unwrap();
        assert!(got.abs_diff_eq(expected, 1e-5));
        assert!(normal_matrix(&Mat4::ZERO).is_none());
    }
}
