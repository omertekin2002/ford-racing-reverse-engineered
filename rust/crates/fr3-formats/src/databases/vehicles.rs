//! The ten vehicle databases in `DATA/ASCII/CARS/` and `resolveCarConfig`: lines 236–822 of `databases.ts`.

use std::borrow::Cow;
use std::collections::HashSet;

use super::Error;
use super::grammar::{
    Database, Directives, Pair, Row, Schema, TextDirective, Vec3, arity, boolean, count_value, fail, fields, id,
    identifier, inline, integer, is_js_line_terminator, mark, pair, parent, quad, real, records, rows, scalar, tagged,
    token_arity, vec3, whole,
};

/// `Math.fround`.
fn fround(value: f64) -> f64 {
    value as f32 as f64
}

/// Whether the cursor is at the next record (`:opener`) or the terminator.
fn at_record_end(input: &Directives<'_>, opener: &str) -> bool {
    input.peek().is_some_and(|tag| tag == opener || tag == "END")
}

schema! {
    /// `ENGDATA.DAT`'s scalar fields.
    EngineFields {
        "LOCATION_TYPE" => location_type: id,
        "ASPIRATION_TYPE" => aspiration_type: id,
        "FUEL_CUTOFF" => fuel_cutoff: scalar,
        "ENGINE_BRAKING" => engine_braking: scalar,
        "TORQUE_MODIFIER" => torque_modifier: scalar,
        "ROUGHNESS" => roughness: scalar,
        "MAX_RPM" => max_rpm: scalar,
        "CAPACITY" => capacity: scalar,
        "TICKOVER_RPM" => tickover_rpm: scalar,
        "MAX_TURBO_PRESSURE" => max_turbo_pressure: scalar,
        "FLYWHEEL_MASS" => flywheel_mass: scalar,
        "FLYWHEEL_RADIUS" => flywheel_radius: scalar,
        "ACCELERATOR_SPEED" => accelerator_speed: scalar,
        "NUMBER_OF_TURBOS" => number_of_turbos: whole,
        "NUMBER_OF_CYLINDERS" => number_of_cylinders: whole,
        "MAX_AIRFLOW" => max_airflow: scalar,
        "TURBO_MASS" => turbo_mass: scalar,
        "MAX_FUELFLOW" => max_fuelflow: scalar,
        "MAX_DELTA_FUELFLOW" => max_delta_fuelflow: scalar,
    }
}

/// An `ENGDATA.DAT` record.
#[derive(Clone, Debug, PartialEq)]
pub struct EngineRecord {
    pub id: String,
    pub parent_id: Option<String>,
    pub fields: EngineFields,
    pub torque_curve: Vec<Pair>,
    /// Sequential torque samples in the loader's 18-slot table, each `Math.fround`ed.
    pub torque: [f64; 18],
    pub peak_power_rpm: f64,
    pub inverse_turbo_mass: f64,
}

const RPM_SCALE: f64 = 0.001_f64 as f32 as f64;
const POWER_SCALE: f64 = 0.000_190_403_661_690_652_37_f64 as f32 as f64;

/// The tags `readEngine` adds a missing leading colon to, in the order its regular expression tries them.
const ENGINE_TAGS: [&str; 21] = [
    "INHERIT_TYPE",
    "TORQUE_ARRAY",
    "LOCATION_TYPE",
    "ASPIRATION_TYPE",
    "FUEL_CUTOFF",
    "ENGINE_BRAKING",
    "TORQUE_MODIFIER",
    "ROUGHNESS",
    "MAX_RPM",
    "CAPACITY",
    "TICKOVER_RPM",
    "MAX_TURBO_PRESSURE",
    "FLYWHEEL_MASS",
    "FLYWHEEL_RADIUS",
    "ACCELERATOR_SPEED",
    "NUMBER_OF_TURBOS",
    "NUMBER_OF_CYLINDERS",
    "MAX_AIRFLOW",
    "TURBO_MASS",
    "MAX_FUELFLOW",
    "MAX_DELTA_FUELFLOW",
];

/// Where JavaScript's multiline `^` matches: the start, and after each line terminator.
fn line_starts(text: &str) -> impl Iterator<Item = usize> + '_ {
    std::iter::once(0).chain(
        text.char_indices()
            .filter(|&(_, c)| is_js_line_terminator(c))
            .map(|(at, c)| at + c.len_utf8()),
    )
}

/// Whether multiline `$` matches at `rest`'s start: the end, or before a line terminator.
fn at_line_end(rest: &str) -> bool {
    rest.chars().next().is_none_or(is_js_line_terminator)
}

/// The length of a `[ \t]*` run.
fn blanks(text: &str) -> usize {
    text.len() - text.trim_start_matches([' ', '\t']).len()
}

/// `text.replace(/^([ \t]*)(INHERIT_TYPE|TORQUE_ARRAY|<engine fields>)(?=[ \t]|$|\/\/)/gm, "$1:$2")`: the real
/// engine tag reader matches known tag names even when the leading colon is omitted.
fn add_engine_colons(text: &str) -> String {
    let mut result = String::with_capacity(text.len());
    let mut copied = 0;
    for start in line_starts(text) {
        let at = start + blanks(&text[start..]);
        let rest = &text[at..];
        let matched = ENGINE_TAGS.iter().any(|tag| {
            rest.strip_prefix(tag)
                .is_some_and(|after| after.starts_with([' ', '\t']) || at_line_end(after) || after.starts_with("//"))
        });
        if matched {
            result.push_str(&text[copied..at]);
            result.push(':');
            copied = at;
        }
    }
    result.push_str(&text[copied..]);
    result
}

