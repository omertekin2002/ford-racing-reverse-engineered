//! The databases of the cars, `DATA/ASCII/CARS/` and `ENGSND.DAT`, in the order 0x51dbe0 loads them.
//!
//! Records keep the order of their file. The original puts each new record at the head of its list (only CARDATA's keep
//! the file's order), and looks names up from the head: of two records with one name the later one is found.

use super::names::{
    AEROFOILS, ASPIRATIONS, CLASSES, DIFFERENTIALS, DRIVES, ENGINE_PLACES, ENGINE_SAMPLES, LIVERIES, MASSES,
    PERFORMANCES, SOUND_FADES, SPEECH, THEMES, TRANSMISSIONS, TYRE_SAMPLES,
};
use super::{Files, Result, Scanner, Tag, with_file};
use fr3_base::mem::{self, Diff, Field, Id, Kind, Loader, Original};
use fr3_base::vec::vec3;
use fr3_base::{Vec3, Vec4, original, r};

macro_rules! kinds {
    ($($(#[$m:meta])* $name:ident $label:literal, $id:ident;)*) => {$(
        $(#[$m])*
        #[derive(Debug)]
        pub enum $name {}
        impl Kind for $name {
            const NAME: &'static str = $label;
        }
        #[doc = concat!("Index of a ", $label, " record in [`Databases`].")]
        pub type $id = Id<$name>;
    )*};
}
kinds! {
    /// CARSETUP.DAT.
    SetupKind "CARSETUP", SetupId;
    /// CTRLDATA.DAT.
    ControlKind "CTRLDATA", ControlId;
    /// BRAKDATA.DAT.
    BrakeKind "BRAKDATA", BrakesId;
    /// BODYDATA.DAT.
    BodyKind "BODYDATA", BodyRecordId;
    /// ENGDATA.DAT.
    EngineKind "ENGDATA", EngineId;
    /// GEARDATA.DAT.
    GearboxKind "GEARDATA", GearboxId;
    /// TYREDATA.DAT.
    TyreKind "TYREDATA", TyreId;
    /// ENGSND.DAT.
    SoundKind "ENGSND", EngineSoundId;
}

/// Room for a name in most records.
const NAME: usize = 0x14;

fn name(m: &Loader, at: u32) -> Result<String, mem::Error> {
    m.string(at, NAME as u32)
}

/// The collision spheres, 0x18 bytes each: x, y, z, 0, radius, next.
fn spheres(m: &Loader, head: u32) -> Result<Vec<Vec4>, mem::Error> {
    let mut v = Vec::new();
    let mut p = m.ptr(head)?;
    while p != 0 {
        let [x, y, z, _, w]: [f32; 5] = m.get(p)?;
        v.push(Vec4 { x, y, z, w });
        p = m.ptr(p + 0x14)?;
    }
    Ok(v)
}

/// The key of a text (`TXT_...`). The original holds its number (0x42ecb0); an image holds a pointer to the name when
/// it was made by `formats-content_dump.py`, else nothing usable: then the two are not compared.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct TextKey(pub String);

impl Field for TextKey {
    fn zero() -> Self {
        Self::default()
    }
    fn diff(&self, other: &Self, d: &mut Diff) {
        if !self.0.is_empty() && !other.0.is_empty() {
            self.0.diff(&other.0, d);
        }
    }
}

impl Original for TextKey {
    const SIZE: u32 = 4;
    fn load(m: &Loader, at: u32) -> Result<Self, mem::Error> {
        Ok(Self(m.string(m.ptr(at)?, 64).unwrap_or_default()))
    }
}

original! {
    /// CARSETUP record. Pairs are (front, rear).
    pub struct Setup: 0x130 {
        0x000 name: String = name,
        /// Rows of GEARING_ARRAY: reverse, final drive and the forward gears.
        0x014 gear_rows: u8,
        /// RELAXATION_LENGTH.
        0x018 relaxation_length: f32,
        /// GEARING_ARRAY by gear number + 1: reverse, final drive, gear 1 ...
        0x01c ratios: [f32; 9],
        /// BRAKE_PAD_FRICTION.
        0x048 brake_pad_friction: [f32; 2],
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
        /// Kind of the MASS line, an index of [`MASSES`]: BALLAST.
        0x114 ballast_kind: i32,
        /// Position of the MASS line: the BALLAST of the body is put here.
        0x118 ballast_position: Vec3,
        /// Mass of that line, kg.
        0x128 ballast_mass: f32,
    }

    /// CTRLDATA record: steering tables of ten values each. The files give pairs, whose first numbers are not kept.
    pub struct Control: 0x11c {
        0x000 name: String = name,
        0x014 parent: Option<ControlId>,
        /// Factor of the steering angle, 1.0.
        0x018 angle_factor: f32,
        /// Factor of the steering rate, 1.0.
        0x01c rate_factor: f32,
        0x020 dpad_input: [f32; 10],
        /// JOYPAD_PC_INPUT_ARRAY.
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

    /// BRAKDATA record.
    pub struct Brakes: 0x34 {
        0x000 name: String = name,
        0x014 speed: f32,
        /// Front, rear.
        0x01c radius: [f32; 2],
        0x028 max_force: [f32; 2],
        0x030 additional_braking: f32,
    }

    /// ENGDATA record.
    pub struct Engine: 0xb0 {
        0x000 name: String = name,
        /// LOCATION_TYPE, an index of [`ENGINE_PLACES`].
        0x014 place: u8,
        0x018 parent: Option<EngineId>,
        0x01c fuel_cutoff: f32,
        0x020 engine_braking: f32,
        0x024 torque_modifier: f32,
        0x028 roughness: f32,
        /// Speed of the greatest power, derived from the torque by the loader (`car-drivetrain.md` 3).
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
        /// Index of [`ASPIRATIONS`].
        0x098 aspiration: i32,
        0x09c max_airflow: f32,
        0x0a0 turbo_mass: f32,
        /// 1 / turbo mass, 1 when that is 0.
        0x0a4 inverse_turbo_mass: f32,
        0x0a8 max_fuelflow: f32,
        0x0ac max_delta_fuelflow: f32,
    }

    /// GEARDATA record.
    pub struct Gearbox: 0x34 {
        0x000 name: String = name,
        0x014 clutch_speed: f32,
        0x018 clutch_max_power: f32,
        0x01c torque_shift: f32,
        /// Share of the front axle with all-wheel drive.
        0x020 drive_split: f32,
        /// Index of [`TRANSMISSIONS`].
        0x024 transmission: i32,
        /// Index of [`DIFFERENTIALS`].
        0x028 differential: i32,
        /// Index of [`DRIVES`].
        0x02c drive: i32,
        /// Traction control.
        0x030 anti_wheelspin: u8,
        /// ABS.
        0x031 anti_wheelskid: u8,
    }

    /// The sounds of a tyre, 0x2d0 bytes, by index of [`TYRE_SAMPLES`].
    pub struct TyreSounds: 0x2d0 {
        /// SOUND_SAMPLE_MAX_VOLUME.
        0x03c max_volume: [f32; 15],
        /// Volume at 0 to 9.
        0x078 volume: [[f32; 10]; 15],
    }

    /// TYREDATA record. The tables behind pointers are not inherited: the user looks for them along the parents.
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
        0x054 sounds: Option<Box<TyreSounds>>,
    }

    /// MATDATA record.
    pub struct Material: 0x28 {
        0x000 name: String = name,
        0x014 sparkable: u8,
        0x015 moveable: u8,
        0x018 mass_scaling_factor: f32,
        /// COLOUR as stored: blue, the pointer's low byte, green, 255 (0x5218fb; nothing reads it).
        0x024 colour: mem::Raw,
    }

    /// One MASS line of a body, 0x1c bytes.
    pub struct MassElement: 0x1c {
        /// Index of [`MASSES`].
        0x00 kind: i32,
        0x04 position: Vec3,
        0x14 mass: f32,
    }

    /// One aerodynamic surface of a body, 0x7c bytes.
    pub struct Aerofoil: 0x7c {
        /// Index of [`AEROFOILS`].
        0x00 kind: i32,
        0x04 area: f32,
        0x08 normal: Vec3,
        /// The authored corners P1 and P2.
        0x18 p1: Vec3,
        0x28 p2: Vec3,
        /// The two corners that move with the spoiler angle.
        0x38 w1: Vec3,
        0x48 w2: Vec3,
        0x58 p3: Vec3,
        0x68 p4: Vec3,
    }

    /// BODYDATA record. The lists are in memory order, the reverse of the file's (it decides the rounding of the sums);
    /// aerofoils are inherited, the other two lists are looked for along the parents by their users.
    pub struct BodyRecord: 0x78 {
        /// GENERIC_BODY_FLAG: a body for props.
        0x000 generic: u8,
        0x001 name: String = |m, at| name(m, at + 1),
        0x018 parent: Option<BodyRecordId>,
        /// OPEN_TOP.
        0x01c open_top: u8,
        0x020 masses: Vec<MassElement> = |m, at| m.linked_list(at + 0x20, 0x18),
        0x024 aerofoils: Vec<Aerofoil> = |m, at| m.linked_list(at + 0x24, 0x78),
        /// Collision spheres (x, y, z, radius); the +x half of a car. In file order.
        0x028 spheres: Vec<Vec4> = |m, at| spheres(m, at + 0x28),
        /// BUMPER_HEIGHT.
        0x030 bumper_height: [f32; 2],
        /// MODEL_CD_FACTOR.
        0x03c drag_factor: f32,
        /// MODEL_DOWNFORCE_FACTOR.
        0x040 downforce_factor: f32,
        /// Sum of the body's own MASS lines.
        0x044 mass: f32,
        0x048 mass_factor: f32,
        /// DIMENSIONS, or the box of the collision spheres when the file has 0 0 0.
        0x04c dimensions: Vec3,
        /// OBJECT_3D_SHAPE: folder in `3DDATA/CARS` and name of the main shape.
        0x05c shape: String = |m, at| name(m, at + 0x5c),
    }

    /// One SOUND_INFO of an engine sound, 0x2c bytes.
    pub struct EngineSample: 0x2c {
        /// Index of [`ENGINE_SAMPLES`].
        0x00 kind: i32,
        0x04 rpm_to_hz: f32,
        0x08 start_rpm: f32,
        0x0c max_volume: f32,
        /// SOUND_SAMPLE_EDIT_POINTS, 0 0 1 1 when they are missing.
        0x14 points: [f32; 4],
    }

    /// ENGSND record.
    pub struct EngineSound: 0xec {
        /// Bank in `SND/`.
        0x000 bank: String = |m, at| m.string(at, 0x40),
        0x040 name: String = |m, at| m.string(at + 0x40, 0x40),
        0x080 pitch_modifier: f32,
        /// CROSSFADE_INFO by index of [`SOUND_FADES`] - 1.
        0x09c high_load_in: [f32; 4],
        0x0b0 high_load_out: [f32; 4],
        0x0c4 low_load_in: [f32; 4],
        0x0d8 low_load_out: [f32; 4],
        /// Memory order, the reverse of the file's.
        0x0e8 samples: Vec<EngineSample> = |m, at| m.linked_list(at + 0xe8, 0x24),
    }

    /// One VALID_LIVERY of a car, 0x14 bytes.
    pub struct Livery: 0x14 {
        /// Name of the picture in `GRAPHICS/.../MATRIX`.
        0x00 picture: String = |m, at| m.string(at, 0x10),
        /// Index of [`LIVERIES`].
        0x10 letter: i32,
    }

    /// CARDATA record.
    pub struct Car: 0x1bc {
        /// Database index, the number of the car everywhere.
        0x000 index: u8,
        /// CAR_APPROVED.
        0x001 approved: u8,
        /// CAR_TYPE.
        0x003 name: String = |m, at| m.string(at + 3, 0x20),
        /// TOKEN_FILENAME.
        0x023 token: String = |m, at| m.string(at + 0x23, 0x10),
        /// CHALLENGE_FILENAME: race file in `GAMEPLAY/`.
        0x033 challenge: String = |m, at| m.string(at + 0x33, 0x10),
        /// INGAME_TEXT_ENUM.
        0x044 text: TextKey,
        /// TOKEN_TEXT_ENUM.
        0x048 token_text: TextKey,
        /// INGAME_SHORT_TEXT_ENUM.
        0x04c short_text: TextKey,
        /// VALID_LIVERY lines in file order, the first is the default choice.
        0x050 liveries: Vec<Livery> = |m, at| m.array(at + 0x50, usize::from(m.get::<u8>(at + 2)?)),
        /// CAR_GROUP_TYPE, an index of [`CLASSES`].
        0x154 class: i32,
        /// TIME_CAR_GROUP_TYPE, for the time tables.
        0x158 time_class: i32,
        /// CHALLENGE_THEME_TYPE, an index of [`THEMES`].
        0x15c theme: i32,
        /// SPEECH_TYPE, an index of [`SPEECH`].
        0x160 speech: i32,
        /// CAR_APPROXIMATE_TOP_SPEED.
        0x164 top_speed: f32,
        /// AI_LATERAL_GRIP_MODIFIER.
        0x168 ai_lateral_grip: f32,
        /// CAR_CAMERA_COLLISION_SPHERE_RADIUS: a camera nearer than this makes the car transparent.
        0x16c camera_sphere: f32,
        /// CAR_PERFORMANCE by index of [`PERFORMANCES`].
        0x170 performance: [f32; 7],
        /// CAR_MODEL_YEAR.
        0x190 year: u16,
        0x194 body: Option<BodyRecordId>,
        0x198 brakes: Option<BrakesId>,
        0x19c setup: Option<SetupId>,
        0x1a0 sound: Option<EngineSoundId>,
        0x1a4 control: Option<ControlId>,
        0x1a8 engine: Option<EngineId>,
        0x1ac gearbox: Option<GearboxId>,
        /// Front, rear.
        0x1b4 tyres: [Option<TyreId>; 2],
    }
}

/// All databases of the cars.
#[derive(Clone, Debug, Default)]
#[allow(missing_docs)]
pub struct Databases {
    pub cars: Vec<Car>,
    pub setups: Vec<Setup>,
    pub controls: Vec<Control>,
    pub brakes: Vec<Brakes>,
    pub bodies: Vec<BodyRecord>,
    pub engines: Vec<Engine>,
    pub gearboxes: Vec<Gearbox>,
    pub materials: Vec<Material>,
    pub tyres: Vec<Tyre>,
    pub sounds: Vec<EngineSound>,
}

/// A record that is found by its name.
trait Named {
    fn name(&self) -> &str;
}
macro_rules! named {
    ($($t:ty),*) => {$(impl Named for $t { fn name(&self) -> &str { &self.name } })*};
}
named!(Setup, Control, Brakes, BodyRecord, Engine, Gearbox, Tyre, EngineSound);

/// Finds a record as the original does: the last one with the name, without regard to case.
fn find<T: Named>(list: &[T], name: &str) -> Option<usize> {
    list.iter().rposition(|x| x.name().eq_ignore_ascii_case(name))
}

/// Reads a name and finds its record. The original stops when a car names a missing record.
fn link<T: Named, K>(s: &mut Scanner, list: &[T], size: usize) -> Result<Option<Id<K>>> {
    let name = s.word(size)?;
    match find(list, &name) {
        Some(i) => Ok(Some(Id::new(i))),
        None => Err(s.error(format_args!("can't find {name}"))),
    }
}

/// The record that a loader fills now; a file starts with the tag that makes one.
fn last<'a, T>(s: &Scanner, list: &'a mut [T]) -> Result<&'a mut T> {
    match list.last_mut() {
        Some(x) => Ok(x),
        None => Err(s.error("a value before the first record")),
    }
}

