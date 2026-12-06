//! The race camera: a port of `CameraController` from `engine/src/game/cameraController.ts`. Chase far and near
//! (with a critically damped yaw spring and eased height), hood and bumper, look-back, and the intro and finish
//! orbits, with presets from `CAMERAS.DAT` as the TypeScript build reads them.

use fr3_formats::databases::CameraDefinition;
use fr3_physics::race::RacePhase;
use fr3_render::math::{look_at_lh, perspective_lh};
use glam::{Mat4, Vec3};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CameraMode {
    ChaseFar,
    ChaseNear,
    Hood,
    Bumper,
    LookBack,
    Intro,
    Finish,
}

const PLAYABLE: [CameraMode; 4] = [
    CameraMode::ChaseFar,
    CameraMode::ChaseNear,
    CameraMode::Hood,
    CameraMode::Bumper,
];

#[derive(Clone, Copy, Debug)]
pub struct CameraPreset {
    pub mount: [f64; 3],
    pub target: [f64; 3],
    pub fov_degrees: f64,
    pub show_player_car: bool,
    pub speed_expansion: f64,
    pub speed_fov_degrees: f64,
    pub yaw_frequency: f64,
    pub height_rate: f64,
    pub duration: Option<f64>,
}

fn preset(mount: [f64; 3], target: [f64; 3], fov: f64, show: bool) -> CameraPreset {
    CameraPreset {
        mount,
        target,
        fov_degrees: fov,
        show_player_car: show,
        speed_expansion: 0.0,
        speed_fov_degrees: 0.0,
        yaw_frequency: 5.0,
        height_rate: 6.0,
        duration: None,
    }
}

fn default_preset(mode: CameraMode) -> CameraPreset {
    match mode {
        CameraMode::ChaseFar => CameraPreset {
            speed_expansion: 3.4,
            speed_fov_degrees: 11.0,
            yaw_frequency: 5.0,
            height_rate: 6.0,
            ..preset([0.0, 3.8, -8.0], [0.0, 1.2, 2.6], 58.0, true)
        },
        CameraMode::ChaseNear => CameraPreset {
            speed_expansion: 2.1,
            speed_fov_degrees: 9.0,
            yaw_frequency: 7.0,
            height_rate: 8.0,
            ..preset([0.0, 2.5, -4.8], [0.0, 1.1, 3.4], 62.0, true)
        },
        CameraMode::Hood => preset([0.0, 1.25, 1.25], [0.0, 1.12, 22.0], 65.0, false),
        CameraMode::Bumper => preset([0.0, 0.55, 2.35], [0.0, 0.65, 22.0], 73.0, false),
        CameraMode::LookBack => preset([0.0, 2.65, 5.1], [0.0, 1.2, -3.5], 64.0, true),
        CameraMode::Intro => CameraPreset {
            duration: Some(2.0),
            ..preset([0.0, 7.0, -16.0], [0.0, 1.0, 4.0], 53.0, true)
        },
        CameraMode::Finish => CameraPreset {
            duration: Some(9.0),
            ..preset([0.0, 4.1, -9.0], [0.0, 1.1, 0.0], 55.0, true)
        },
    }
}

/// `cameraPresetFromDefinition`.
pub fn preset_from_definition(mode: CameraMode, definition: &CameraDefinition) -> CameraPreset {
    let base = default_preset(mode);
    CameraPreset {
        mount: definition.mounting.offset.unwrap_or(base.mount),
        target: definition.fields.offset.unwrap_or(base.target),
        fov_degrees: definition.fields.fov.unwrap_or(base.fov_degrees),
        show_player_car: definition.fields.subject_visible.unwrap_or(base.show_player_car),
        duration: definition.fields.time.or(base.duration),
        ..base
    }
}

/// The car the camera follows.
#[derive(Clone, Copy, Debug)]
pub struct Subject {
    pub position: [f64; 3],
    pub forward: [f64; 3],
    pub rotation: [f64; 4],
    pub speed: f64,
}

/// What the camera follows this frame (`CameraFrame`).
#[derive(Clone, Copy, Debug)]
pub struct CameraFrame {
    pub car: Subject,
    pub aspect: f64,
    pub phase: RacePhase,
    pub phase_elapsed: f64,
    pub look_back: bool,
}

#[derive(Clone, Copy, Debug)]
pub struct CameraView {
    pub eye: Vec3,
    pub view: Mat4,
    pub projection: Mat4,
    pub mode: CameraMode,
    pub show_player_car: bool,
}

pub struct CameraController {
    mode_index: usize,
    chase_yaw: Option<f64>,
    chase_yaw_velocity: f64,
    chase_height: Option<f64>,
    phase_time: f64,
    last_phase: Option<RacePhase>,
    presets: [CameraPreset; 7],
    near: f64,
    far: f64,
}

fn index(mode: CameraMode) -> usize {
    mode as usize
}

fn wrap_angle(angle: f64) -> f64 {
    let tau = std::f64::consts::TAU;
    let wrapped = (angle + std::f64::consts::PI).rem_euclid(tau) - std::f64::consts::PI;
    if wrapped == -std::f64::consts::PI {
        std::f64::consts::PI
    } else {
        wrapped
    }
}

fn yaw_offset(origin: [f64; 3], offset: [f64; 3], yaw: f64) -> [f64; 3] {
    let (s, c) = yaw.sin_cos();
    [
        origin[0] + offset[0] * c + offset[2] * s,
        origin[1] + offset[1],
        origin[2] + offset[2] * c - offset[0] * s,
    ]
}

fn v3(v: [f64; 3]) -> Vec3 {
    Vec3::new(v[0] as f32, v[1] as f32, v[2] as f32)
}