/// Parses `ENGDATA.DAT`, like TypeScript's `parseEngineDatabase`: `:TYPE` records (a repeated name keeps the first
/// record) with `:INHERIT_TYPE` copying the parent's fields and tables, and `:TORQUE_ARRAY` filling the 18-slot
/// torque table and deriving `peak_power_rpm` as loader 0x0052291c does.
pub fn parse_engine_database(text: &str) -> Result<Database<EngineRecord>, Error> {
    let read = tagged(&add_engine_colons(text))?;
    let mut input = Directives::new(&read.directives);
    records(&mut input, "TYPE", true, |name, previous, input| {
        let mut parent_id = None;
        let mut values = EngineFields::default();
        let mut torque_curve = Vec::new();
        let mut torque = [0.0; 18];
        let mut peak_power_rpm = 0.0;
        let mut inverse_turbo_mass = 0.0;
        while !at_record_end(input, "TYPE") {
            let directive = input.take(None)?;
            match directive.tag.as_str() {
                "INHERIT_TYPE" => {
                    let base: &EngineRecord = parent(directive, previous)?;
                    parent_id = Some(base.id.clone());
                    values = base.fields.clone();
                    torque_curve = base.torque_curve.clone();
                    torque = base.torque;
                    peak_power_rpm = base.peak_power_rpm;
                    inverse_turbo_mass = base.inverse_turbo_mass;
                }
                "TORQUE_ARRAY" => {
                    token_arity(directive, 0)?;
                    let max_rpm = fround(values.max_rpm.unwrap_or(0.0));
                    let count = ((max_rpm + 250.0) * RPM_SCALE).trunc() + 1.0;
                    if max_rpm < 0.0 || !count.is_finite() || count > 18.0 {
                        return Err(fail(directive, "MAX_RPM exceeds torque table bounds"));
                    }
                    torque_curve = rows(directive, count, pair)?;
                    let mut samples = [0.0; 18];
                    for (sample, [_, value]) in samples.iter_mut().zip(&torque_curve) {
                        *sample = fround(*value);
                    }
                    torque = samples;
                    // Loader 0x0052291c uses a strict comparison and retains the old derived field if no positive
                    // score displaces it.
                    let mut best_score = 0.0;
                    let mut rpm = 0.0;
                    while rpm < max_rpm {
                        let slot = ((rpm + 5.0) * RPM_SCALE).trunc() as usize;
                        let score = fround(rpm * samples.get(slot).copied().unwrap_or(0.0) * POWER_SCALE);
                        if score > best_score {
                            best_score = score;
                            peak_power_rpm = rpm;
                        }
                        rpm += 500.0;
                    }
                    if (peak_power_rpm - max_rpm).abs() < 1500.0 {
                        peak_power_rpm = fround(max_rpm - 1500.0);
                    }
                }
                _ => {
                    values.set(directive)?;
                    if directive.tag == "TURBO_MASS" {
                        let mass = fround(scalar(directive)?);
                        inverse_turbo_mass = if mass == 0.0 { 1.0 } else { fround(1.0 / mass) };
                    }
                }
            }
        }
        Ok(EngineRecord {
            id: name.to_owned(),
            parent_id,
            fields: values,
            torque_curve,
            torque,
            peak_power_rpm,
            inverse_turbo_mass,
        })
    })
}

schema! {
    /// `GEARDATA.DAT`'s fields.
    GearboxFields {
        "CLUTCH_SPEED" => clutch_speed: scalar,
        "CLUTCH_MAX_POWER" => clutch_max_power: scalar,
        "TORQUE_SHIFT" => torque_shift: scalar,
        "DRIVE_SPLIT" => drive_split: scalar,
        "TRANSMISSION_TYPE" => transmission_type: id,
        "DIFF_TYPE" => diff_type: id,
        "DRIVE_TYPE" => drive_type: id,
        "ANTI_WHEELSPIN" => anti_wheelspin: scalar,
        "ANTI_WHEELSKID" => anti_wheelskid: scalar,
    }
}

/// A `GEARDATA.DAT` record.
#[derive(Clone, Debug, PartialEq)]
pub struct GearboxRecord {
    pub id: String,
    pub parent_id: Option<String>,
    pub fields: GearboxFields,
}

/// Parses `GEARDATA.DAT`, like TypeScript's `parseGearboxDatabase`.
pub fn parse_gearbox_database(text: &str) -> Result<Database<GearboxRecord>, Error> {
    let read = tagged(text)?;
    let mut input = Directives::new(&read.directives);
    records(&mut input, "TYPE", false, |name, previous, input| {
        let mut parent_id = None;
        let mut values = GearboxFields::default();
        while !at_record_end(input, "TYPE") {
            let directive = input.take(None)?;
            if directive.tag == "INHERIT_TYPE" {
                let base: &GearboxRecord = parent(directive, previous)?;
                parent_id = Some(base.id.clone());
                values = base.fields.clone();
            } else {
                values.set(directive)?;
            }
        }
        Ok(GearboxRecord {
            id: name.to_owned(),
            parent_id,
            fields: values,
        })
    })
}

schema! {
    /// `TYREDATA.DAT`'s scalar fields.
    TyreFields {
        "ROAD_MAGIC_GRIP_NUMBER" => road_magic_grip_number: scalar,
        "OFFROAD_MAGIC_GRIP_NUMBER" => offroad_magic_grip_number: scalar,
        "WET_MAGIC_GRIP_PERCENTAGE" => wet_magic_grip_percentage: scalar,
        "TYRE_GRIP_DEPTH" => tyre_grip_depth: scalar,
        "RADIUS" => radius: scalar,
        "TYRE_PATCH_LENGTH" => tyre_patch_length: scalar,
        "WIDTH" => width: scalar,
        "MASS" => mass: scalar,
        "ROLLING_RESISTANCE" => rolling_resistance: scalar,
    }
}

/// A tyre's `:SOUND_INFO` block.
#[derive(Clone, Debug, PartialEq)]
pub struct TyreSound {
    pub sound_type: String,
    pub values: Vec<Pair>,
    pub start_rpm: f64,
}

/// A `TYREDATA.DAT` record.
#[derive(Clone, Debug, PartialEq)]
pub struct TyreRecord {
    pub id: String,
    pub parent_id: Option<String>,
    /// Authored scalars, with the loader's copy-at-declaration inheritance.
    pub fields: TyreFields,
    /// 9 rows of 11, the record's own or else the parent's (the accessors walk the parent chain only if the local
    /// table is absent).
    pub longitudinal_slip: Option<Vec<Vec<f64>>>,
    /// 10 rows of 21, or the parent's.
    pub lateral_slip: Option<Vec<Vec<f64>>>,
    /// 10 pairs, or the parent's.
    pub vertical_load: Option<Vec<Pair>>,
    /// 10 pairs, or the parent's.
    pub camber_thrust: Option<Vec<Pair>>,
    /// The record's sounds, or the parent's when it has none.
    pub sounds: Vec<TyreSound>,
}

pub(super) fn numeric_row(row: &(impl Row + ?Sized), columns: usize) -> Result<Vec<f64>, Error> {
    arity(row, columns)?;
    (0..columns).map(|index| real(row, index)).collect()
}

