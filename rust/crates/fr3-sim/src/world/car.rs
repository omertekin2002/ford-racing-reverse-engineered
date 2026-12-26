//! Car entity data and the AI driver's memory. Keeper: sim-core (driver: sim-ai).

use super::ids::{BodyId, CarId, CarRecordId, TriggerId};
use fr3_base::{Mat, Vec3, Vec4, original};

/// Values of [`Car::control`].
pub mod control {
    /// Driven by the AI.
    pub const AI_ACTIVE: i32 = 1;
    /// An AI car that is out.
    pub const AI_INACTIVE: i32 = 2;
    /// A remote car.
    pub const NETWORK: i32 = 3;
    /// Nobody.
    pub const NONE: i32 = 4;
    /// Driven by a human.
    pub const PLAYER_ACTIVE: i32 = 5;
    /// A human's car that is out.
    pub const PLAYER_INACTIVE: i32 = 6;
}

/// Values of [`Car::finish`].
pub mod finish {
    /// Before the start line.
    pub const GRID: i32 = -1;
    /// Racing.
    pub const RACING: i32 = 0;
    /// Has finished.
    pub const FINISHED: i32 = 1;
    /// Taken out.
    pub const OUT: i32 = -2;
}

/// Function that a car runs once per update (+0xcc; the original stores its address).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum CarTick {
    /// None.
    #[default]
    None,
    /// The burning boost of RACING_BOOST (0x4f40f0).
    BoostBurn,
    /// The boost of RACELINE (0x4f3c40).
    RacelineBoost,
}

fr3_base::code_enum! {
    CarTick { None = 0, BoostBurn = 0x4f_40f0, RacelineBoost = 0x4f_3c40 }
}

