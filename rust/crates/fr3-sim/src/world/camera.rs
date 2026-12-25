//! Cameras, mountings, directors (`camera.md` 2). Keeper: sim-camera.

use super::ids::{CameraId, CameraKind, CarId};
use crate::collision::props::PropShape;
use crate::data::CameraRecord;
use crate::track::ground::{Ground, GroundCache};
use fr3_base::mem::{Error, Loader, Original};
use fr3_base::{Mat, Vec3, original};
use std::sync::Arc;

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

/// A block of its own behind the pointer at `at`; `None` also when the image does not hold it, as images made before the block was named.
fn block<T: Original>(m: &Loader, at: u32) -> Result<Option<Box<T>>, Error> {
    let p = m.ptr(at)?;
    if p != 0 {
        m.note(p, T::SIZE);
    }
    Ok(m.get(p).ok().filter(|_| p != 0).map(Box::new))
}

/// The cache of ground queries that name none of their own (0x897140), as far as an image has it.
pub fn shared_ground(m: &Loader) -> GroundCache {
    let at = 0x89_7140;
    m.note(at, 0x38);
    let read = || {
        Ok::<_, Error>(GroundCache {
            ground: Ground {
                height: m.get(at + 0x24)?,
                normal: m.get(at + 0x28)?,
                triangle: None,
            },
            x: m.get(at + 0x1c)?,
            z: m.get(at + 0x20)?,
        })
    };
    read().unwrap_or_default()
}

/// The box of `GENERIC_CAR`, a shape of 3DDATA/MISC (0x43d660 of the set 0x594b48). Zero when the image does not hold it.
pub fn generic_box(m: &Loader) -> [Vec3; 2] {
    let read = || {
        let handle = m.ptr(0x59_4b48)?;
        let set = 0x75_1b40 + 0x118 * (handle >> 8 & 0xf);
        let (count, names) = (m.ptr(set + 0xbc)?, m.ptr(set + 0x8c)?);
        for i in 0..count {
            let name = m.ptr(names + 4 * i)?;
            if m.string(name, 16)?.eq_ignore_ascii_case("GENERIC_CAR") {
                return Ok::<_, Error>(PropShape::of_model(m, handle & 0xfff | i << 16).bounds);
            }
        }
        Ok(Default::default())
    };
    read().unwrap_or_default()
}