/// Parses `TYREDATA.DAT`, like TypeScript's `parseTyreDatabase`.
pub fn parse_tyre_database(text: &str) -> Result<Database<TyreRecord>, Error> {
    let read = tagged(text)?;
    let mut input = Directives::new(&read.directives);
    records(&mut input, "TYPE", false, |name, previous, input| {
        let mut base: Option<&TyreRecord> = None;
        let mut values = TyreFields::default();
        let (mut longitudinal_slip, mut lateral_slip, mut vertical_load, mut camber_thrust) = (None, None, None, None);
        let mut sounds = Vec::new();
        while !at_record_end(input, "TYPE") {
            let directive = input.take(None)?;
            match directive.tag.as_str() {
                "INHERIT_TYPE" => {
                    let record: &TyreRecord = parent(directive, previous)?;
                    values = record.fields.clone();
                    base = Some(record);
                }
                "LONGITUDINAL_COMBINED_VALUES" => {
                    token_arity(directive, 0)?;
                    longitudinal_slip = Some(rows(directive, 9.0, |row| numeric_row(row, 11))?);
                }
                "LATERAL_COMBINED_VALUES" => {
                    token_arity(directive, 0)?;
                    lateral_slip = Some(rows(directive, 10.0, |row| numeric_row(row, 21))?);
                }
                "VERTICAL_LOAD" => {
                    token_arity(directive, 0)?;
                    vertical_load = Some(rows(directive, 10.0, pair)?);
                }
                "CAMBER_THRUST" => {
                    token_arity(directive, 0)?;
                    camber_thrust = Some(rows(directive, 10.0, pair)?);
                }
                "SOUND_INFO" => {
                    mark(directive)?;
                    let sound_type = id(inline(input.take(Some("TYPE"))?)?)?;
                    let table = input.take(Some("VALUE"))?;
                    let count = count_value(table)?;
                    if count == 0.0 {
                        return Err(fail(table, "tyre sound requires at least one value"));
                    }
                    let values = rows(table, count, pair)?;
                    let start_rpm = scalar(inline(input.take(Some("START_RPM"))?)?)?;
                    sounds.push(TyreSound {
                        sound_type,
                        values,
                        start_rpm,
                    });
                }
                _ => values.set(directive)?,
            }
        }
        Ok(TyreRecord {
            id: name.to_owned(),
            parent_id: base.map(|base| base.id.clone()),
            fields: values,
            longitudinal_slip: longitudinal_slip.or_else(|| base.and_then(|base| base.longitudinal_slip.clone())),
            lateral_slip: lateral_slip.or_else(|| base.and_then(|base| base.lateral_slip.clone())),
            vertical_load: vertical_load.or_else(|| base.and_then(|base| base.vertical_load.clone())),
            camber_thrust: camber_thrust.or_else(|| base.and_then(|base| base.camber_thrust.clone())),
            sounds: if sounds.is_empty() {
                base.map(|base| base.sounds.clone()).unwrap_or_default()
            } else {
                sounds
            },
        })
    })
}

schema! {
    /// `CARDATA.DAT`'s fields.
    CarFields {
        "CAR_SETUP_TYPE" => car_setup_type: id,
        "CAR_BODY_TYPE" => car_body_type: id,
        "CAR_ENGINE_TYPE" => car_engine_type: id,
        "CAR_GEARBOX_TYPE" => car_gearbox_type: id,
        "CAR_BRAKE_TYPE" => car_brake_type: id,
        "CAR_FRONT_TYRE_TYPE" => car_front_tyre_type: id,
        "CAR_BACK_TYRE_TYPE" => car_back_tyre_type: id,
        "CAR_CONTROL_TYPE" => car_control_type: id,
        "CAR_OVERLAY_TYPE" => car_overlay_type: id,
        "CAR_GROUP_TYPE" => car_group_type: id,
        "TIME_CAR_GROUP_TYPE" => time_car_group_type: id,
        "CAR_SOUND_TYPE" => car_sound_type: id,
        "ICON_FILENAME" => icon_filename: id,
        "INGAME_TEXT_ENUM" => ingame_text_enum: id,
        "INGAME_SHORT_TEXT_ENUM" => ingame_short_text_enum: id,
        "CAR_APPROVED" => car_approved: boolean,
        "CAR_MODEL_YEAR" => car_model_year: whole,
        "CAR_APPROXIMATE_TOP_SPEED" => car_approximate_top_speed: scalar,
        "CAR_CAMERA_COLLISION_SPHERE_RADIUS" => car_camera_collision_sphere_radius: scalar,
        "AI_LATERAL_GRIP_MODIFIER" => ai_lateral_grip_modifier: scalar,
        "SPEECH_TYPE" => speech_type: id,
        "CHALLENGE_THEME_TYPE" => challenge_theme_type: id,
        "TOKEN_TEXT_ENUM" => token_text_enum: id,
        "CHALLENGE_FILENAME" => challenge_filename: id,
        "TOKEN_FILENAME" => token_filename: id,
    }
}

/// A car's `:CAR_PERFORMANCE <type> <value>`.
#[derive(Clone, Debug, PartialEq)]
pub struct CarPerformance {
    pub performance_type: String,
    pub value: f64,
}

/// A car's `:VALID_LIVERY <type> <stem>`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CarLivery {
    pub livery_type: String,
    pub stem: String,
}

/// A `CARDATA.DAT` record.
#[derive(Clone, Debug, PartialEq)]
pub struct CarRecord {
    pub id: String,
    pub fields: CarFields,
    pub performance: Vec<CarPerformance>,
    pub liveries: Vec<CarLivery>,
}

/// Parses `CARDATA.DAT`, like TypeScript's `parseCarDatabase`.
pub fn parse_car_database(text: &str) -> Result<Database<CarRecord>, Error> {
    let read = tagged(text)?;
    let mut input = Directives::new(&read.directives);
    records(&mut input, "CAR_TYPE", false, |name, _, input| {
        let mut values = CarFields::default();
        let mut performance = Vec::new();
        let mut liveries = Vec::new();
        while !at_record_end(input, "CAR_TYPE") {
            let directive = input.take(None)?;
            match directive.tag.as_str() {
                "CAR_PERFORMANCE" => {
                    arity(inline(directive)?, 2)?;
                    let performance_type = identifier(directive, 0)?;
                    performance.push(CarPerformance {
                        performance_type,
                        value: real(directive, 1)?,
                    });
                }
                "VALID_LIVERY" => {
                    arity(inline(directive)?, 2)?;
                    let livery_type = identifier(directive, 0)?;
                    liveries.push(CarLivery {
                        livery_type,
                        stem: identifier(directive, 1)?,
                    });
                }
                _ => values.set(directive)?,
            }
        }
        Ok(CarRecord {
            id: name.to_owned(),
            fields: values,
            performance,
            liveries,
        })
    })
}