original! {
    /// Car entity data, 0x34c bytes ("vehicle data" of the specs).
    pub struct Car: 0x34c {
        /// Node of the track line.
        0x012 node: i16,
        /// Pose that the car publishes after each model step (0x512ad0); `pos` is the model origin.
        0x014 matrix: Mat = |m, at| {
            let mut p: Mat = m.get(at + 0x14)?;
            p.pos = m.get(at + 0x44)?;
            Ok(p)
        },
        0x054 velocity: Vec3,
        /// Total progress in laps, negative on the grid.
        0x064 progress: f32,
        /// Lap fraction 0..=1.
        0x068 u: f32,
        0x06c previous_progress: f32,
        0x070 previous_u: f32,
        /// Opacity set by the modes, 0..=1 (faders).
        0x074 opacity: f32,
        0x078 body: Option<BodyId>,
        /// The views that have the car in their picture ([`crate::draw`]): bit 0 player 1, bit 2 player 2. Not 0: it has wheel effects.
        0x080 visible: i32,
        /// Smallest and largest corner of the car model (0x43e360). Zero when the image does not hold it.
        0x0c8 model_box: [Vec3; 2] = |m, at| Ok(crate::collision::props::PropShape::of_model(m, m.ptr(at + 0xc8)?).bounds),
        /// Bit 0 of the render object's flags (+0x70) is clear: the car is out and is not updated.
        0x0c4 hidden: bool = |m, at| Ok(m.get::<u32>(m.ptr(at + 0xc4)? + 0x70)? & 1 == 0),
        0x0cc tick: CarTick,
        /// Speed in the car's floor plane, m/s, never negative.
        0x0d4 speed: f32,
        0x0d8 top_speed: f32,
        0x0dc rpm: f32,
        0x0e0 brake: f32,
        /// AI braking limit, m/s2.
        0x0e4 braking_limit: f32,
        0x0e8 steer_angle: f32,
        /// AI catch-up -1..=1.
        0x0ec catchup: f32,
        0x0f8 steer: f32,
        0x0fc throttle: f32,
        /// Metres to the right of the racing line.
        0x100 line_distance: f32,
        /// Offset of the racing line from the centre at the car.
        0x104 line_offset: f32,
        /// AI cornering limit, m/s2.
        0x108 cornering_limit: f32,
        0x10c previous_line_distance: f32,
        /// `progress` at the last lap event.
        0x110 last_lap_progress: f32,
        /// [`control`].
        0x11c control: i32,
        /// A car of another computer: how far its picture has turned from [`Car::remote_from`] to [`Car::remote_to`], 0..=1 ([`crate::multiplayer`]).
        0x120 remote_part: f32,
        /// Time between its last two reports, s.
        0x124 remote_interval: f32,
        /// Time since its last report, s.
        0x128 remote_silence: f32,
        /// Two times that nothing writes: the pedals do not go on beyond a report.
        0x158 remote_times: [f32; 2],
        /// Brake, steering and throttle of the last report, and of the one before.
        0x160 remote_pedals: [f32; 3],
        0x16c remote_pedals_before: [f32; 3],
        /// Rotation of the last report, and that of the picture when it came.
        0x178 remote_to: Vec4,
        0x188 remote_from: Vec4,
        /// From the reported place to the picture when the report came, and what is left of that.
        0x198 remote_gap: Vec3,
        0x1a8 remote_left: Vec3,
        /// Race position, 1 = first.
        0x1d8 place: u8,
        0x1d9 boosts: u8,
        /// Present lap, starts at 1.
        0x1da lap: u8,
        /// RELAY team.
        0x1dc team: i32,
        0x1e0 race_time: f32,
        /// Seconds of burn left.
        0x1e4 boost_time: f32,
        /// 0 = none.
        0x1e8 best_lap: f32,
        0x1ec lap_time: f32,
        0x1f0 last_lap: f32,
        /// [`finish`].
        0x1f4 finish: i32,
        /// Behaviour of the AI in this substep (`ai-driver.md` 1).
        0x1f8 behaviour: i32,
        0x1fc next_trigger: Option<TriggerId>,
        /// AI boost charge, starts at -5.
        0x200 boost_charge: f32,
        0x204 skill: f32,
        0x208 record: Option<CarRecordId>,
        0x210 brake_lights: u8,
        /// The car model has flame parts (0x4ddf70).
        0x213 has_flames: bool = |m, at| Ok(m.get::<u8>(at + 0x213)? != 0 || m.get::<u8>(at + 0x217)? != 0),
        0x21c exhausts: i32,
        /// Exhaust flame strength 0..=1.
        0x220 flame: f32,
        /// Fade of the brake light flare.
        0x224 brake_flare: f32,
        /// Opacity because a camera is near, per view.
        0x23c camera_opacity: [f32; 2],
        /// Opacity of a network car, per view.
        0x24c network_opacity: [f32; 2],
        /// Places of the first node of each hub in the drawn model (`render-cars.md` 3.1): x, y and z in car axes. The wheel effects start there.
        0x284 hubs: [Vec3; 4] = |m, at| Ok(std::array::from_fn(|w| {
            let node = m.ptr(at + 0x288 + 0x1c * w as u32).and_then(|list| m.ptr(list));
            node.and_then(|n| m.get(n + 0x10)).unwrap_or(Vec3::ZERO)
        })),
        /// Turn of the drawn wheels, -pi..=pi (first node of each, +0x24; `render-cars.md` 3.2).
        0x284 wheel_spin: [f32; 4] = |m, at| Ok(std::array::from_fn(|w| {
            let node = m.ptr(at + 0x28c + 0x1c * w as u32).and_then(|list| m.ptr(list));
            node.and_then(|n| m.get(n + 0x24)).unwrap_or(0.0)
        })),
        /// Angle of the moving spoiler, rad (0x4dc480); 0 for a car without one.
        0x318 spoiler: f32 = |m, at| {
            let node = m.ptr(at + 0x318).and_then(|list| m.ptr(list));
            Ok(node.and_then(|n| m.get(n + 0x24)).unwrap_or(0.0))
        },
        /// The car model has a moving spoiler.
        0x20c has_spoiler: bool = |m, at| Ok(m.get::<u8>(at + 0x20c)? != 0),
        /// Exhaust points of the car model.
        0x25c exhaust_points: Vec<Exhaust> = |m, at| {
            (0..m.get::<u32>(at + 0x21c)?).map(|i| m.get(m.ptr(at + 0x25c + 4 * i)?)).collect()
        },
        /// Wheel effects, FL FR RL RR.
        0x280 wheel_effects: Option<Box<[super::effects::WheelEffects; 4]>>,
        /// EXHAUST emitter of each exhaust point.
        0x2f4 exhaust_emitters: [Option<super::effects::EmitterId>; 4],
        /// BOOST emitters at the rear wheels.
        0x308 boost_emitters: [Option<super::effects::EmitterId>; 2],
        ;
        /// Pose of the drawn object of a remote car (render object +0x10, +0x40), which body contacts are tested with. Only `multiplayer` sets it.
        shown: Mat = Mat::IDENTITY,
        /// Authored places of the last node of each hub ([`crate::data::CarModel::far_hubs`]), for the tyre sounds. An image does not hold them.
        far_hubs: [Vec3; 4] = [Vec3::ZERO; 4],
        /// Phase of the bouncing target marker, falls from 1 to 0 (of the car's slot in the views, 0x8f4680 + 0x13c n + 0x130).
        marker_phase: f32 = 0.0,
        /// Opacity in the two views as the last tick published it (0x515290), 0..=1.
        view_opacity: [f32; 2] = [1.0; 2],
        /// The opacity of the second view in the picture before (render object +0x72), when pictures are made between the ticks. See
        /// [`crate::effects::parts::opacity_byte`].
        opacity_drawn: f32 = 1.0,
        /// Name of the driver of a car of another computer (+0x1b8, UTF-16 there). It hangs over the car in a network race. Only `multiplayer` sets it.
        network_name: String = String::new(),
    }

    /// An exhaust end of a car model, 0x1c bytes.
    pub struct Exhaust: 0x1c {
        /// Body axes.
        0x04 position: Vec3,
        0x10 angles: Vec3,
    }

    /// Driver data, 0x40 bytes: the memory of the AI (`ai-driver.md` 1).
    pub struct Driver: 0x40 {
        0x000 car: Option<CarId>,
        /// Time left of driving backwards, s.
        0x020 reverse_timer: f32,
        /// Human player, -1 = AI.
        0x028 player: i32,
        0x02c grid_index: i32,
        /// Kind of spin turn.
        0x034 turn: i32,
        0x038 gap: i32,
        0x03c committed_gap: i32,
    }
}

impl Car {
    /// Where the picture has the car (0x4df0d0): the car of another computer glides to where its last report has put it.
    pub fn picture_matrix(&self) -> &Mat {
        if self.control == control::NETWORK {
            &self.shown
        } else {
            &self.matrix
        }
    }
}