/// Splits off the record being filled, for looking at those before it.
fn current<'a, T>(s: &Scanner, list: &'a mut [T]) -> Result<(&'a mut T, &'a [T])> {
    match list.split_last_mut() {
        Some((x, before)) => Ok((x, before)),
        None => Err(s.error("a value before the first record")),
    }
}

/// INHERIT_TYPE: the parent among the records before this one.
fn parent<T: Named, K>(s: &mut Scanner, before: &[T]) -> Result<Id<K>> {
    let id = link(s, before, NAME)?;
    id.ok_or_else(|| s.error("no parent"))
}

impl Databases {
    /// Loads everything (0x51dbe0).
    pub fn load(files: Files) -> Result<Self> {
        let mut bodies = with_file(files, "DATA/ASCII/CARS/BODYDATA.DAT", bodies)?;
        let brakes = with_file(files, "DATA/ASCII/CARS/BRAKDATA.DAT", brakes)?;
        let sounds = with_file(files, "DATA/ASCII/ENGSND.DAT", engine_sounds)?;
        let controls = with_file(files, "DATA/ASCII/CARS/CTRLDATA.DAT", controls)?;
        let engines = with_file(files, "DATA/ASCII/CARS/ENGDATA.DAT", engines)?;
        let gearboxes = with_file(files, "DATA/ASCII/CARS/GEARDATA.DAT", gearboxes)?;
        let tyres = with_file(files, "DATA/ASCII/CARS/TYREDATA.DAT", tyres)?;
        let setups = with_file(files, "DATA/ASCII/CARS/CARSETUP.DAT", |s| setups(s, &mut bodies))?;
        let materials = with_file(files, "DATA/ASCII/CARS/MATDATA.DAT", materials)?;
        let mut all = Self {
            cars: Vec::new(),
            setups,
            controls,
            brakes,
            bodies,
            engines,
            gearboxes,
            materials,
            tyres,
            sounds,
        };
        all.cars = with_file(files, "DATA/ASCII/CARS/CARDATA.DAT", |s| cars(s, &all))?;
        Ok(all)
    }