/// A `:MASS <component> <mass> <x> <y> <z>` point mass.
#[derive(Clone, Debug, PartialEq)]
pub struct PointMass {
    pub component: String,
    pub mass: f64,
    pub position: Vec3,
}

fn point_mass(row: &(impl Row + ?Sized)) -> Result<PointMass, Error> {
    arity(row, 5)?;
    let component = identifier(row, 0)?;
    let mass = real(row, 1)?;
    Ok(PointMass {
        component,
        mass,
        position: [real(row, 2)?, real(row, 3)?, real(row, 4)?],
    })
}

schema! {
    /// `BODYDATA.DAT`'s fields.
    BodyFields {
        "GENERIC_BODY_FLAG" => generic_body_flag: boolean,
        "OPEN_TOP" => open_top: boolean,
        "DIMENSIONS" => dimensions: vec3,
        "MODEL_CD_FACTOR" => model_cd_factor: scalar,
        "MODEL_DOWNFORCE_FACTOR" => model_downforce_factor: scalar,
        "BUMPER_HEIGHT" => bumper_height: pair,
        "OBJECT_3D_SHAPE" => object_3d_shape: id,
    }
}

/// A body's `:COLLISION_SPHERE <x> <y> <z> <radius>`.
#[derive(Clone, Debug, PartialEq)]
pub struct CollisionSphere {
    pub position: Vec3,
    pub radius: f64,
}

/// A body's `:AEROFOIL` block: its `:TYPE` and four `:POSITION`s.
#[derive(Clone, Debug, PartialEq)]
pub struct Aerofoil {
    pub aerofoil_type: String,
    pub vertices: [Vec3; 4],
}

/// A `BODYDATA.DAT` record.
#[derive(Clone, Debug, PartialEq)]
pub struct BodyRecord {
    pub id: String,
    pub parent_id: Option<String>,
    pub fields: BodyFields,
    pub masses: Vec<PointMass>,
    pub collision_spheres: Vec<CollisionSphere>,
    pub aerofoils: Vec<Aerofoil>,
}

/// Parses `BODYDATA.DAT`, like TypeScript's `parseBodyDatabase`.
pub fn parse_body_database(text: &str) -> Result<Database<BodyRecord>, Error> {
    let read = tagged(text)?;
    let mut input = Directives::new(&read.directives);
    records(&mut input, "TYPE", false, |name, previous, input| {
        let mut parent_id = None;
        let mut values = BodyFields::default();
        let mut masses = Vec::new();
        let mut collision_spheres = Vec::new();
        let mut aerofoils = Vec::new();
        while !at_record_end(input, "TYPE") {
            let directive = input.take(None)?;
            match directive.tag.as_str() {
                "INHERIT_TYPE" => {
                    let base: &BodyRecord = parent(directive, previous)?;
                    parent_id = Some(base.id.clone());
                    // 0x520090 copies OPEN_TOP (+0x1c), dimensions and the model coefficients. GENERIC_BODY_FLAG
                    // (+0x00) and BUMPER_HEIGHT (+0x30/+0x34) are outside the copy.
                    values.open_top = base.fields.open_top;
                    values.dimensions = base.fields.dimensions;
                    values.model_cd_factor = base.fields.model_cd_factor;
                    values.model_downforce_factor = base.fields.model_downforce_factor;
                    if values.object_3d_shape.is_none() {
                        values.object_3d_shape.clone_from(&base.fields.object_3d_shape);
                    }
                    if aerofoils.is_empty() {
                        aerofoils.extend_from_slice(&base.aerofoils);
                    }
                }
                "MASS" => masses.push(point_mass(inline(directive)?)?),
                "COLLISION_SPHERE" => {
                    let [x, y, z, radius] = quad(inline(directive)?)?;
                    collision_spheres.push(CollisionSphere {
                        position: [x, y, z],
                        radius,
                    });
                }
                "AEROFOIL" => {
                    mark(directive)?;
                    let aerofoil_type = id(inline(input.take(Some("TYPE"))?)?)?;
                    let mut position = || vec3(inline(input.take(Some("POSITION"))?)?);
                    let vertices = [position()?, position()?, position()?, position()?];
                    aerofoils.push(Aerofoil {
                        aerofoil_type,
                        vertices,
                    });
                }
                _ => values.set(directive)?,
            }
        }
        Ok(BodyRecord {
            id: name.to_owned(),
            parent_id,
            fields: values,
            masses,
            collision_spheres,
            aerofoils,
        })
    })
}

schema! {
    /// `BRAKDATA.DAT`'s fields, as the parser collects them.
    BrakeFields {
        "BRAKE_SPEED" => brake_speed: scalar,
        "BRAKE_RADIUS" => brake_radius: pair,
        "BRAKE_MAX_FORCE" => brake_max_force: pair,
        "ADDITIONAL_BRAKING" => additional_braking: scalar,
    }
}

/// A `BRAKDATA.DAT` record.
#[derive(Clone, Debug, PartialEq)]
pub struct BrakeRecord {
    pub id: String,
    pub parent_id: Option<String>,
    pub brake_speed: f64,
    pub brake_radius: Pair,
    pub brake_max_force: Pair,
    /// 0 when neither the record nor its parent sets it.
    pub additional_braking: f64,
}

