//! The free camera of FR3AddOns (`addons-plugin.md` 11). It belongs to the pictures, not to the race: nothing in the simulation knows of it.
//!
//! The plugin is compiled for SSE: numbers here are plain `f32` operations, rounded to nearest; sines and the like are taken in `f64`.
//!
//! Once per pass of the input: [`FreeCamera::update`]. For every picture: [`FreeCamera::place`] on the view of player 1, after [`super::between`].

use fr3_api::draw::View;
use fr3_base::{Mat, Vec3, r};

/// P:10038bdc.
const RADIANS: f32 = f32::from_bits(0x3c8e_fa39);
/// Speeds, m/s: normal, with Shift, with Alt.
const SPEEDS: [f32; 3] = [28.0, 95.0, 7.0];
/// Radians per pixel of the mouse: 0.002 as the plugin reads it.
const MOUSE: f32 = f32::from_bits(0x3b03_126e);
/// Greatest pitch, degrees.
const MOST_PITCH: f32 = 88.0;
/// Degrees per second.
const ROLL_SPEED: f32 = 90.0;
/// Horizontal field of view, degrees: at the start, step of a key, smallest, largest.
const FOV: [f32; 4] = [90.0, 10.0, 10.0, 150.0];
/// Longest step, s.
const LONGEST_STEP: f32 = 0.1;

/// Its keys (the shipped ini), all as they are held; [`FreeCamera`] finds the presses.
#[allow(missing_docs)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Keys {
    /// F10.
    pub toggle: bool,
    /// F11.
    pub reset: bool,
    /// F9.
    pub hud: bool,
    /// F7.
    pub pause: bool,
    /// PageUp.
    pub wider: bool,
    /// PageDown.
    pub narrower: bool,
    /// Z, C, X.
    pub roll_left: bool,
    pub roll_right: bool,
    pub roll_reset: bool,
    /// W, S, A, D.
    pub forward: bool,
    pub back: bool,
    pub left: bool,
    pub right: bool,
    /// Q.
    pub up: bool,
    /// E or Ctrl.
    pub down: bool,
    /// Shift.
    pub fast: bool,
    /// Alt.
    pub slow: bool,
}

/// What a pass gives it.
#[derive(Clone, Copy, Debug, Default)]
pub struct Input {
    /// Keys.
    pub keys: Keys,
    /// Way of the mouse since the last pass, pixels; zero when the window has not the focus.
    pub mouse: [f32; 2],
    /// Seconds since the last pass.
    pub seconds: f32,
    /// A race is loaded.
    pub in_race: bool,
}

/// What the caller has to do.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Outcome {
    /// F7: the race stands still (`true`, 0x4f8d90) or goes on (0x4f8da0): `session::set_time_scale` with 0 or 1.
    pub freeze: Option<bool>,
}

/// The free camera.
#[derive(Clone, Copy, Debug)]
pub struct FreeCamera {
    /// It films. The mouse pointer is hidden then.
    pub on: bool,
    /// F9 hides the HUD, with or without the camera.
    pub hud_hidden: bool,
    /// F7 stopped the race.
    pub frozen: bool,
    /// Horizontal field of view, degrees.
    pub fov: f32,
    /// It has taken the place of the game's camera.
    placed: bool,
    yaw: f32,
    pitch: f32,
    roll: f32,
    position: Vec3,
    /// -1 when the axis of the game's camera points the other way than ours.
    right_sign: f32,
    up_sign: f32,
    matrix: Mat,
    /// Keys as they were when they were asked for last.
    held: Keys,
}

impl Default for FreeCamera {
    fn default() -> Self {
        Self {
            on: false,
            hud_hidden: false,
            frozen: false,
            fov: FOV[0],
            placed: false,
            yaw: 0.0,
            pitch: 0.0,
            roll: 0.0,
            position: Vec3::ZERO,
            right_sign: 1.0,
            up_sign: 1.0,
            matrix: Mat::IDENTITY,
            held: Keys::default(),
        }
    }
}

/// P:1020: a key went down since it was asked for last. Most keys are asked for only while the camera films: one that is held when it begins to counts
/// as pressed then.
fn pressed(before: &mut bool, now: bool) -> bool {
    !std::mem::replace(before, now) && now
}

fn sin(a: f32) -> f32 {
    f64::from(a).sin() as f32
}

fn cos(a: f32) -> f32 {
    f64::from(a).cos() as f32
}

fn dot(a: Vec3, b: Vec3) -> f32 {
    a.y * b.y + a.x * b.x + a.z * b.z
}

impl FreeCamera {
    /// P:1ee0: keys and mouse of a pass.
    pub fn update(&mut self, input: &Input) -> Outcome {
        let mut outcome = Outcome::default();
        let keys = input.keys;
        let dt = input.seconds.clamp(0.0, LONGEST_STEP);
        let mut toggle = pressed(&mut self.held.toggle, keys.toggle);
        if pressed(&mut self.held.hud, keys.hud) {
            self.hud_hidden = !self.hud_hidden;
        }
        if pressed(&mut self.held.pause, keys.pause) && input.in_race {
            self.frozen = !self.frozen;
            outcome.freeze = Some(self.frozen);
            toggle |= self.frozen && !self.on;
        }
        if !input.in_race {
            // the end of a race switches it off
            if !self.on && toggle {
                return outcome;
            }
            toggle = self.on;
        }
        if toggle {
            (self.placed, self.on) = (false, !self.on);
        }
        if !self.on || !self.placed {
            return outcome;
        }
        if pressed(&mut self.held.reset, keys.reset) {
            self.placed = false;
            return outcome;
        }
        self.turn(&keys, input.mouse, dt);
        self.go(&keys, dt);
        self.build();
        outcome
    }