    /// 0x51f620: a car by its CAR_TYPE.
    pub fn car(&self, name: &str) -> Option<&Car> {
        self.cars.iter().find(|c| c.name.eq_ignore_ascii_case(name))
    }

    /// 0x51e660: a body by its name.
    pub fn body(&self, name: &str) -> Option<BodyRecordId> {
        find(&self.bodies, name).map(Id::new)
    }

    /// A material by its name (0x521b..).
    pub fn material(&self, name: &str) -> Option<usize> {
        self.materials.iter().rposition(|m| m.name.eq_ignore_ascii_case(name))
    }

    /// The folder in `3DDATA/CARS` and the name of the main shape of a car.
    pub fn shape(&self, car: &Car) -> &str {
        car.body.map_or("", |b| &self.bodies[b.i()].shape)
    }
}

/// 0x51dc80.
fn bodies(s: &mut Scanner) -> Result<Vec<BodyRecord>> {
    let mut list: Vec<BodyRecord> = Vec::new();
    loop {
        match s.tag() {
            Tag::End => return Ok(list),
            Tag::Name("TYPE") => list.push(BodyRecord {
                name: s.word(NAME)?,
                mass_factor: 1.0,
                ..Field::zero()
            }),
            Tag::Name("GENERIC_BODY_FLAG") => last(s, &mut list)?.generic = s.int()? as u8,
            Tag::Name("INHERIT_TYPE") => {
                let (b, before) = current(s, &mut list)?;
                let id: BodyRecordId = parent(s, before)?;
                b.inherit(&before[id.i()]);
                b.parent = Some(id);
            }
            Tag::Name("MODEL_CD_FACTOR") => last(s, &mut list)?.drag_factor = s.float()?,
            Tag::Name("MODEL_DOWNFORCE_FACTOR") => last(s, &mut list)?.downforce_factor = s.float()?,
            Tag::Name("OBJECT_3D_SHAPE") => last(s, &mut list)?.shape = s.word(NAME)?,
            Tag::Name("OPEN_TOP") => last(s, &mut list)?.open_top = s.int()? as u8,
            Tag::Name("MASS") => {
                let b = last(s, &mut list)?;
                let kind = s.choice(&MASSES)?;
                let [mass, x, y, z] = s.floats()?;
                let position = vec3(x, y, z);
                b.masses.insert(0, MassElement { kind, position, mass });
                b.mass = (r(mass) + b.mass).s();
            }
            Tag::Name("AEROFOIL") => {
                let a = Aerofoil::read(s)?;
                last(s, &mut list)?.aerofoils.insert(0, a);
            }
            Tag::Name("BUMPER_HEIGHT") => last(s, &mut list)?.bumper_height = s.floats()?,
            Tag::Name("COLLISION_SPHERE") => {
                let [x, y, z, w] = s.floats()?;
                last(s, &mut list)?.spheres.push(Vec4 { x, y, z, w });
            }
            Tag::Name("DIMENSIONS") => {
                let [x, y, z] = s.floats()?;
                let b = last(s, &mut list)?;
                b.dimensions = vec3(x, y, z);
                if [x, y, z] == [0.0; 3] {
                    b.dimensions = b.sphere_box();
                }
            }
            tag => return s.unexpected(tag),
        }
    }
}