/// Parses `BRAKDATA.DAT`, like TypeScript's `parseBrakeDatabase`: every record needs `:BRAKE_SPEED`,
/// `:BRAKE_RADIUS` and `:BRAKE_MAX_FORCE`, its own or inherited.
pub fn parse_brake_database(text: &str) -> Result<Database<BrakeRecord>, Error> {
    let read = tagged(text)?;
    let mut input = Directives::new(&read.directives);
    records(&mut input, "TYPE", false, |name, previous, input| {
        let mut parent_id = None;
        let mut values = BrakeFields::default();
        while !at_record_end(input, "TYPE") {
            let directive = input.take(None)?;
            if directive.tag == "INHERIT_TYPE" {
                let base: &BrakeRecord = parent(directive, previous)?;
                parent_id = Some(base.id.clone());
                values = BrakeFields {
                    brake_speed: Some(base.brake_speed),
                    brake_radius: Some(base.brake_radius),
                    brake_max_force: Some(base.brake_max_force),
                    additional_braking: Some(base.additional_braking),
                };
            } else {
                values.set(directive)?;
            }
        }
        let missing = |tag: &str| Error::Parse(format!("Missing :{tag}"));
        Ok(BrakeRecord {
            id: name.to_owned(),
            parent_id,
            brake_speed: values.brake_speed.ok_or_else(|| missing("BRAKE_SPEED"))?,
            brake_radius: values.brake_radius.ok_or_else(|| missing("BRAKE_RADIUS"))?,
            brake_max_force: values.brake_max_force.ok_or_else(|| missing("BRAKE_MAX_FORCE"))?,
            additional_braking: values.additional_braking.unwrap_or(0.0),
        })
    })
}

schema! {
    /// `CARSETUP.DAT`'s fields.
    SetupFields {
        "RELAXATION_LENGTH" => relaxation_length: scalar,
        "BRAKE_DISTRIBUTION" => brake_distribution: scalar,
        "BRAKE_PAD_FRICTION" => brake_pad_friction: pair,
        "AEROFOIL_ANGLES" => aerofoil_angles: pair,
        "WHEEL_TOE_IN" => wheel_toe_in: pair,
        "CAR_GROUND_CLEARANCE" => car_ground_clearance: pair,
        "WHEEL_SPACING" => wheel_spacing: pair,
        "ANTI_ROLLBAR_STIFFNESS" => anti_rollbar_stiffness: pair,
        "ANTI_DIVE_STIFFNESS" => anti_dive_stiffness: pair,
        "SUSPENSION_MOE" => suspension_moe: pair,
        "SUSPENSION_DAMPING" => suspension_damping: pair,
        "SUSPENSION_NATURAL_LENGTH" => suspension_natural_length: pair,
        "SUSPENSION_MIN_EXTENSION" => suspension_min_extension: pair,
        "SUSPENSION_MAX_EXTENSION" => suspension_max_extension: pair,
        "SUSPENSION_UPPER_TIE_LENGTH" => suspension_upper_tie_length: pair,
        "SUSPENSION_LOWER_TIE_LENGTH" => suspension_lower_tie_length: pair,
        "SUSPENSION_INNER_TIE_SPACING" => suspension_inner_tie_spacing: pair,
        "SUSPENSION_OUTER_TIE_SPACING" => suspension_outer_tie_spacing: pair,
    }
}

/// A setup's `:GEARING_ARRAY` row: `<index> <ratio>`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct GearRatio {
    /// An integer, as a JavaScript number.
    pub index: f64,
    pub ratio: f64,
}

/// A `CARSETUP.DAT` record.
#[derive(Clone, Debug, PartialEq)]
pub struct SetupRecord {
    pub id: String,
    pub parent_id: Option<String>,
    pub fields: SetupFields,
    pub gear_ratios: Vec<GearRatio>,
    pub ballast: Option<PointMass>,
}

/// `[+-]?(?:\d+(?:\.\d*)?|\.\d+)`'s length at the start of `text` (greedy, which is the only way it can match where
/// the setup fix-up uses it), or 0.
fn unsigned_decimal_len(text: &str) -> usize {
    let bytes = text.as_bytes();
    let sign = usize::from(matches!(bytes.first(), Some(b'+' | b'-')));
    let rest = &bytes[sign..];
    let whole = rest.iter().take_while(|c| c.is_ascii_digit()).count();
    let after = &rest[whole..];
    let len = match (whole, after.first()) {
        (0, Some(b'.')) => match after[1..].iter().take_while(|c| c.is_ascii_digit()).count() {
            0 => return 0,
            fraction => 1 + fraction,
        },
        (0, _) => return 0,
        (_, Some(b'.')) => whole + 1 + after[1..].iter().take_while(|c| c.is_ascii_digit()).count(),
        _ => whole,
    };
    sign + len
}

/// The position of the stray `s` in a `:WHEEL_SPACING <a>, <b>s` line starting at `start`, as
/// `/^([ \t]*:WHEEL_SPACING[ \t]+NUM[ \t]*,[ \t]*NUM)s(?=[ \t]*(?:\/\/.*)?\r?$)/m` finds it.
fn wheel_spacing_typo(text: &str, start: usize) -> Option<usize> {
    let lead = start + blanks(&text[start..]);
    let mut at = lead
        + text[lead..]
            .strip_prefix(":WHEEL_SPACING")
            .map(|_| ":WHEEL_SPACING".len())?;
    let spaces = blanks(&text[at..]);
    if spaces == 0 {
        return None;
    }
    at += spaces;
    let first = unsigned_decimal_len(&text[at..]);
    if first == 0 {
        return None;
    }
    at += first;
    at += blanks(&text[at..]);
    at += text[at..].strip_prefix(',').map(|_| 1)?;
    at += blanks(&text[at..]);
    let second = unsigned_decimal_len(&text[at..]);
    if second == 0 || !text[at + second..].starts_with('s') {
        return None;
    }
    let typo = at + second;
    let after = &text[typo + 1..];
    let after = &after[blanks(after)..];
    (at_line_end(after) || after.starts_with("//")).then_some(typo)
}

/// The span of a `/ F150 1998` heading line starting at `start` (without its line break), as
/// `/^[ \t]*\/[ \t]+F150 1998[ \t]*(?=\r?$)/m` finds it.
fn f150_heading(text: &str, start: usize) -> Option<std::ops::Range<usize>> {
    let mut at = start + blanks(&text[start..]);
    at += text[at..].strip_prefix('/').map(|_| 1)?;
    let spaces = blanks(&text[at..]);
    if spaces == 0 {
        return None;
    }
    at += spaces;
    at += text[at..].strip_prefix("F150 1998").map(|_| "F150 1998".len())?;
    at += blanks(&text[at..]);
    at_line_end(&text[at..]).then_some(start..at)
}