    fn turn(&mut self, keys: &Keys, mouse: [f32; 2], dt: f32) {
        self.yaw += mouse[0] * MOUSE;
        self.pitch -= mouse[1] * MOUSE;
        let most = MOST_PITCH * RADIANS;
        self.pitch = self.pitch.clamp(-most, most);
        if keys.roll_left {
            self.roll -= ROLL_SPEED * RADIANS * dt;
        }
        if keys.roll_right {
            self.roll += ROLL_SPEED * RADIANS * dt;
        }
        if pressed(&mut self.held.roll_reset, keys.roll_reset) {
            self.roll = 0.0;
        }
        let [_, step, least, most] = FOV;
        if pressed(&mut self.held.wider, keys.wider) {
            self.fov = (self.fov + step).min(most);
        }
        if pressed(&mut self.held.narrower, keys.narrower) {
            self.fov = (self.fov - step).max(least);
        }
    }

    fn go(&mut self, keys: &Keys, dt: f32) {
        let speed = SPEEDS[if keys.fast { 1 } else { 2 * usize::from(keys.slow) }];
        let way = |to: bool, back: bool| (f32::from(u8::from(to)) - f32::from(u8::from(back))) * speed * dt;
        let (along, across) = (way(keys.forward, keys.back), way(keys.right, keys.left));
        let rise = way(keys.up, keys.down);
        let (sin_yaw, cos_yaw, cos_pitch) = (sin(self.yaw), cos(self.yaw), cos(self.pitch));
        let ahead = [sin_yaw * cos_pitch, sin(self.pitch), cos_yaw * cos_pitch];
        let side = [self.right_sign * cos_yaw, -sin_yaw * self.right_sign];
        let p = &mut self.position;
        p.x += side[0] * across + ahead[0] * along;
        p.z += side[1] * across + ahead[2] * along;
        p.y = ahead[1] * along + across * 0.0 + p.y + rise;
    }

    /// P:1b50: the axes from yaw, pitch and roll.
    fn build(&mut self) {
        let (cos_pitch, cos_yaw, sin_yaw) = (cos(self.pitch), cos(self.yaw), sin(self.yaw));
        let forward = Vec3::new(sin_yaw * cos_pitch, sin(self.pitch), cos_yaw * cos_pitch);
        let mut side = [forward.z, -forward.x];
        let mut length = (side[0] * side[0] + side[1] * side[1]).sqrt();
        if length < 1e-6 {
            (side, length) = ([cos_yaw, -sin_yaw], 1.0);
        }
        let [x, z] = side.map(|v| v / length * self.right_sign);
        let up = [
            forward.y * z - forward.z * 0.0,
            forward.z * x - forward.x * z,
            forward.x * 0.0 - forward.y * x,
        ];
        let right = [x, 0.0 / length * self.right_sign, z];
        let up = up.map(|v| self.up_sign * v);
        let (c, s) = (cos(self.roll), sin(self.roll));
        let turned = |a: [f32; 3], b: [f32; 3], sign: f32| {
            let f = |i: usize| s * b[i] * sign + c * a[i];
            Vec3::new(f(0), f(1), f(2))
        };
        self.matrix = Mat {
            right: turned(right, up, 1.0),
            up: turned(up, right, -1.0),
            forward,
            pos: self.position,
        };
    }

    /// P:b6d0: takes the place of the game's camera at the first picture.
    fn take_place(&mut self, m: &Mat) {
        // the C library takes this one from the x87
        self.yaw = r(m.forward.x).atan2(m.forward.z).s();
        self.pitch = f64::from(m.forward.y.clamp(-1.0, 1.0)).asin() as f32;
        self.roll = 0.0;
        self.position = m.pos;
        (self.right_sign, self.up_sign) = (1.0, 1.0);
        self.build();
        if dot(self.matrix.right, m.right) < 0.0 {
            self.right_sign = -1.0;
        }
        self.build();
        if dot(self.matrix.up, m.up) < 0.0 {
            self.up_sign = -1.0;
        }
        self.build();
        self.placed = true;
    }

    /// Where it stands, once it has taken the place of the game's camera.
    pub fn matrix(&self) -> Option<&Mat> {
        (self.on && self.placed).then_some(&self.matrix)
    }

    /// Replaces the camera of player 1's view while it is on.
    pub fn place(&mut self, view: &mut View) {
        if !self.on || view.player != 0 {
            return;
        }
        if !self.placed {
            self.take_place(&view.camera);
        }
        view.mirrored = Some(view.camera);
        view.camera = self.matrix;
        view.free = Some(self.fov);
    }
}