impl BodyRecord {
    /// 0x51e440.
    fn inherit(&mut self, from: &Self) {
        if self.aerofoils.is_empty() {
            for a in &from.aerofoils {
                let copy = Aerofoil {
                    p1: a.w1,
                    p2: a.w2,
                    ..a.clone()
                };
                self.aerofoils.insert(0, copy);
            }
        }
        self.open_top = from.open_top;
        self.bumper_height = from.bumper_height;
        self.drag_factor = from.drag_factor;
        self.downforce_factor = from.downforce_factor;
        self.dimensions = from.dimensions;
        if self.shape.is_empty() {
            self.shape.clone_from(&from.shape);
        }
    }

    /// Turns the first FRONT_SPOILER and the first REAR_SPOILER to these angles in degrees.
    pub fn set_spoilers(&mut self, angles: [f32; 2]) {
        const DEGREE: f32 = 0.017_453_292;
        for (kind, angle) in [(1, angles[0]), (8, angles[1])] {
            if let Some(a) = self.aerofoils.iter_mut().find(|a| a.kind == kind) {
                a.set_angle((r(angle) * DEGREE).s());
            }
        }
    }

    /// 0x51eaa0: size of the box around the collision spheres and the origin. A body whose spheres all have x >= 0 is
    /// mirrored.
    fn sphere_box(&self) -> Vec3 {
        let (mut lo, mut hi) = (Vec3::ZERO, Vec3::ZERO);
        let mut half = true;
        let grow = |lo: &mut f32, hi: &mut f32, x: f32, radius: f32| {
            let (a, b) = (r(x) - radius, r(x) + radius);
            if a < r(*lo) {
                *lo = a.s();
            }
            if b > r(*hi) {
                *hi = b.s();
            }
        };
        for p in &self.spheres {
            half &= p.x >= 0.0;
            grow(&mut lo.x, &mut hi.x, p.x, p.w);
            grow(&mut lo.y, &mut hi.y, p.y, p.w);
            grow(&mut lo.z, &mut hi.z, p.z, p.w);
        }
        if half {
            lo.x = -hi.x;
        }
        hi.minus(lo)
    }
}

impl Aerofoil {
    /// The AEROFOIL block of 0x51dc80: kind and four corners.
    fn read(s: &mut Scanner) -> Result<Self> {
        s.skip_tag();
        let kind = s.choice(&AEROFOILS)?;
        let mut corner = || {
            s.skip_tag();
            s.floats().map(|[x, y, z]| vec3(x, y, z))
        };
        let (p1, p2, p3, p4) = (corner()?, corner()?, corner()?, corner()?);
        let normal = p2.minus(p1).unit_fast().cross(p4.minus(p1).unit_fast());
        // Lengths of the sides P1-P4 and P2-P3 in the plane x = 0, and the mean width of the other two.
        let flat = |v: Vec3| r(vec3(0.0, v.y, v.z).length().s());
        let (left, right) = (flat(p4.minus(p1)), flat(p3.minus(p2)));
        let x = (((r(p2.x) - p1.x).abs() + (r(p3.x) - p4.x).abs()) * 0.5).s();
        let y = (((r(p2.y) - p1.y).abs() + (r(p3.y) - p4.y).abs()) * 0.5).s();
        let width = (r(x) * x + r(y) * y).sqrt().s();
        let area = ((left + right) * 0.5 * width).s();
        Ok(Self {
            kind,
            area,
            normal,
            p1,
            p2,
            w1: p1,
            w2: p2,
            p3,
            p4,
        })
    }

    /// 0x512900: turns the surface about its rear edge to `angle` (radians).
    pub fn set_angle(&mut self, angle: f32) {
        let front = self.p1.lerp(self.p2, 0.5);
        let back = self.p4.lerp(self.p3, 0.5);
        let width = self.p1.distance(self.p2).s();
        let depth = front.distance(back).s();
        self.normal = Vec3::from_yaw_pitch(0.0, (r(angle) + std::f32::consts::FRAC_PI_2).s());
        let middle = back.plus_scaled(Vec3::from_yaw_pitch(0.0, angle), depth);
        let across = self.p1.minus(self.p2).unit();
        self.w1 = middle.plus_scaled(across, r(width) * 0.5);
        self.w2 = middle.plus_scaled(across, r(width) * -0.5);
    }
}