impl CameraController {
    /// Presets from `CAMERAS.DAT` as `loadRace` picks them: 0 intro, 7 chase far, 8 chase near, 9 hood, 5 look-back.
    pub fn new(cameras: &[CameraDefinition]) -> Self {
        let modes = [
            CameraMode::ChaseFar,
            CameraMode::ChaseNear,
            CameraMode::Hood,
            CameraMode::Bumper,
            CameraMode::LookBack,
            CameraMode::Intro,
            CameraMode::Finish,
        ];
        let mut presets = modes.map(default_preset);
        for (mode, slot) in [
            (CameraMode::Intro, 0),
            (CameraMode::ChaseFar, 7),
            (CameraMode::ChaseNear, 8),
            (CameraMode::Hood, 9),
            (CameraMode::LookBack, 5),
        ] {
            if let Some(definition) = cameras.get(slot) {
                presets[index(mode)] = preset_from_definition(mode, definition);
            }
        }
        CameraController {
            mode_index: 0,
            chase_yaw: None,
            chase_yaw_velocity: 0.0,
            chase_height: None,
            phase_time: 0.0,
            last_phase: None,
            presets,
            near: 0.15,
            far: 1800.0,
        }
    }

    pub fn mode(&self) -> CameraMode {
        PLAYABLE[self.mode_index]
    }

    pub fn next_mode(&mut self) {
        self.mode_index = (self.mode_index + 1) % PLAYABLE.len();
    }

    pub fn update(&mut self, dt: f64, frame: &CameraFrame, ground: impl Fn(f64, f64) -> Option<f64>) -> CameraView {
        let CameraFrame {
            car,
            aspect,
            phase,
            phase_elapsed,
            look_back,
        } = *frame;
        let car = &car;
        let elapsed = if dt.is_finite() { dt.max(0.0) } else { 0.0 };
        self.phase_time = phase_elapsed;
        self.last_phase = Some(phase);
        let time = phase_elapsed;
        let yaw = car.forward[0].atan2(car.forward[2]);
        let speed = (car.speed / 55.0).clamp(0.0, 1.0);
        let chase_mode = if self.mode() == CameraMode::ChaseNear {
            CameraMode::ChaseNear
        } else {
            CameraMode::ChaseFar
        };
        let chase = self.presets[index(chase_mode)];
        self.follow_yaw(yaw, chase.yaw_frequency.max(0.1), elapsed);
        let desired_height = car.position[1] + chase.mount[1];
        let previous = self.chase_height.unwrap_or(desired_height);
        self.chase_height = Some(previous + (desired_height - previous) * -(-chase.height_rate * elapsed).exp_m1());

        let mode = match phase {
            RacePhase::Intro => CameraMode::Intro,
            RacePhase::Finished => CameraMode::Finish,
            _ if look_back => CameraMode::LookBack,
            _ => self.mode(),
        };
        let preset = self.presets[index(mode)];
        let mut up = Vec3::Y;
        let (mut eye, target) = match mode {
            CameraMode::ChaseFar | CameraMode::ChaseNear => {
                let mut mount = preset.mount;
                mount[2] -= speed * preset.speed_expansion;
                let mut eye = yaw_offset(car.position, mount, self.chase_yaw.unwrap_or(yaw));
                eye[1] = self.chase_height.unwrap_or(desired_height);
                (eye, yaw_offset(car.position, preset.target, yaw))
            }
            CameraMode::Hood | CameraMode::Bumper => {
                let transform = fr3_render::math::from_quat_translation(car.rotation, car.position);
                let eye = transform.transform_point3(v3(preset.mount));
                let target = transform.transform_point3(v3(preset.target));
                up = transform.transform_vector3(Vec3::Y);
                let d = |v: Vec3| [f64::from(v.x), f64::from(v.y), f64::from(v.z)];
                (d(eye), d(target))
            }
            CameraMode::Intro | CameraMode::Finish => {
                let duration = preset.duration.unwrap_or(3.0).max(0.1);
                let t = (time / duration).clamp(0.0, 1.0);
                let sweep = if mode == CameraMode::Intro {
                    -1.8 + (-0.25 - -1.8) * (t * t * (3.0 - 2.0 * t))
                } else {
                    0.65 + time * 2.0 * std::f64::consts::PI / duration
                };
                (
                    yaw_offset(car.position, preset.mount, yaw + sweep),
                    yaw_offset(car.position, preset.target, yaw),
                )
            }
            CameraMode::LookBack => (
                yaw_offset(car.position, preset.mount, yaw),
                yaw_offset(car.position, preset.target, yaw),
            ),
        };
        if let Some(height) = ground(eye[0], eye[2]).filter(|h| h.is_finite()) {
            eye[1] = eye[1].max(height + 0.3);
        }
        let fov = (preset.fov_degrees + speed * preset.speed_fov_degrees)
            .clamp(10.0, 150.0)
            .to_radians();
        let eye = v3(eye);
        CameraView {
            eye,
            view: look_at_lh(eye, v3(target), up),
            projection: perspective_lh(fov as f32, aspect as f32, self.near as f32, self.far as f32),
            mode,
            show_player_car: preset.show_player_car,
        }
    }

    fn follow_yaw(&mut self, target: f64, frequency: f64, dt: f64) {
        let Some(yaw) = self.chase_yaw else {
            self.chase_yaw = Some(target);
            return;
        };
        // Exact integration of a critically damped spring over a constant target.
        let error = wrap_angle(yaw - target);
        let slope = self.chase_yaw_velocity + frequency * error;
        let decay = (-frequency * dt).exp();
        self.chase_yaw = Some(wrap_angle(target + (error + slope * dt) * decay));
        self.chase_yaw_velocity = (self.chase_yaw_velocity - frequency * slope * dt) * decay;
    }
}