/// TypeScript's two fix-ups before reading `CARSETUP.DAT`, which keep line numbers intact: the first single-slash
/// `/ F150 1998` heading is removed, and the `s` after every `:WHEEL_SPACING <a>, <b>s` (Shuffle's "0.0s" typo).
fn fix_setup_text(text: &str) -> String {
    let mut text = Cow::Borrowed(text);
    let heading = line_starts(&text).find_map(|start| f150_heading(&text, start));
    if let Some(heading) = heading {
        text.to_mut().replace_range(heading, "");
    }
    let mut result = String::with_capacity(text.len());
    let mut copied = 0;
    for typo in line_starts(&text).filter_map(|start| wheel_spacing_typo(&text, start)) {
        result.push_str(&text[copied..typo]);
        copied = typo + 1;
    }
    result.push_str(&text[copied..]);
    result
}

/// Parses `CARSETUP.DAT`, like TypeScript's `parseSetupDatabase`, after its two fix-ups (the single-slash F150 heading
/// and Shuffle's `0.0s` typo).
pub fn parse_setup_database(text: &str) -> Result<Database<SetupRecord>, Error> {
    let read = tagged(&fix_setup_text(text))?;
    let mut input = Directives::new(&read.directives);
    records(&mut input, "CAR_TYPE", false, |name, previous, input| {
        let mut parent_id = None;
        let mut values = SetupFields::default();
        let mut gear_ratios = Vec::new();
        let mut ballast = None;
        while !at_record_end(input, "CAR_TYPE") {
            let directive = input.take(None)?;
            match directive.tag.as_str() {
                "INHERIT_TYPE" => {
                    let base: &SetupRecord = parent(directive, previous)?;
                    parent_id = Some(base.id.clone());
                    values = base.fields.clone();
                    gear_ratios = base.gear_ratios.clone();
                    ballast = base.ballast.clone();
                }
                "GEARING_ARRAY" => {
                    gear_ratios = rows(directive, count_value(directive)?, |row| {
                        arity(row, 2)?;
                        Ok(GearRatio {
                            index: integer(row, 0)?,
                            ratio: real(row, 1)?,
                        })
                    })?;
                }
                "MASS" => ballast = Some(point_mass(inline(directive)?)?),
                _ => values.set(directive)?,
            }
        }
        Ok(SetupRecord {
            id: name.to_owned(),
            parent_id,
            fields: values,
            gear_ratios,
            ballast,
        })
    })
}

/// A ten-row curve of pairs after a directive with no inline values, TypeScript's `tenRowCurve`.
fn curve(directive: &TextDirective) -> Result<Vec<Pair>, Error> {
    token_arity(directive, 0)?;
    rows(directive, 10.0, pair)
}

schema! {
    /// `CTRLDATA.DAT`'s fields, all required: the steering scalars, then the eight ten-row curves.
    ControlFields {
        "STEERING_ANGLE_MAX_SPEED" => steering_angle_max_speed: scalar,
        "STEERING_SPEED_MAX_SPEED" => steering_speed_max_speed: scalar,
        "STEERING_RETURN_SPEED" => steering_return_speed: scalar,
        "STEERING_ANGLE_ARRAY" => steering_angle_array: curve,
        "STEERING_SPEED_ARRAY" => steering_speed_array: curve,
        "DPAD_INPUT_ARRAY" => dpad_input_array: curve,
        "JOYPAD_PC_INPUT_ARRAY" => joypad_pc_input_array: curve,
        "JOYPAD_PS2_INPUT_ARRAY" => joypad_ps2_input_array: curve,
        "JOYPAD_XBOX_INPUT_ARRAY" => joypad_xbox_input_array: curve,
        "WHEEL_ANGLE_ARRAY" => wheel_angle_array: curve,
        "WHEEL_INPUT_ARRAY" => wheel_input_array: curve,
    }
}

/// A `CTRLDATA.DAT` record. Every field is set.
#[derive(Clone, Debug, PartialEq)]
pub struct ControlRecord {
    pub id: String,
    pub fields: ControlFields,
}

/// Parses `CTRLDATA.DAT`, like TypeScript's `parseControlDatabase`.
pub fn parse_control_database(text: &str) -> Result<Database<ControlRecord>, Error> {
    let read = tagged(text)?;
    let mut input = Directives::new(&read.directives);
    records(&mut input, "TYPE", false, |name, _, input| {
        Ok(ControlRecord {
            id: name.to_owned(),
            fields: fields(input, &["TYPE", "END"], &[])?,
        })
    })
}

/// Three integers from 0 to 255.
pub(super) fn rgb(row: &(impl Row + ?Sized)) -> Result<Vec3, Error> {
    arity(row, 3)?;
    let values = [integer(row, 0)?, integer(row, 1)?, integer(row, 2)?];
    if values.iter().any(|value| *value < 0.0 || *value > 255.0) {
        return Err(fail(row, "RGB component out of range"));
    }
    Ok(values)
}

schema! {
    /// `MATDATA.DAT`'s fields, all required.
    MaterialFields {
        "MOVEABLE" => moveable: boolean,
        "SPARKABLE" => sparkable: boolean,
        "MASS_SCALING_FACTOR" => mass_scaling_factor: scalar,
        "COLOUR" => colour: rgb,
    }
}

/// A `MATDATA.DAT` record. Every field is set.
#[derive(Clone, Debug, PartialEq)]
pub struct MaterialRecord {
    pub id: String,
    pub fields: MaterialFields,
}

/// Parses `MATDATA.DAT`, like TypeScript's `parseMaterialDatabase`.
pub fn parse_material_database(text: &str) -> Result<Database<MaterialRecord>, Error> {
    let read = tagged(text)?;
    let mut input = Directives::new(&read.directives);
    records(&mut input, "TYPE", false, |name, _, input| {
        Ok(MaterialRecord {
            id: name.to_owned(),
            fields: fields(input, &["TYPE", "END"], &[])?,
        })
    })
}

schema! {
    /// `OVERDATA.DAT`'s asset fields: all required but `:FLAT_NEEDLE`.
    OverlayFields {
        "SET" => set: id,
        "BEZEL" => bezel: id,
        "NEEDLE" => needle: id,
        "FLAT_NEEDLE" => flat_needle: id,
    }
}

schema! {
    /// Where a gauge's needle sits, all required.
    GaugePlacement {
        "NEEDLE_CENTRE_X" => needle_centre_x: scalar,
        "NEEDLE_CENTRE_Y" => needle_centre_y: scalar,
        "NEEDLE_START" => needle_start: scalar,
        "NEEDLE_ARC" => needle_arc: scalar,
    }
}