/// 0x51ebd0.
fn brakes(s: &mut Scanner) -> Result<Vec<Brakes>> {
    let mut list: Vec<Brakes> = Vec::new();
    loop {
        match s.tag() {
            Tag::End => return Ok(list),
            Tag::Name("TYPE") => list.push(Brakes {
                name: s.word(NAME)?,
                ..Field::zero()
            }),
            Tag::Name("ADDITIONAL_BRAKING") => last(s, &mut list)?.additional_braking = s.float()?,
            Tag::Name("BRAKE_MAX_FORCE") => last(s, &mut list)?.max_force = s.floats()?,
            Tag::Name("BRAKE_RADIUS") => last(s, &mut list)?.radius = s.floats()?,
            Tag::Name("BRAKE_SPEED") => last(s, &mut list)?.speed = s.float()?,
            Tag::Name("INHERIT_TYPE") => {
                let (b, before) = current(s, &mut list)?;
                let id: BrakesId = parent(s, before)?;
                *b = Brakes {
                    name: std::mem::take(&mut b.name),
                    ..before[id.i()].clone()
                };
            }
            tag => return s.unexpected(tag),
        }
    }
}

/// 0x51fe30.
fn engine_sounds(s: &mut Scanner) -> Result<Vec<EngineSound>> {
    let mut list: Vec<EngineSound> = Vec::new();
    loop {
        match s.tag() {
            Tag::End => return Ok(list),
            Tag::Name("NAME") => list.push(EngineSound {
                name: s.word(0x40)?,
                ..Field::zero()
            }),
            Tag::Name("BANK") => last(s, &mut list)?.bank = s.word(0x40)?,
            Tag::Name("ENGINE_PITCH_MODIFIER") => last(s, &mut list)?.pitch_modifier = s.float()?,
            Tag::Name("CROSSFADE_INFO") => {
                s.skip_tag();
                let fade = s.choice(&SOUND_FADES)?;
                let e = last(s, &mut list)?;
                *match fade {
                    1 => &mut e.high_load_in,
                    2 => &mut e.high_load_out,
                    3 => &mut e.low_load_in,
                    4 => &mut e.low_load_out,
                    _ => return Err(s.error("no fade")),
                } = s.floats()?;
            }
            Tag::Name("SOUND_INFO") => {
                s.skip_tag();
                let kind = s.choice(&ENGINE_SAMPLES)?;
                let mut points = [0.0, 0.0, 1.0, 1.0];
                if s.tag() == Tag::Name("SOUND_SAMPLE_EDIT_POINTS") {
                    points = s.floats()?;
                    s.skip_tag();
                }
                let start_rpm = s.float()?;
                s.skip_tag();
                let rpm_to_hz = s.float()?;
                s.skip_tag();
                let max_volume = s.float()?;
                let sample = EngineSample {
                    kind,
                    rpm_to_hz,
                    start_rpm,
                    max_volume,
                    points,
                };
                last(s, &mut list)?.samples.insert(0, sample);
            }
            tag => return s.unexpected(tag),
        }
    }
}

/// Ten pairs, of which the second numbers count.
fn pairs(s: &mut Scanner) -> Result<[f32; 10]> {
    let mut v = [0.0; 10];
    for y in &mut v {
        [_, *y] = s.floats()?;
    }
    Ok(v)
}

/// 0x5206b0.
fn controls(s: &mut Scanner) -> Result<Vec<Control>> {
    let mut list: Vec<Control> = Vec::new();
    loop {
        match s.tag() {
            Tag::End => return Ok(list),
            Tag::Name("TYPE") => list.push(Control {
                name: s.word(NAME)?,
                angle_factor: 1.0,
                rate_factor: 1.0,
                ..Field::zero()
            }),
            Tag::Name("DPAD_INPUT_ARRAY") => last(s, &mut list)?.dpad_input = pairs(s)?,
            Tag::Name("JOYPAD_PC_INPUT_ARRAY") => last(s, &mut list)?.joypad_input = pairs(s)?,
            Tag::Name("JOYPAD_PS2_INPUT_ARRAY" | "JOYPAD_XBOX_INPUT_ARRAY") => {
                pairs(s)?;
            }
            Tag::Name("WHEEL_INPUT_ARRAY") => last(s, &mut list)?.wheel_input = pairs(s)?,
            Tag::Name("WHEEL_ANGLE_ARRAY") => last(s, &mut list)?.wheel_angle = pairs(s)?,
            Tag::Name("STEERING_ANGLE_ARRAY") => last(s, &mut list)?.steering_angle = pairs(s)?,
            Tag::Name("STEERING_SPEED_ARRAY") => last(s, &mut list)?.steering_speed = pairs(s)?,
            Tag::Name("STEERING_ANGLE_MAX_SPEED") => last(s, &mut list)?.steering_angle_max_speed = s.float()?,
            Tag::Name("STEERING_SPEED_MAX_SPEED") => last(s, &mut list)?.steering_speed_max_speed = s.float()?,
            Tag::Name("STEERING_RETURN_SPEED") => last(s, &mut list)?.steering_return_speed = s.float()?,
            Tag::Name("INHERIT_TYPE") => {
                // 0x520a90: everything but the d-pad table and the two factors.
                let (c, before) = current(s, &mut list)?;
                let id: ControlId = parent(s, before)?;
                *c = Control {
                    name: std::mem::take(&mut c.name),
                    parent: Some(id),
                    angle_factor: c.angle_factor,
                    rate_factor: c.rate_factor,
                    dpad_input: c.dpad_input,
                    ..before[id.i()].clone()
                };
            }
            tag => return s.unexpected(tag),
        }
    }
}

