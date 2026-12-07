//! CAR.UI's turntable: the selected car, spinning, drawn in a viewport over the car page (`renderCarTurntable` and
//! `loadTurntableCar` in the TypeScript app).

use fr3_render::math::{from_euler_yxz, look_at_lh, perspective_lh};
use fr3_render::{CarInstance, Fog, ModelHandle, Renderer, SceneView};
use glam::Vec3;

/// Where the turntable renders, as a share of the window (`CAR_TURNTABLE_RECT`: x, y, width, height): right of
/// RATINGSWINDOW, below CARNAME and above MATRIXWINDOW's DARKPANEL.
pub const RECT: [f64; 4] = [0.45, 0.22, 0.53, 0.38];
/// Radians a second (`turntableAngle += dt * 0.6`).
pub const SPIN_RATE: f64 = 0.6;
/// `renderCarTurntable`'s vertical field of view.
const FOV: f32 = 1.13446;

/// The car on the turntable: what the menu asks for, the model on show (the last one loaded, until the next one is
/// in) and its angle.
#[derive(Default)]
pub struct Turntable {
    /// The car id and livery shown or being loaded.
    pub wanted: Option<(String, Option<String>)>,
    pub model: Option<ModelHandle>,
    pub angle: f64,
}

impl Turntable {
    /// Turns the car by `elapsed` seconds' worth (only while the car page shows).
    pub fn spin(&mut self, elapsed: f64) {
        self.angle = (self.angle + elapsed * SPIN_RATE) % std::f64::consts::TAU;
    }

    /// The viewport in pixels from the top left (`drawFrame`'s rounding of the rect).
    pub fn viewport(width: u32, height: u32) -> [u32; 4] {
        let (w, h) = (f64::from(width), f64::from(height));
        let x = (RECT[0] * w).round();
        let top = (RECT[1] * h).round();
        let right = (RECT[0] * w + RECT[2] * w).round();
        let bottom = (RECT[1] * h + RECT[3] * h).round();
        [
            x as u32,
            top as u32,
            (right - x).max(0.0) as u32,
            (bottom - top).max(0.0) as u32,
        ]
    }

    /// The camera and the car as `renderCarTurntable` places them: the camera above and behind the model's centre,
    /// far enough for its bounding sphere to fit, the car turned about its centre.
    pub fn scene(
        &self,
        renderer: &Renderer,
        model: ModelHandle,
        width: u32,
        height: u32,
    ) -> Option<(SceneView, CarInstance)> {
        let bounds = renderer.geometry(model).bounds;
        if !bounds.is_finite() {
            return None;
        }
        let rect_width = RECT[2] * f64::from(width);
        let rect_height = RECT[3] * f64::from(height);
        if rect_width <= 0.0 || rect_height <= 0.0 {
            return None;
        }
        let (min, max) = (bounds.min, bounds.max);
        let center = bounds.center();
        let size = max - min;
        let radius = (size.length() / 2.0).max(0.1);
        let aspect = (rect_width / rect_height) as f32;
        let half_angle = (FOV / 2.0).min(((FOV / 2.0).tan() * aspect).atan());
        let distance = radius * 1.1 / half_angle.sin();
        let eye = Vec3::new(center.x, center.y + 0.29 * distance, center.z - 0.957 * distance);
        let view = look_at_lh(eye, center, Vec3::Y);
        let mut transform = from_euler_yxz(self.angle as f32, 0.0, 0.0);
        let rotated = transform.transform_point3(center);
        transform.w_axis.x = center.x - rotated.x;
        transform.w_axis.z = center.z - rotated.z;
        let scene = SceneView {
            view,
            projection: perspective_lh(FOV, aspect, 0.05, distance + radius * 4.0),
            fog: Fog::default(),
        };
        let car = CarInstance {
            model,
            transform,
            wheel_speed: 0.0,
            wheel_spin: 0.0,
            steering: 0.0,
            headlights: false,
            braking: false,
            reversing: false,
            exhaust: false,
            paint_tint: [1.0; 3],
            ground_y: min.y,
        };
        Some((scene, car))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_viewport_rounds_like_draw_frame() {
        // 1280×681: x 576, top 149.82 → 150, right 1254.4 → 1254, bottom 408.6 → 409.
        assert_eq!(Turntable::viewport(1280, 681), [576, 150, 678, 259]);
        assert_eq!(Turntable::viewport(0, 0), [0, 0, 0, 0]);
    }

    #[test]
    fn the_angle_wraps() {
        let mut t = Turntable::default();
        t.spin(20.0);
        assert!((t.angle - (12.0 % std::f64::consts::TAU)).abs() < 1e-9);
    }
}