/// The four gauges an overlay can have.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum GaugeKind {
    AnalogSpeedoMph,
    AnalogSpeedoKph,
    RevCounterOutCar,
    RevCounterInCar,
}

impl GaugeKind {
    pub const ALL: [Self; 4] = [
        Self::AnalogSpeedoMph,
        Self::AnalogSpeedoKph,
        Self::RevCounterOutCar,
        Self::RevCounterInCar,
    ];

    /// The gauge's tag.
    pub fn name(self) -> &'static str {
        match self {
            Self::AnalogSpeedoMph => "ANALOG_SPEEDO_MPH",
            Self::AnalogSpeedoKph => "ANALOG_SPEEDO_KPH",
            Self::RevCounterOutCar => "REV_COUNTER_OUT_CAR",
            Self::RevCounterInCar => "REV_COUNTER_IN_CAR",
        }
    }
}

/// An overlay gauge: its asset, scale maximum and needle placement.
#[derive(Clone, Debug, PartialEq)]
pub struct Gauge {
    pub kind: GaugeKind,
    pub asset: String,
    pub maximum: f64,
    pub placement: GaugePlacement,
}

/// An `OVERDATA.DAT` record.
#[derive(Clone, Debug, PartialEq)]
pub struct OverlayRecord {
    pub id: String,
    pub fields: OverlayFields,
    /// The two speedos, which share one placement, then the rev counters in file order (the out-of-car one is
    /// required).
    pub gauges: Vec<Gauge>,
}

/// Parses `OVERDATA.DAT`, like TypeScript's `parseOverlayDatabase`.
pub fn parse_overlay_database(text: &str) -> Result<Database<OverlayRecord>, Error> {
    const BOUNDARIES: [&str; 6] = [
        "ANALOG_SPEEDO_MPH",
        "ANALOG_SPEEDO_KPH",
        "REV_COUNTER_OUT_CAR",
        "REV_COUNTER_IN_CAR",
        "TYPE",
        "END",
    ];
    let read = tagged(text)?;
    let mut input = Directives::new(&read.directives);
    records(&mut input, "TYPE", false, |name, _, input| {
        let options: OverlayFields = fields(input, &BOUNDARIES, &["FLAT_NEEDLE"])?;
        let read_gauge = |input: &mut Directives<'_>, kind: GaugeKind| -> Result<(String, f64), Error> {
            let asset = id(inline(input.take(Some(kind.name()))?)?)?;
            let maximum = scalar(inline(input.take(Some("MAX"))?)?)?;
            Ok((asset, maximum))
        };
        let mph = read_gauge(input, GaugeKind::AnalogSpeedoMph)?;
        let kph = read_gauge(input, GaugeKind::AnalogSpeedoKph)?;
        let placement: GaugePlacement = fields(input, &BOUNDARIES, &[])?;
        let mut gauges = vec![
            Gauge {
                kind: GaugeKind::AnalogSpeedoMph,
                asset: mph.0,
                maximum: mph.1,
                placement: placement.clone(),
            },
            Gauge {
                kind: GaugeKind::AnalogSpeedoKph,
                asset: kph.0,
                maximum: kph.1,
                placement,
            },
        ];
        let mut seen = HashSet::new();
        loop {
            let kind = match input.peek() {
                Some("REV_COUNTER_IN_CAR") => GaugeKind::RevCounterInCar,
                Some("REV_COUNTER_OUT_CAR") => GaugeKind::RevCounterOutCar,
                _ => break,
            };
            if !seen.insert(kind) {
                return Err(Error::Parse(format!(
                    "Overlay \"{name}\" has two :{} gauges",
                    kind.name()
                )));
            }
            let (asset, maximum) = read_gauge(input, kind)?;
            gauges.push(Gauge {
                kind,
                asset,
                maximum,
                placement: fields(input, &BOUNDARIES, &[])?,
            });
        }
        if !seen.contains(&GaugeKind::RevCounterOutCar) {
            return Err(Error::Parse(format!(
                "Overlay \"{name}\" is missing :REV_COUNTER_OUT_CAR"
            )));
        }
        Ok(OverlayRecord {
            id: name.to_owned(),
            fields: options,
            gauges,
        })
    })
}

/// The ten vehicle databases, TypeScript's `VehicleDatabases`.
#[derive(Clone, Debug, PartialEq)]
pub struct VehicleDatabases {
    pub cars: Database<CarRecord>,
    pub bodies: Database<BodyRecord>,
    pub engines: Database<EngineRecord>,
    pub gearboxes: Database<GearboxRecord>,
    pub tyres: Database<TyreRecord>,
    pub brakes: Database<BrakeRecord>,
    pub setups: Database<SetupRecord>,
    pub controls: Database<ControlRecord>,
    pub materials: Database<MaterialRecord>,
    pub overlays: Database<OverlayRecord>,
}

/// The files in `DATA/ASCII/CARS/` [`load_vehicle_databases`] reads, in the order it reads them.
pub const VEHICLE_FILES: [&str; 10] = [
    "CARDATA.DAT",
    "BODYDATA.DAT",
    "ENGDATA.DAT",
    "GEARDATA.DAT",
    "TYREDATA.DAT",
    "BRAKDATA.DAT",
    "CARSETUP.DAT",
    "CTRLDATA.DAT",
    "MATDATA.DAT",
    "OVERDATA.DAT",
];