/// 0x520ba0.
fn engines(s: &mut Scanner) -> Result<Vec<Engine>> {
    let mut list: Vec<Engine> = Vec::new();
    loop {
        match s.tag() {
            Tag::End => return Ok(list),
            Tag::Name("TYPE") => list.push(Engine {
                name: s.word(NAME)?,
                ..Field::zero()
            }),
            Tag::Name("ACCELERATOR_SPEED") => last(s, &mut list)?.accelerator_speed = s.float()?,
            Tag::Name("ASPIRATION_TYPE") => last(s, &mut list)?.aspiration = s.choice(&ASPIRATIONS)?,
            Tag::Name("CAPACITY") => last(s, &mut list)?.capacity = s.float()?,
            Tag::Name("ENGINE_BRAKING") => last(s, &mut list)?.engine_braking = s.float()?,
            Tag::Name("FLYWHEEL_MASS") => last(s, &mut list)?.flywheel_mass = s.float()?,
            Tag::Name("FLYWHEEL_RADIUS") => last(s, &mut list)?.flywheel_radius = s.float()?,
            Tag::Name("FUEL_CUTOFF") => last(s, &mut list)?.fuel_cutoff = s.float()?,
            Tag::Name("LOCATION_TYPE") => last(s, &mut list)?.place = s.choice(&ENGINE_PLACES)? as u8,
            Tag::Name("MAX_AIRFLOW") => last(s, &mut list)?.max_airflow = s.float()?,
            Tag::Name("MAX_DELTA_FUELFLOW") => last(s, &mut list)?.max_delta_fuelflow = s.float()?,
            Tag::Name("MAX_FUELFLOW") => last(s, &mut list)?.max_fuelflow = s.float()?,
            Tag::Name("MAX_RPM") => last(s, &mut list)?.max_rpm = s.float()?,
            Tag::Name("MAX_TURBO_PRESSURE") => last(s, &mut list)?.max_turbo_pressure = s.float()?,
            Tag::Name("NUMBER_OF_CYLINDERS") => last(s, &mut list)?.cylinders = s.int()? as u8,
            Tag::Name("NUMBER_OF_TURBOS") => last(s, &mut list)?.turbos = s.int()? as u8,
            Tag::Name("ROUGHNESS") => last(s, &mut list)?.roughness = s.float()?,
            Tag::Name("TICKOVER_RPM") => last(s, &mut list)?.tickover_rpm = s.float()?,
            Tag::Name("TORQUE_ARRAY") => last(s, &mut list)?.read_torque(s)?,
            Tag::Name("TORQUE_MODIFIER") => last(s, &mut list)?.torque_modifier = s.float()?,
            Tag::Name("TURBO_MASS") => {
                let e = last(s, &mut list)?;
                e.turbo_mass = s.float()?;
                e.inverse_turbo_mass = if e.turbo_mass == 0.0 {
                    1.0
                } else {
                    (r(1.0) / e.turbo_mass).s()
                };
            }
            Tag::Name("INHERIT_TYPE") => {
                let (e, before) = current(s, &mut list)?;
                let id: EngineId = parent(s, before)?;
                *e = Engine {
                    name: std::mem::take(&mut e.name),
                    parent: Some(id),
                    ..before[id.i()].clone()
                };
            }
            tag => return s.unexpected(tag),
        }
    }
}

impl Engine {
    /// TORQUE_ARRAY: pairs of speed and torque up to MAX_RPM, which the file gives before. Finds the speed of the
    /// greatest power in steps of 500 rpm; when it is within 1500 rpm of MAX_RPM it becomes MAX_RPM - 1500.
    fn read_torque(&mut self, s: &mut Scanner) -> Result<()> {
        self.torque = [0.0; 18];
        let rows = ((r(self.max_rpm) + 250.0) * 0.001f32).to_i32() + 1;
        for i in 0..rows.max(0) as usize {
            let [_, torque] = s.floats()?;
            *self.torque.get_mut(i).ok_or_else(|| s.error("too many torques"))? = torque;
        }
        let (mut best, mut rpm) = (0.0, 0.0f32);
        while r(rpm) < r(self.max_rpm) {
            let row = ((r(rpm) + 5.0) * 0.001f32).to_i32();
            let power = (r(rpm) * self.torque[row as usize] * 0.000_190_403_66_f32).s();
            if best < power {
                best = power;
                self.peak_rpm = rpm;
            }
            rpm = (r(rpm) + 500.0).s();
        }
        if (r(self.peak_rpm) - self.max_rpm).abs() < r(1500.0) {
            self.peak_rpm = (r(self.max_rpm) - 1500.0).s();
        }
        Ok(())
    }
}

/// 0x5215d0.
fn gearboxes(s: &mut Scanner) -> Result<Vec<Gearbox>> {
    let mut list: Vec<Gearbox> = Vec::new();
    loop {
        match s.tag() {
            Tag::End => return Ok(list),
            Tag::Name("TYPE") => list.push(Gearbox {
                name: s.word(NAME)?,
                ..Field::zero()
            }),
            Tag::Name("ANTI_WHEELSKID") => last(s, &mut list)?.anti_wheelskid = r(s.float()?).to_i32() as u8,
            Tag::Name("ANTI_WHEELSPIN") => last(s, &mut list)?.anti_wheelspin = r(s.float()?).to_i32() as u8,
            Tag::Name("CLUTCH_MAX_POWER") => last(s, &mut list)?.clutch_max_power = s.float()?,
            Tag::Name("CLUTCH_SPEED") => last(s, &mut list)?.clutch_speed = s.float()?,
            Tag::Name("DIFF_TYPE") => last(s, &mut list)?.differential = s.choice(&DIFFERENTIALS)?,
            Tag::Name("DRIVE_SPLIT") => last(s, &mut list)?.drive_split = s.float()?,
            Tag::Name("DRIVE_TYPE") => last(s, &mut list)?.drive = s.choice(&DRIVES)?,
            Tag::Name("TORQUE_SHIFT") => last(s, &mut list)?.torque_shift = s.float()?,
            Tag::Name("TRANSMISSION_TYPE") => last(s, &mut list)?.transmission = s.choice(&TRANSMISSIONS)?,
            Tag::Name("INHERIT_TYPE") => {
                let (g, before) = current(s, &mut list)?;
                let id: GearboxId = parent(s, before)?;
                *g = Gearbox {
                    name: std::mem::take(&mut g.name),
                    ..before[id.i()].clone()
                };
            }
            tag => return s.unexpected(tag),
        }
    }
}

