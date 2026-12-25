//! Cameras, mountings, directors (`camera.md` 2). Keeper: sim-camera.

use super::ids::{CameraId, CameraKind, CarId};
use fr3_base::mem::{Error, Loader, Raw};
use fr3_base::{Mat, Vec3, original};

/// Camera groups ([`Camera::group`]).
#[allow(missing_docs)]
pub mod group {
    pub const BONNET: i32 = 1;
    pub const CHASE_HIGH: i32 = 2;
    pub const CHASE_LOW: i32 = 3;
    pub const FINISH_LINE_REPLAY: i32 = 5;
    pub const HILL_CLIMB: i32 = 6;
    pub const INTRO: i32 = 7;
    pub const LOOK_AHEAD: i32 = 8;
    pub const MIRROR: i32 = 9;
    pub const OUTRO: i32 = 0xa;
    pub const REVERSE_BONNET: i32 = 0xb;
    pub const REVERSE_CHASE: i32 = 0xc;
    pub const SUBJECT_TRANSITION: i32 = 0xd;
    /// TV cameras fixed to the car.
    pub const TV_CAR: i32 = 0xe;
    /// TV cameras along the track.
    pub const TV_TRACK: i32 = 0xf;
}

/// Camera and mounting subtypes ([`Camera::subtype`]).
#[allow(missing_docs)]
pub mod subtype {
    pub const ARTIST_CAR: i32 = 1;
    pub const ARTIST_TRACK: i32 = 2;
    pub const BONNET: i32 = 3;
    pub const CAR: i32 = 4;
    pub const CHASE: i32 = 5;
    pub const HILL_CLIMB: i32 = 6;
    pub const INTRO_PROGRAMMED: i32 = 7;
    pub const LOOK_AHEAD: i32 = 8;
    pub const MIRROR: i32 = 9;
    pub const PLAN: i32 = 0xa;
    pub const SUBJECT_TRANSITION: i32 = 0xb;
    pub const REVERSE_BONNET: i32 = 0xc;
    pub const REVERSE_CHASE: i32 = 0xd;
    pub const TRACK: i32 = 0xe;
}

/// The camera that the list link at `at` points to.
fn camera(m: &Loader, at: u32) -> Result<Option<CameraId>, Error> {
    Ok(m.id_of::<CameraKind>(m.ptr(at)?))
}

original! {
    /// Camera data, 0x174 bytes.
    pub struct Camera: 0x174 {
        /// [`subtype`].
        0x00c subtype: i32,
        /// Eye and axes.
        0x014 matrix: Mat,
        /// Next active camera (a secondary one).
        0x088 next_active: Option<CameraId> = |m, at| camera(m, at + 0x88),
        /// 1 primary, 2 secondary.
        0x0a8 level: i32,
        /// [`group`].
        0x0ac group: i32,
        0x0b0 secondary_group: i32,
        0x0b8 shake: Option<Box<Shake>>,
        /// The position and the type data are initialised again when the subject changes.
        0x0c0 reset_position: i32,
        0x0c4 reset_type: i32,
        0x0cc subject_visible: i32,
        0x0d0 duration: f32,
        /// Seconds since the activation.
        0x0d4 time: f32,
        /// Lap fractions between which a TV camera may be chosen.
        0x0d8 zone: [f32; 2],
        /// Data of the subtype, as the words that they are.
        0x0e4 data: [f32; 4],
        /// Degrees, horizontal at 4:3.
        0x10c fov: f32,
        /// Record in a model file.
        0x110 record: Raw,
        0x114 look_at: Vec3,
        /// Look-at offset in car axes.
        0x124 look_at_offset: Vec3,
        0x134 name: String = |m, at| m.string(at + 0x134, 32),
    }

    /// Shake of a camera or mounting (`camera.md` 3.8). Keeper: sim-camera, which also names the words.
    pub struct Shake: 0x34 {
        0x00 words: [f32; 13],
    }

    /// Mounting data, 0xdc bytes: where the eye is. Every camera has one, with the same index.
    pub struct Mounting: 0xdc {
        0x00c subtype: i32,
        0x044 position: Vec3,
        /// Velocity of the car.
        0x054 velocity: Vec3,
        0x0a0 scale: f32,
        /// Data of the subtype. Chase: speed, height speed, expansion ...
        0x0a8 data: [f32; 5],
        0x0bc shake: Option<Box<Shake>>,
        0x0c0 data2: [f32; 2],
        /// Offset in car axes.
        0x0cc offset: Vec3,
    }

    /// Director data, 0x118 bytes; one per human, one without humans.
    pub struct Director: 0x118 {
        0x000 subject: Option<CarId>,
        /// The camera that films.
        0x008 active: Option<CameraId> = |m, at| camera(m, at + 0x08),
        /// Depth of field and haze switches of TV mode.
        0x044 post_effects: [i32; 2],
        /// Group of the running sequence and the group after it.
        0x058 sequence_group: i32,
        0x05c next_group: i32,
        0x060 next_subject: Option<CarId>,
        0x064 plays_done: i32,
        0x068 plays_wanted: i32,
        0x06c sequence_running: i32,
        0x070 repeat: i32,
        /// Seconds since the last change of subject.
        0x088 subject_time: f32,
        /// Lead distance 5, spring 100, damping 3.6 of the TV look-at.
        0x094 lead_distance: f32,
        0x0a4 spring: f32,
        0x0a8 damping: f32,
        /// Score by AI behaviour id for the demo.
        0x0ac scores: [i32; 16],
        0x0ec tv_camera_chosen: i32,
        0x0f0 tv_mode: i32,
        0x0f4 automatic_subject: i32,
        0x104 player: i32,
        /// The view widens because of a good or super start (0x8f25d8 of the player), and for how long, s (0x8f25d0).
        0x104 pulse_running: i32 = |m, at| m.get(0x8f_25d8 + 4 * m.get::<i32>(at + 0x104)?.clamp(0, 1) as u32),
        0x104 pulse_time: f32 = |m, at| m.get(0x8f_25d0 + 4 * m.get::<i32>(at + 0x104)?.clamp(0, 1) as u32),
        0x108 enabled: i32,
        /// Function to run at the next update.
        0x114 pending: Raw,
        ;
        /// The request that `pending` stands for.
        request: ViewRequest = ViewRequest::None,
    }
}