original! {
    /// Camera data, 0x174 bytes.
    pub struct Camera: 0x174 {
        /// [`subtype`].
        0x00c subtype: i32,
        /// Eye and axes.
        0x014 matrix: Mat,
        /// Speed of the look-at point of a track camera.
        0x054 velocity: Vec3,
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
        /// Programmed intro: share of the way that the look-at point goes in a tick at the end.
        0x0e4 intro_rate: Option<Box<f32>> = |m, at| block(m, at + 0xe4),
        /// Subject transition: distance of the look-at points.
        0x0ec transition: Option<Box<Blend>> = |m, at| block(m, at + 0xec),
        /// Part of the player's view that the camera fills: left, top, right, bottom.
        0x0fc viewport: [f32; 4],
        /// Degrees, horizontal at 4:3.
        0x10c fov: f32,
        0x114 look_at: Vec3,
        /// Look-at offset in car axes.
        0x124 look_at_offset: Vec3,
        /// Name of a camera of CAMERAS.DAT. Those of the model files have one too, but nothing asks for it; here it is empty.
        0x134 name: String = |m, at| if m.ptr(at + 0x110)? == 0 {
            m.string(at + 0x134, 32)
        } else {
            Ok(String::new())
        },
        ;
        /// The record of a camera of a model file (+0x110). A world that was read from an image gets it from [`crate::camera::attach`].
        model: Option<Arc<CameraRecord>> = None,
    }

    /// Shake of a camera or mounting (`camera.md` 3.8), 0x38 bytes.
    pub struct Shake: 0x38 {
        /// Seconds from one target to the next.
        0x00 interval: f32,
        0x04 time: f32,
        0x08 amplitude: f32,
        0x0c multiplier: f32,
        0x10 rate: f32,
        0x14 on: bool = |m, at| Ok(m.get::<u8>(at + 0x14)? & 1 != 0),
        0x18 target: Vec3,
        /// Added to the point.
        0x28 offset: Vec3,
    }

    /// Hand-over from one car to another in RELAY.
    pub struct Blend: 0x14 {
        /// Falls from 1 to 0 in a second.
        0x00 left: f32,
        /// Old car's point - new car's.
        0x04 distance: Vec3,
    }

    /// Spring of a chase camera (`camera.md` 3.2).
    pub struct Chase: 0x1c {
        /// Additional distance because of the speed, m.
        0x00 expansion: f32,
        0x04 max_expansion: f32,
        0x08 multiplier: f32,
        /// Height of the eye above the unrotated offset.
        0x0c height: f32,
        0x10 height_speed: f32,
        0x14 shrink: f32,
        0x18 speed: f32,
    }

    /// Bonnet views: whether the eye is moved by an edge of the car's box.
    pub struct Binding: 0x10 {
        /// 1 the largest, 2 the smallest coordinate.
        0x00 edge: i32,
        /// Right, up, forward: 1 = moved.
        0x04 axes: [i32; 3],
    }

    /// Looking back from a chase view (`camera.md` 3.4).
    pub struct ReverseChase: 0x18 {
        /// Greatest sideways lag, m.
        0x00 limit: f32,
        0x04 rate: f32,
        0x08 position: Vec3,
    }

    /// Mounting data, 0xdc bytes: where the eye is. Every camera has one, with the same index.
    pub struct Mounting: 0xdc {
        0x00c subtype: i32,
        0x044 position: Vec3,
        /// Velocity of the car.
        0x054 velocity: Vec3,
        0x0a0 scale: f32,
        0x0a8 binding: Option<Box<Binding>> = |m, at| block(m, at + 0xa8),
        0x0ac chase: Option<Box<Chase>> = |m, at| block(m, at + 0xac),
        /// Programmed intro: share of the way that the eye goes in a tick at the end.
        0x0b0 intro_rate: Option<Box<f32>> = |m, at| block(m, at + 0xb0),
        0x0bc shake: Option<Box<Shake>>,
        /// Subject transition: distance of the eyes.
        0x0c0 transition: Option<Box<Blend>> = |m, at| block(m, at + 0xc0),
        0x0c4 reverse: Option<Box<ReverseChase>> = |m, at| block(m, at + 0xc4),
        /// Offset in car axes.
        0x0cc offset: Vec3,
        ;
        /// Factors for named cars (+0xa4, +0xc8); all others have 1. The shipped ones are all 1.
        scales: Vec<(String, f32)> = Vec::new(),
    }

    /// ELIMINATION: how long the view stays with the player's car when it is out.
    pub struct Eliminated: 0xc {
        0x00 time: f32,
        0x04 stay: f32,
    }

    /// Director data, 0x118 bytes; one per human, one without humans.
    pub struct Director: 0x118 {
        0x000 subject: Option<CarId>,
        /// The camera that films.
        0x008 active: Option<CameraId> = |m, at| camera(m, at + 0x08),
        /// The one before it, to which looking back and the hand-over return.
        0x010 previous: Option<CameraId> = |m, at| camera(m, at + 0x10),
        0x020 previous_subject: Option<CarId>,
        /// Depth of field and haze switches of TV mode.
        0x044 post_effects: [i32; 2],
        0x054 eliminated: Option<Box<Eliminated>> = |m, at| if m.get::<i32>(m.ptr(0x59_17b4)? + 0x30).is_ok_and(|mode| mode == 3) {
            block(m, at + 0x54)
        } else {
            Ok(None)
        },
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
        0x0ac scores: [i32; 15],
        0x0ec tv_camera_chosen: i32,
        0x0f0 tv_mode: i32,
        0x0f4 automatic_subject: i32,
        /// Places on the screen of the player's view when it is the only one, and when there are two: left, top, right, bottom (CA_VPORT.DAT).
        0x0fc views: [[f32; 4]; 2] = |m, at| {
            let humans: i32 = m.get(m.ptr(m.ptr(0x59_2278)? + 4)? + 0x4c)?;
            let row = 0x60 + 0x30 * (humans - 1).max(0) as u32 + 0x18 * m.ptr(at + 0x104)?;
            let mut views = <[[f32; 4]; 2]>::default();
            for (i, view) in views.iter_mut().enumerate() {
                let edges = m.ptr(at + 0xfc + 4 * i as u32)? + row + 8;
                m.note(edges, 16);
                *view = m.get(edges).unwrap_or([0.0, 0.0, 1.0, 1.0]);
            }
            Ok(views)
        },
        0x104 player: i32,
        /// The view widens because of a good or super start (0x8f25d8 of the player), and for how long, s (0x8f25d0).
        0x104 pulse_running: i32 = |m, at| m.get(0x8f_25d8 + 4 * m.get::<i32>(at + 0x104)?.clamp(0, 1) as u32),
        0x104 pulse_time: f32 = |m, at| m.get(0x8f_25d0 + 4 * m.get::<i32>(at + 0x104)?.clamp(0, 1) as u32),
        0x108 enabled: i32,
        /// What a key asked for; done at the next update. A second key before that replaces the first.
        0x114 pending: ViewRequest,
    }
}

/// What a key asked the director to do at its next update.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ViewRequest {
    /// Nothing.
    #[default]
    None,
    /// Next camera (0x4e3140).
    ChangeView,
    /// Look behind or back (0x4e3080).
    LookBehind,
}

fr3_base::code_enum! {
    ViewRequest { None = 0, ChangeView = 0x4e_3140, LookBehind = 0x4e_3080 }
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