/// 0x521bd0.
fn tyres(s: &mut Scanner) -> Result<Vec<Tyre>> {
    /// Ten lines of an index and a value.
    fn indexed(s: &mut Scanner) -> Result<Box<[f32; 10]>> {
        let mut v = Box::new([0.0; 10]);
        for _ in 0..10 {
            let i = s.int()?;
            let x = s.float()?;
            *usize::try_from(i)
                .ok()
                .and_then(|i| v.get_mut(i))
                .ok_or_else(|| s.error("no such row"))? = x;
        }
        Ok(v)
    }
    /// Rows of numbers.
    fn table<const N: usize, const M: usize>(s: &mut Scanner) -> Result<Box<[[f32; N]; M]>> {
        let mut t = Box::new([[0.0; N]; M]);
        for row in t.iter_mut() {
            *row = s.floats()?;
        }
        Ok(t)
    }
    let mut list: Vec<Tyre> = Vec::new();
    loop {
        match s.tag() {
            Tag::End => return Ok(list),
            Tag::Name("TYPE") => list.push(Tyre {
                name: s.word(NAME)?,
                ..Field::zero()
            }),
            Tag::Name("CAMBER_THRUST") => last(s, &mut list)?.camber_thrust = Some(indexed(s)?),
            Tag::Name("VERTICAL_LOAD") => last(s, &mut list)?.vertical_load = Some(indexed(s)?),
            Tag::Name("LATERAL_COMBINED_VALUES") => last(s, &mut list)?.lateral = Some(table(s)?),
            Tag::Name("LONGITUDINAL_COMBINED_VALUES") => last(s, &mut list)?.longitudinal = Some(table(s)?),
            Tag::Name("MASS") => {
                let t = last(s, &mut list)?;
                t.mass = s.float()?;
                t.inverse_mass = (r(1.0) / t.mass).s();
            }
            Tag::Name("RADIUS") => {
                let t = last(s, &mut list)?;
                t.radius = s.float()?;
                t.inverse_radius = (r(1.0) / t.radius).s();
            }
            Tag::Name("OFFROAD_MAGIC_GRIP_NUMBER") => last(s, &mut list)?.offroad_grip = s.float()?,
            Tag::Name("ROAD_MAGIC_GRIP_NUMBER") => last(s, &mut list)?.road_grip = s.float()?,
            Tag::Name("ROLLING_RESISTANCE") => last(s, &mut list)?.rolling_resistance = s.float()?,
            Tag::Name("TYRE_GRIP_DEPTH") => last(s, &mut list)?.grip_depth = s.float()?,
            Tag::Name("TYRE_PATCH_LENGTH") => last(s, &mut list)?.patch_length = s.float()?,
            Tag::Name("WET_MAGIC_GRIP_PERCENTAGE") => last(s, &mut list)?.wet_grip_percentage = s.float()?,
            Tag::Name("WIDTH") => last(s, &mut list)?.width = s.float()?,
            Tag::Name("SOUND_INFO") => {
                let sounds = last(s, &mut list)?
                    .sounds
                    .get_or_insert_with(|| Box::new(Field::zero()));
                sounds.read(s)?;
            }
            Tag::Name("INHERIT_TYPE") => {
                // 0x522440: the numbers, not the tables.
                let (t, before) = current(s, &mut list)?;
                let id: TyreId = parent(s, before)?;
                let from = &before[id.i()];
                *t = Tyre {
                    name: std::mem::take(&mut t.name),
                    parent: Some(id),
                    longitudinal: t.longitudinal.take(),
                    lateral: t.lateral.take(),
                    vertical_load: t.vertical_load.take(),
                    camber_thrust: t.camber_thrust.take(),
                    sounds: t.sounds.take(),
                    ..*from
                };
            }
            tag => return s.unexpected(tag),
        }
    }
}

impl TyreSounds {
    /// SOUND_INFO: a table of volumes, or the name of a sound given before, whose values are used again.
    fn read(&mut self, s: &mut Scanner) -> Result<()> {
        s.skip_tag();
        let kind = s.choice(&TYRE_SAMPLES)? as usize;
        if s.tag() == Tag::Name("VALUE") {
            for _ in 0..s.int()? {
                let i = s.int()?;
                let x = s.float()?;
                *usize::try_from(i)
                    .ok()
                    .and_then(|i| self.volume[kind].get_mut(i))
                    .ok_or_else(|| s.error("no such volume"))? = x;
            }
            s.skip_tag();
            self.max_volume[kind] = s.float()?;
        } else {
            let from = s.choice(&TYRE_SAMPLES)? as usize;
            self.volume[kind] = self.volume[from];
            self.max_volume[kind] = self.max_volume[from];
        }
        Ok(())
    }
}

/// 0x5224e0. Sets the spoiler angles of the bodies.
fn setups(s: &mut Scanner, bodies: &mut [BodyRecord]) -> Result<Vec<Setup>> {
    let mut list: Vec<Setup> = Vec::new();
    let mut body = 0;
    loop {
        match s.tag() {
            Tag::End => return Ok(list),
            Tag::Name("CAR_TYPE") => {
                let name = s.word(NAME)?;
                body = find(bodies, &name).ok_or_else(|| s.error(format_args!("no body {name}")))?;
                list.push(Setup { name, ..Field::zero() });
            }
            Tag::Name("AEROFOIL_ANGLES") => {
                let angles: [f32; 2] = s.floats()?;
                last(s, &mut list)?.aerofoil_angles = angles;
                bodies[body].set_spoilers(angles);
            }
            Tag::Name("ANTI_DIVE_STIFFNESS") => last(s, &mut list)?.anti_dive = s.floats()?,
            Tag::Name("ANTI_ROLLBAR_STIFFNESS") => last(s, &mut list)?.anti_roll = s.floats()?,
            Tag::Name("BRAKE_DISTRIBUTION") => last(s, &mut list)?.brake_distribution = s.float()?,
            Tag::Name("BRAKE_PAD_FRICTION") => last(s, &mut list)?.brake_pad_friction = s.floats()?,
            Tag::Name("CAR_GROUND_CLEARANCE") => last(s, &mut list)?.ground_clearance = s.floats()?,
            Tag::Name("GEARING_ARRAY") => {
                let rows = s.int()?;
                let setup = last(s, &mut list)?;
                setup.gear_rows = rows as u8;
                for _ in 0..rows {
                    let gear = s.int()?;
                    let ratio = s.float()?;
                    *usize::try_from(gear + 1)
                        .ok()
                        .and_then(|i| setup.ratios.get_mut(i))
                        .ok_or_else(|| s.error("no such gear"))? = ratio;
                }
            }
            Tag::Name("INHERIT_TYPE") => {
                let (t, before) = current(s, &mut list)?;
                let id: SetupId = parent(s, before)?;
                *t = Setup {
                    name: std::mem::take(&mut t.name),
                    ..before[id.i()].clone()
                };
                bodies[body].set_spoilers(t.aerofoil_angles);
            }
            Tag::Name("MASS") => {
                let kind = s.choice(&MASSES)?;
                let [mass, x, y, z] = s.floats()?;
                let t = last(s, &mut list)?;
                (t.ballast_kind, t.ballast_mass, t.ballast_position) = (kind, mass, vec3(x, y, z));
            }
            Tag::Name("RELAXATION_LENGTH") => last(s, &mut list)?.relaxation_length = s.float()?,
            Tag::Name("SUSPENSION_DAMPING") => last(s, &mut list)?.damping = s.floats()?,
            Tag::Name("SUSPENSION_INNER_TIE_SPACING") => last(s, &mut list)?.inner_tie_spacing = s.floats()?,
            Tag::Name("SUSPENSION_LOWER_TIE_LENGTH") => last(s, &mut list)?.lower_tie = s.floats()?,
            Tag::Name("SUSPENSION_MAX_EXTENSION") => last(s, &mut list)?.max_extension = s.floats()?,
            Tag::Name("SUSPENSION_MIN_EXTENSION") => last(s, &mut list)?.min_extension = s.floats()?,
            Tag::Name("SUSPENSION_MOE") => last(s, &mut list)?.spring_moe = s.floats()?,
            Tag::Name("SUSPENSION_NATURAL_LENGTH") => {
                let t = last(s, &mut list)?;
                t.natural_length = s.floats()?;
                t.inverse_natural_length = t.natural_length.map(|x| (r(1.0) / x).s());
            }
            Tag::Name("SUSPENSION_OUTER_TIE_SPACING") => last(s, &mut list)?.outer_tie_spacing = s.floats()?,
            Tag::Name("SUSPENSION_UPPER_TIE_LENGTH") => last(s, &mut list)?.upper_tie = s.floats()?,
            Tag::Name("WHEEL_SPACING") => last(s, &mut list)?.wheel_spacing = s.floats()?,
            Tag::Name("WHEEL_TOE_IN") => last(s, &mut list)?.toe_in = s.floats()?,
            tag => return s.unexpected(tag),
        }
    }
}