/// What a key asked the director to do at its next update (+0x114).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ViewRequest {
    /// Nothing.
    #[default]
    None,
    /// Next camera (0x4e3140).
    ChangeView,
    /// Look behind or back (0x4e3080).
    LookBehind,
    /// Next camera of a replay (0x4e32b0).
    ReplayView,
    /// The other player's car in a replay (0x4ebb00).
    ReplayPlayer,
}

/// The ghost of TIMEATTACK (`track-progress.md` 8), 0x8ee8 bytes. Keeper: sim-track.
pub mod ghost {
    use super::*;
    use fr3_base::Vec4;
    use fr3_base::mem::Cell16;

    /// Greatest number of samples of a lap.
    pub const SAMPLES: usize = 500;

    original! {
        /// Ghost entity data.
        pub struct Ghost: 0x8ee8 {
            /// Pose of the drawn car.
            0x0014 matrix: Mat,
            /// The player's car.
            0x00a0 car: Option<CarId>,
            /// The best lap is being played.
            0x0120 playing: i32,
            0x0124 have_best: i32,
            /// Samples of the running lap.
            0x0128 recorded: i32,
            /// Samples of the best lap - 1.
            0x012c best_count: i32,
            /// Sample of the best lap that was passed last.
            0x0130 index: i32,
            0x0134 best_time: f32,
            0x0138 lap_time: f32,
            0x013c play_time: f32,
            0x0140 record_time: f32,
            /// Progress of the car when it last crossed the line, -1 at first.
            0x0144 last_crossing: f32,
            0x0148 next_sample: f32,
            /// The spline between the samples `index` and `index + 1`: both points and both slopes. Set when `index` moves on, so at sample 0 it is
            /// still that of the lap before.
            0x014c spline: [Cell16; 4],
            0x020c positions: [Cell16; 500],
            0x214c rotations: [Vec4; 500],
            0x408c times: [f32; 500],
            0x485c best_positions: [Cell16; 500],
            0x679c best_rotations: [Vec4; 500],
            0x86dc best_times: [f32; 500],
            ;
            /// Bit 0 of the flags of the drawn object (+0xac).
            visible: bool = false,
            /// Its opacity, the same in both views (0x8f47b4).
            opacity: f32 = 0.0,
            /// Steering angle of the front wheels, rad.
            steer: f32 = 0.0,
            /// Turn of all wheels, -pi..=pi.
            spin: f32 = 0.0,
            /// The blurred wheels are shown.
            moving: bool = false,
        }
    }
}
