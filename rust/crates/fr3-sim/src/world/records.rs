//! Database records as the simulation uses them, at their original offsets. They are built from the text databases by
//! [`crate::data`] and, for tests, read from an image. Numbers come from the inexact text parser
//! ([`fr3_base::text::parse_f32`]).

use fr3_base::mem::{Error, Id, Kind, Loader};
use fr3_base::{Vec3, Vec4, original};
pub use fr3_formats::data::cars::{
    Aerofoil, BodyKind, BodyRecordId, BrakeKind, Brakes, BrakesId, ControlId, ControlKind, EngineId, EngineKind,
    Gearbox, GearboxId, GearboxKind, MassElement, SetupId, SetupKind, TyreId, TyreKind,
};

macro_rules! kinds {
    ($($(#[$m:meta])* $name:ident $label:literal, $id:ident;)*) => {$(
        $(#[$m])*
        #[derive(Debug)]
        pub enum $name {}
        impl Kind for $name {
            const NAME: &'static str = $label;
        }
        #[doc = concat!("Index of a ", $label, " record in [`Records`].")]
        pub type $id = Id<$name>;
    )*};
}
kinds! {
    /// CARDATA.DAT.
    CarKind "CARDATA", CarRecordId;
    /// MATDATA.DAT.
    MaterialKind "MATDATA", MaterialId;
}

fn name(m: &Loader, at: u32) -> Result<String, Error> {
    m.string(at, 20)
}

/// A list of collision spheres: x, y, z, 0, radius, next.
pub(super) fn spheres(m: &Loader, head: u32) -> Result<Vec<Vec4>, Error> {
    let (mut out, mut p) = (Vec::new(), m.ptr(head)?);
    while p != 0 {
        let [x, y, z, _, w]: [f32; 5] = m.get(p)?;
        out.push(Vec4 { x, y, z, w });
        p = m.ptr(p + 0x14)?;
    }
    Ok(out)
}

original! {
    /// CARDATA record: links and the few numbers the simulation reads.
    pub struct CarRecord: 0x1bc {
        /// Database index.
        0x000 index: u8,
        0x003 name: String = |m, at| m.string(at + 3, 32),
        /// CAR_GROUP class: 1 CLASSIC, 2 MODERN, 3 OFFROAD, 4 PERFORMANCE, 5 VINTAGE, 6 HIGH_PERFORMANCE, 7 RALLY.
        0x154 class: i32,
        /// TIME_CAR_GROUP class, for the time tables.
        0x158 time_class: i32,
        /// CAR_APPROXIMATE_TOP_SPEED.
        0x164 top_speed: f32,
        /// AI_LATERAL_GRIP_MODIFIER.
        0x168 ai_lateral_grip: f32,
        /// CAR_CAMERA_COLLISION_SPHERE_RADIUS: a camera nearer than this makes the car transparent.
        0x16c camera_sphere: f32,
        /// The body; its dimensions x and z are the width and length that the AI and RACELINE use.
        0x194 body: Option<BodyRecordId>,
        0x198 brakes: Option<BrakesId>,
        0x19c setup: Option<SetupId>,
        0x1a4 control: Option<ControlId>,
        0x1a8 engine: Option<EngineId>,
        0x1ac gearbox: Option<GearboxId>,
        /// Front, rear.
        0x1b4 tyres: [Option<TyreId>; 2],
    }

    /// CARSETUP record. Pairs are (front, rear).
    pub struct Setup: 0x130 {
        0x000 name: String = name,
        /// Rows of GEARING_ARRAY: reverse, final drive and the forward gears.
        0x014 gear_rows: u8,
        /// RELAXATION_LENGTH.
        0x018 relaxation_length: f32,
        /// GEARING_ARRAY by gear number + 1: reverse, final drive, gear 1 ...
        0x01c ratios: [f32; 9],
        /// BRAKE_DISTRIBUTION, share of the front.
        0x050 brake_distribution: f32,
        /// AEROFOIL_ANGLES, degrees.
        0x058 aerofoil_angles: [f32; 2],
        /// CAR_GROUND_CLEARANCE.
        0x064 ground_clearance: [f32; 2],
        /// ANTI_ROLLBAR_STIFFNESS.
        0x070 anti_roll: [f32; 2],
        /// ANTI_DIVE_STIFFNESS: only the first is used.
        0x07c anti_dive: [f32; 2],
        /// SUSPENSION_MOE.
        0x088 spring_moe: [f32; 2],
        /// SUSPENSION_DAMPING.
        0x094 damping: [f32; 2],
        /// SUSPENSION_NATURAL_LENGTH.
        0x0a0 natural_length: [f32; 2],
        /// 1 / natural length.
        0x0ac inverse_natural_length: [f32; 2],
        /// SUSPENSION_MIN_EXTENSION (negative).
        0x0b8 min_extension: [f32; 2],
        /// SUSPENSION_MAX_EXTENSION (negative).
        0x0c4 max_extension: [f32; 2],
        /// UPPER_TIE_LENGTH.
        0x0d0 upper_tie: [f32; 2],
        /// LOWER_TIE_LENGTH.
        0x0dc lower_tie: [f32; 2],
        /// INNER_TIE_SPACING.
        0x0e8 inner_tie_spacing: [f32; 2],
        /// OUTER_TIE_SPACING.
        0x0f4 outer_tie_spacing: [f32; 2],
        /// WHEEL_SPACING: places the drawn hubs only (`render-cars.md` 3.1).
        0x100 wheel_spacing: [f32; 2],
        /// WHEEL_TOE_IN.
        0x10c toe_in: [f32; 2],
        /// Position of the MASS line: the BALLAST of the body is put here. (Images of before this field do not hold it: 0.)
        0x118 ballast_position: Vec3 = |m, at| Ok(m.get(at + 0x118).unwrap_or_default()),
        /// Mass of that line, kg.
        0x128 ballast_mass: f32 = |m, at| Ok(m.get(at + 0x128).unwrap_or_default()),
    }

    /// CTRLDATA record: steering tables of ten values each.
    pub struct Control: 0x11c {
        0x000 name: String = name,
        /// Factor of the steering angle, 1.0.
        0x018 angle_factor: f32,
        /// Factor of the steering rate, 1.0.
        0x01c rate_factor: f32,
        0x020 dpad_input: [f32; 10],
        0x048 joypad_input: [f32; 10],
        0x070 wheel_input: [f32; 10],
        0x098 wheel_angle: [f32; 10],
        /// STEERING_ANGLE_ARRAY, degrees by speed.
        0x0c0 steering_angle: [f32; 10],
        0x0e8 steering_angle_max_speed: f32,
        /// STEERING_SPEED_ARRAY, degrees per second by speed.
        0x0ec steering_speed: [f32; 10],
        0x114 steering_speed_max_speed: f32,
        0x118 steering_return_speed: f32,
    }

    /// ENGDATA record.
    pub struct Engine: 0xb0 {
        0x000 name: String = name,
        0x01c fuel_cutoff: f32,
        0x020 engine_braking: f32,
        0x024 torque_modifier: f32,
        0x028 roughness: f32,
        /// Speed of the greatest power, derived by the loader (`car-drivetrain.md` 3).
        0x02c peak_rpm: f32,
        0x030 max_rpm: f32,
        0x034 capacity: f32,
        0x038 tickover_rpm: f32,
        /// Torque at 0, 1000, 2000 ... rpm.
        0x03c torque: [f32; 18],
        0x084 max_turbo_pressure: f32,
        0x088 flywheel_mass: f32,
        0x08c flywheel_radius: f32,
        0x090 accelerator_speed: f32,
        0x094 turbos: u8,
        0x095 cylinders: u8,
        /// 0 NORMAL, 1 TURBO, 2 SUPER_CHARGER.
        0x098 aspiration: i32,
        0x0a0 turbo_mass: f32,
        0x0a4 inverse_turbo_mass: f32,
        0x0ac max_delta_fuelflow: f32,
    }

    /// TYREDATA record. A table that the record does not author is taken from the nearest ancestor that has it.
    pub struct Tyre: 0x58 {
        0x000 name: String = name,
        0x014 parent: Option<TyreId>,
        0x018 road_grip: f32,
        0x01c offroad_grip: f32,
        0x020 wet_grip_percentage: f32,
        /// A wheel this far above the ground still grips, m.
        0x024 grip_depth: f32,
        0x028 radius: f32,
        0x02c patch_length: f32,
        0x030 width: f32,
        0x034 mass: f32,
        0x038 inverse_mass: f32,
        0x03c inverse_radius: f32,
        0x040 rolling_resistance: f32,
        /// 9 rows of angle and 10 values.
        0x044 longitudinal: Option<Box<[[f32; 11]; 9]>>,
        /// 10 rows of angle and 20 values.
        0x048 lateral: Option<Box<[[f32; 21]; 10]>>,
        0x04c vertical_load: Option<Box<[f32; 10]>>,
        0x050 camber_thrust: Option<Box<[f32; 10]>>,
    }

    /// MATDATA record.
    pub struct Material: 0x28 {
        0x000 name: String = name,
        0x014 sparkable: u8,
        /// 0: a prop of this material never gets a body.
        0x015 moveable: u8,
        0x018 mass_scaling_factor: f32,
    }

    /// BODYDATA record. Its lists are its own; [`Records::masses`] and [`Records::spheres`] look for them in the ancestors too. Masses and aerofoils
    /// stand in reverse file order: it decides the rounding of the sums.
    pub struct BodyRecord: 0x58 {
        /// GENERIC_BODY_FLAG: a body for props.
        0x000 generic: u8,
        0x001 name: String = |m, at| name(m, at + 1),
        0x018 parent: Option<BodyRecordId>,
        0x020 masses: Vec<MassElement> = |m, at| m.linked_list(at + 0x20, 0x18),
        0x024 aerofoils: Vec<Aerofoil> = |m, at| m.linked_list(at + 0x24, 0x78),
        /// Collision spheres (x, y, z, radius); the +x half of a car.
        0x028 spheres: Vec<Vec4> = |m, at| spheres(m, at + 0x28),
        /// MODEL_CD_FACTOR.
        0x03c drag_factor: f32,
        /// MODEL_DOWNFORCE_FACTOR.
        0x040 downforce_factor: f32,
        0x048 mass_factor: f32,
        /// DIMENSIONS.
        0x04c dimensions: Vec3,
    }

    /// SURFACE.DAT row, 0x24 bytes (table 0x8f9574, 45 types).
    pub struct SurfaceType: 0x24 {
        /// Vibration effect, 0 none.
        0x00 rumble: i32,
        0x04 id: i32,
        /// EFFECT_TYPE (`effects.md` 4).
        0x08 effect: u8,
        /// SURFACE_SCALE_BUMPS.
        0x09 scale_bumps: u8,
        /// VALID_RACING_SURFACE.
        0x0a racing: u8,
        0x0c drag: f32,
        0x10 friction: f32,
        0x14 bump_amplitude: f32,
        0x18 bump_frequency: f32,
        /// SURFACE_AI_GRIP_MODIFIER.
        0x1c ai_grip: f32,
        0x20 sink: f32,
    }
}

/// All records a race uses. Two cars with the same engine share one record.
#[derive(Clone, Debug, Default)]
#[allow(missing_docs)]
pub struct Records {
    pub cars: Vec<CarRecord>,
    pub setups: Vec<Setup>,
    pub controls: Vec<Control>,
    pub brakes: Vec<Brakes>,
    pub bodies: Vec<BodyRecord>,
    pub engines: Vec<Engine>,
    pub gearboxes: Vec<Gearbox>,
    pub materials: Vec<Material>,
    pub tyres: Vec<Tyre>,
    /// By surface id.
    pub surfaces: Vec<SurfaceType>,
}

impl Records {
    /// The record itself and its ancestors.
    fn line(&self, body: BodyRecordId) -> impl Iterator<Item = &BodyRecord> {
        let at = |id: BodyRecordId| &self.bodies[id.i()];
        std::iter::successors(Some(at(body)), move |b| b.parent.map(at))
    }

    /// 0x51e7c0: the mass list of a body or of the nearest ancestor that has one.
    pub fn masses(&self, body: BodyRecordId) -> &[MassElement] {
        self.line(body)
            .map(|b| &b.masses[..])
            .find(|l| !l.is_empty())
            .unwrap_or_default()
    }

    /// 0x51e7e0: the collision spheres of a body or of the nearest ancestor that has some.
    pub fn spheres(&self, body: BodyRecordId) -> &[Vec4] {
        self.line(body)
            .map(|b| &b.spheres[..])
            .find(|l| !l.is_empty())
            .unwrap_or_default()
    }
}