/// 0x5218a0.
fn materials(s: &mut Scanner) -> Result<Vec<Material>> {
    let mut list: Vec<Material> = Vec::new();
    loop {
        match s.tag() {
            Tag::End => return Ok(list),
            Tag::Name("TYPE") => list.push(Material {
                name: s.word(NAME)?,
                mass_scaling_factor: 1.0,
                ..Field::zero()
            }),
            Tag::Name("COLOUR") => {
                for _ in 0..3 {
                    s.int()?;
                }
            }
            Tag::Name("MASS_SCALING_FACTOR") => last(s, &mut list)?.mass_scaling_factor = s.float()?,
            Tag::Name("MOVEABLE") => last(s, &mut list)?.moveable = s.int()? as u8,
            Tag::Name("SPARKABLE") => last(s, &mut list)?.sparkable = s.int()? as u8,
            tag => return s.unexpected(tag),
        }
    }
}

/// 0x51ee10.
fn cars(s: &mut Scanner, db: &Databases) -> Result<Vec<Car>> {
    /// Length of a name that links to another record.
    const LINK: usize = 0x40;
    let mut list: Vec<Car> = Vec::new();
    loop {
        match s.tag() {
            Tag::End => return Ok(list),
            Tag::Name("CAR_TYPE") => list.push(Car {
                index: list.len() as u8,
                name: s.word(0x20)?,
                ..Field::zero()
            }),
            Tag::Name("AI_LATERAL_GRIP_MODIFIER") => last(s, &mut list)?.ai_lateral_grip = s.float()?,
            Tag::Name("CAR_APPROVED") => last(s, &mut list)?.approved = s.int()? as u8,
            Tag::Name("CAR_APPROXIMATE_TOP_SPEED") => last(s, &mut list)?.top_speed = s.float()?,
            Tag::Name("CAR_BACK_TYRE_TYPE") => last(s, &mut list)?.tyres[1] = link(s, &db.tyres, LINK)?,
            Tag::Name("CAR_FRONT_TYRE_TYPE") => last(s, &mut list)?.tyres[0] = link(s, &db.tyres, LINK)?,
            Tag::Name("CAR_BODY_TYPE") => last(s, &mut list)?.body = link(s, &db.bodies, LINK)?,
            Tag::Name("CAR_BRAKE_TYPE") => last(s, &mut list)?.brakes = link(s, &db.brakes, LINK)?,
            Tag::Name("CAR_CONTROL_TYPE") => last(s, &mut list)?.control = link(s, &db.controls, LINK)?,
            Tag::Name("CAR_ENGINE_TYPE") => last(s, &mut list)?.engine = link(s, &db.engines, LINK)?,
            Tag::Name("CAR_GEARBOX_TYPE") => last(s, &mut list)?.gearbox = link(s, &db.gearboxes, LINK)?,
            Tag::Name("CAR_SETUP_TYPE") => last(s, &mut list)?.setup = link(s, &db.setups, LINK)?,
            Tag::Name("CAR_SOUND_TYPE") => last(s, &mut list)?.sound = link(s, &db.sounds, LINK)?,
            Tag::Name("CAR_CAMERA_COLLISION_SPHERE_RADIUS") => last(s, &mut list)?.camera_sphere = s.float()?,
            Tag::Name("CAR_GROUP_TYPE") => last(s, &mut list)?.class = s.choice(&CLASSES)?,
            Tag::Name("TIME_CAR_GROUP_TYPE") => last(s, &mut list)?.time_class = s.choice(&CLASSES)?,
            Tag::Name("CAR_MODEL_YEAR") => last(s, &mut list)?.year = s.int()? as u16,
            Tag::Name("CAR_PERFORMANCE") => {
                let bar = s.choice(&PERFORMANCES)? as usize;
                last(s, &mut list)?.performance[bar] = s.float()?;
            }
            Tag::Name("CHALLENGE_FILENAME") => last(s, &mut list)?.challenge = s.word(0x10)?,
            Tag::Name("TOKEN_FILENAME") => last(s, &mut list)?.token = s.word(0x10)?,
            Tag::Name("CHALLENGE_THEME_TYPE") => last(s, &mut list)?.theme = s.choice(&THEMES)?,
            Tag::Name("INGAME_SHORT_TEXT_ENUM") => last(s, &mut list)?.short_text = TextKey(s.word(0x40)?),
            Tag::Name("INGAME_TEXT_ENUM") => last(s, &mut list)?.text = TextKey(s.word(0x40)?),
            Tag::Name("TOKEN_TEXT_ENUM") => last(s, &mut list)?.token_text = TextKey(s.word(0x40)?),
            Tag::Name("SPEECH_TYPE") => last(s, &mut list)?.speech = s.choice(&SPEECH)?,
            Tag::Name("VALID_LIVERY") => {
                let letter = s.choice(&LIVERIES)?;
                // The rest of the line, cut to 14 letters.
                let picture = s.text(0x10)?;
                last(s, &mut list)?.liveries.push(Livery { picture, letter });
            }
            tag => return s.unexpected(tag),
        }
    }
}