/// Reads and parses the ten vehicle databases, like TypeScript's `loadVehicleDatabases`. `read_text` gets each path
/// (`DATA/ASCII/CARS/<file>`) and returns the file's text (see [`super::decode_database_text`]), so nothing here
/// touches the filesystem. A read or parse error is wrapped as [`Error::Load`], `Failed to load <path>`, with the
/// cause as its source. The files are read in [`VEHICLE_FILES`] order and the first error is returned.
pub fn load_vehicle_databases<E>(
    mut read_text: impl FnMut(&str) -> Result<String, E>,
) -> Result<VehicleDatabases, Error>
where
    E: Into<Box<dyn std::error::Error + Send + Sync>>,
{
    let mut load = |file: &str| -> Result<String, Error> {
        let path = format!("DATA/ASCII/CARS/{file}");
        read_text(&path).map_err(|source| Error::Load {
            path,
            source: source.into(),
        })
    };
    fn parsed<T>(file: &str, text: String, parse: fn(&str) -> Result<T, Error>) -> Result<T, Error> {
        parse(&text).map_err(|cause| Error::Load {
            path: format!("DATA/ASCII/CARS/{file}"),
            source: Box::new(cause),
        })
    }
    let [
        cars,
        bodies,
        engines,
        gearboxes,
        tyres,
        brakes,
        setups,
        controls,
        materials,
        overlays,
    ] = VEHICLE_FILES;
    Ok(VehicleDatabases {
        cars: parsed(cars, load(cars)?, parse_car_database)?,
        bodies: parsed(bodies, load(bodies)?, parse_body_database)?,
        engines: parsed(engines, load(engines)?, parse_engine_database)?,
        gearboxes: parsed(gearboxes, load(gearboxes)?, parse_gearbox_database)?,
        tyres: parsed(tyres, load(tyres)?, parse_tyre_database)?,
        brakes: parsed(brakes, load(brakes)?, parse_brake_database)?,
        setups: parsed(setups, load(setups)?, parse_setup_database)?,
        controls: parsed(controls, load(controls)?, parse_control_database)?,
        materials: parsed(materials, load(materials)?, parse_material_database)?,
        overlays: parsed(overlays, load(overlays)?, parse_overlay_database)?,
    })
}

/// A car's records, TypeScript's `ResolvedCarConfig`.
#[derive(Clone, Debug, PartialEq)]
pub struct ResolvedCarConfig<'a> {
    pub car: &'a CarRecord,
    /// The car's body, with its masses and collision spheres taken from the nearest ancestor that has them when it
    /// has none (then an owned copy).
    pub body: Cow<'a, BodyRecord>,
    /// `3DDATA/CARS/<OBJECT_3D_SHAPE>`.
    pub shape_folder: String,
    pub engine: &'a EngineRecord,
    pub gearbox: &'a GearboxRecord,
    pub front_tyre: &'a TyreRecord,
    pub rear_tyre: &'a TyreRecord,
    pub brakes: &'a BrakeRecord,
    pub setup: &'a SetupRecord,
    pub control: &'a ControlRecord,
    pub overlay: Option<&'a OverlayRecord>,
}

/// Looks a car up (case-insensitively, by JavaScript's `toLowerCase`) and resolves the records its fields name, like
/// TypeScript's `resolveCarConfig`, with the same errors in the same order.
pub fn resolve_car_config<'a>(db: &'a VehicleDatabases, car_id: &str) -> Result<ResolvedCarConfig<'a>, Error> {
    let car = db
        .cars
        .get(&crate::text::to_lower_case(car_id))
        .ok_or_else(|| Error::Parse(format!("Unknown car \"{car_id}\"")))?;
    let car_name = &car.id;
    fn resolve<'a, T>(
        car_name: &str,
        table: &'a Database<T>,
        tag: &str,
        reference: Option<&String>,
    ) -> Result<&'a T, Error> {
        let reference = reference.ok_or_else(|| Error::Parse(format!("{car_name} is missing :{tag}")))?;
        // References are identifiers, which are ASCII, so this is JavaScript's `toLowerCase`.
        table
            .get(&reference.to_ascii_lowercase())
            .ok_or_else(|| Error::Parse(format!("{car_name} :{tag} references unknown record \"{reference}\"")))
    }
    let values = &car.fields;
    let raw_body = resolve(car_name, &db.bodies, "CAR_BODY_TYPE", values.car_body_type.as_ref())?;
    let mut masses = &raw_body.masses;
    let mut collision_spheres = &raw_body.collision_spheres;
    let mut cursor = raw_body;
    let mut seen_bodies = HashSet::new();
    while masses.is_empty() || collision_spheres.is_empty() {
        let Some(parent_id) = &cursor.parent_id else { break };
        let parent_key = parent_id.to_ascii_lowercase();
        let Some(parent) = db.bodies.get(&parent_key) else {
            break;
        };
        if !seen_bodies.insert(parent_key) {
            break;
        }
        if masses.is_empty() && !parent.masses.is_empty() {
            masses = &parent.masses;
        }
        if collision_spheres.is_empty() && !parent.collision_spheres.is_empty() {
            collision_spheres = &parent.collision_spheres;
        }
        cursor = parent;
    }
    let body = if std::ptr::eq(masses, &raw_body.masses) && std::ptr::eq(collision_spheres, &raw_body.collision_spheres)
    {
        Cow::Borrowed(raw_body)
    } else {
        Cow::Owned(BodyRecord {
            masses: masses.clone(),
            collision_spheres: collision_spheres.clone(),
            ..raw_body.clone()
        })
    };
    let stem = match body.fields.object_3d_shape.as_deref() {
        Some(stem) if stem != "." && stem != ".." => stem.to_owned(),
        _ => {
            return Err(Error::Parse(format!(
                "Body \"{}\" requires a model directory stem",
                body.id
            )));
        }
    };
    Ok(ResolvedCarConfig {
        car,
        shape_folder: format!("3DDATA/CARS/{stem}"),
        body,
        engine: resolve(
            car_name,
            &db.engines,
            "CAR_ENGINE_TYPE",
            values.car_engine_type.as_ref(),
        )?,
        gearbox: resolve(
            car_name,
            &db.gearboxes,
            "CAR_GEARBOX_TYPE",
            values.car_gearbox_type.as_ref(),
        )?,
        front_tyre: resolve(
            car_name,
            &db.tyres,
            "CAR_FRONT_TYRE_TYPE",
            values.car_front_tyre_type.as_ref(),
        )?,
        rear_tyre: resolve(
            car_name,
            &db.tyres,
            "CAR_BACK_TYRE_TYPE",
            values.car_back_tyre_type.as_ref(),
        )?,
        brakes: resolve(car_name, &db.brakes, "CAR_BRAKE_TYPE", values.car_brake_type.as_ref())?,
        setup: resolve(car_name, &db.setups, "CAR_SETUP_TYPE", values.car_setup_type.as_ref())?,
        control: resolve(
            car_name,
            &db.controls,
            "CAR_CONTROL_TYPE",
            values.car_control_type.as_ref(),
        )?,
        overlay: match values.car_overlay_type {
            Some(_) => Some(resolve(
                car_name,
                &db.overlays,
                "CAR_OVERLAY_TYPE",
                values.car_overlay_type.as_ref(),
            )?),
            None => None,
        },
    })
}
