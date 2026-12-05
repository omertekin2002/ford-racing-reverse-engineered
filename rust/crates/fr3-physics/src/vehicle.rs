//! The vehicle model's pure functions, ported from `engine/src/physics/vehiclePhysics.ts`.
//!
//! Each function takes `fr3-formats` records and scalars, keeps no state and returns what its TypeScript counterpart
//! returns, bit for bit, in TypeScript's order of operations. A field TypeScript reads as `undefined` is a `None` here
//! and gets the same fallback.
//!
//! One case cannot be reproduced: a table lookup ([`lookup_pairs`]) at a NaN position in a table of two or more rows
//! makes TypeScript throw a `TypeError` (it reads `rows[NaN][1]`). There, the lookup returns NaN instead, so
//! [`steering_target`] returns NaN and [`tyre_capacity`] a NaN `capacity` where TypeScript throws. Only NaN speeds,
//! steering inputs or loads get there.

use std::f64::consts::PI;

use fr3_formats::databases::{BodyRecord, ControlRecord, EngineFields, EngineRecord, Pair, SetupRecord, TyreRecord};
use fr3_formats::text::to_upper_case;

use crate::js::{clamp, element, js_max, js_min, lerp, number_at, pow, sign};

/// Gravity, in m/s² (`gravity`).
pub const GRAVITY: f64 = 12.7530002594;
/// One degree in radians (`degree`, `Math.PI / 180`).
pub const DEGREE: f64 = PI / 180.0;
/// Calibrated global tyre grip scale corresponding to fr3.exe's runtime 0x00597484 multiplier (`tyreGripScale`).
pub const TYRE_GRIP_SCALE: f64 = 0.37;
/// Typical authored OFFROAD/ROAD magic-grip ratio, used when a tyre leaves its off-road grip unset or non-positive
/// (`defaultOffroadGripRatio`).
pub const DEFAULT_OFFROAD_GRIP_RATIO: f64 = 0.88;
/// The longest physics substep, in seconds (`MAX_PHYSICS_STEP`).
pub const MAX_PHYSICS_STEP: f64 = 1.0 / 120.0;

/// A body's mass, centre of mass and inertia tensor (`MassProperties`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MassProperties {
    pub mass: f64,
    pub center_of_mass: [f64; 3],
    /// Origin-based tensor, in column-major order.
    pub inertia_tensor: [f64; 9],
}

/// A body's mass properties from its point masses (`computeMassProperties`).
///
/// The setup's ballast replaces every point mass whose component is `BALLAST` (compared with JavaScript's
/// `toUpperCase`), or is added when there is none. Points with a non-positive mass are skipped (a NaN mass is not).
/// With no mass at all, the body is a 1,000 kg box of its `DIMENSIONS` (default 2 × 1.5 × 4) centred on the origin.
pub fn compute_mass_properties(body: &BodyRecord, setup: &SetupRecord) -> MassProperties {
    let is_ballast = |component: &str| to_upper_case(component) == "BALLAST";
    let has_ballast = body.masses.iter().any(|point| is_ballast(&point.component));
    let mut points: Vec<_> = body
        .masses
        .iter()
        .map(|point| match &setup.ballast {
            Some(ballast) if is_ballast(&point.component) => ballast,
            _ => point,
        })
        .collect();
    if let Some(ballast) = setup.ballast.as_ref().filter(|_| !has_ballast) {
        points.push(ballast);
    }
    let mut mass = 0.0;
    let mut moment = [0.0; 3];
    let (mut xx, mut yy, mut zz, mut xy, mut xz, mut yz) = (0.0, 0.0, 0.0, 0.0, 0.0, 0.0);
    for point in points {
        let m = point.mass;
        let [x, y, z] = point.position;
        if m <= 0.0 {
            continue;
        }
        mass += m;
        moment = [moment[0] + x * m, moment[1] + y * m, moment[2] + z * m];
        xx += m * (y * y + z * z);
        yy += m * (x * x + z * z);
        zz += m * (x * x + y * y);
        xy -= m * x * y;
        xz -= m * x * z;
        yz -= m * y * z;
    }
    if mass == 0.0 {
        let [width, height, length] = body.fields.dimensions.unwrap_or([2.0, 1.5, 4.0]);
        mass = 1000.0;
        xx = mass * (height * height + length * length) / 12.0;
        yy = mass * (width * width + length * length) / 12.0;
        zz = mass * (width * width + height * height) / 12.0;
    }
    let inverse = 1.0 / mass;
    MassProperties {
        mass,
        center_of_mass: [moment[0] * inverse, moment[1] * inverse, moment[2] * inverse],
        inertia_tensor: [xx, xy, xz, xy, yy, yz, xz, yz, zz],
    }
}

/// The uniform-table lookup `lookupPairs`: the second value at `x`, interpolated between rows `floor(x)` and
/// `floor(x) + 1` (clamped to the table), the only row's value for a one-row table, or `fallback` for a missing or
/// empty one.
///
/// Where TypeScript throws (a NaN `x` with two or more rows), this returns NaN; see the module documentation.
pub fn lookup_pairs(rows: Option<&[Pair]>, x: f64, fallback: f64) -> f64 {
    let Some(rows) = rows.filter(|rows| !rows.is_empty()) else {
        return fallback;
    };
    let count = rows.len() as f64;
    let cell = clamp(x.trunc(), 0.0, count - 2.0);
    if rows.len() == 1 {
        return rows[0][1];
    }
    match (element(rows, cell), element(rows, cell + 1.0)) {
        (Some(a), Some(b)) => lerp(a[1], b[1], clamp(x - cell, 0.0, 1.0)),
        _ => f64::NAN,
    }
}

/// Engine torque at `rpm` (`engineTorqueAtRpm`): [`torque_at_rpm`] of the record's 18-slot torque table.
pub fn engine_torque_at_rpm(engine: &EngineRecord, rpm: f64) -> f64 {
    torque_at_rpm(&engine.fields, &engine.torque, rpm)
}

/// `engineTorqueAtRpm` of an engine with these fields and torque samples, of any length.
///
/// The parser always gives TypeScript's `EngineRecord.torque` 18 samples, as `fr3-formats` stores them, but the
/// TypeScript function reads `torque.length` and `torque[i] ?? 0`, so this takes a slice: a sample past its end, or
/// at a NaN index, reads as 0 as in TypeScript, and a shorter table bounds the last sample at its own length.
///
/// Above `MAX_RPM` (default 7,000) the torque falls linearly from the last sample (index `trunc(MAX_RPM / 1000)`,
/// clamped to the table) toward −300 N·m per 1,000 rpm, without `TORQUE_MODIFIER`; below, the samples one per
/// 1,000 rpm are interpolated and scaled by `TORQUE_MODIFIER` (default 1).
pub fn torque_at_rpm(fields: &EngineFields, torque: &[f64], rpm: f64) -> f64 {
    let sample = |index: f64| element(torque, index).unwrap_or(0.0);
    let max = fields.max_rpm.unwrap_or(7000.0);
    let last = clamp((max * 0.001).trunc(), 0.0, js_max(0.0, torque.len() as f64 - 1.0));
    if rpm > max {
        return lerp(sample(last), -300.0, (rpm - max) * 0.001);
    }
    let count = last + 1.0;
    let x = rpm * 0.001;
    let cell = clamp(x.trunc(), 0.0, count - 2.0);
    let value = if count == 1.0 {
        sample(0.0)
    } else {
        lerp(sample(cell), sample(cell + 1.0), clamp(x - cell, 0.0, 1.0))
    };
    fields.torque_modifier.unwrap_or(1.0) * value
}

/// The steering angle, in radians, that a steering `input` asks for at `speed` (`steeringTarget`).
///
/// The angle limit is `STEERING_ANGLE_ARRAY` at `10 * |speed| / STEERING_ANGLE_MAX_SPEED` (a non-positive or missing
/// maximum speed is 100; a missing or empty table is 30°). Analog input scales it by `|input|` (clamped to 1), digital
/// input by `DPAD_INPUT_ARRAY` at `|input| * 10`, and the result takes `Math.sign(input)`, so a -0 input steers -0.
pub fn steering_target(control: &ControlRecord, speed: f64, input: f64, analog: bool) -> f64 {
    let fields = &control.fields;
    let max_speed = fields
        .steering_angle_max_speed
        .filter(|speed| *speed > 0.0)
        .unwrap_or(100.0);
    let maximum = lookup_pairs(
        fields.steering_angle_array.as_deref(),
        10.0 * speed.abs() / max_speed,
        30.0,
    ) * DEGREE;
    let magnitude = clamp(input.abs(), 0.0, 1.0);
    let command = if analog {
        magnitude
    } else {
        lookup_pairs(fields.dpad_input_array.as_deref(), magnitude * 10.0, magnitude)
    };
    sign(input) * command * maximum
}

/// The slip-curve fraction of a tyre's force capacity at a slip `percent` and slip `angle` in radians
/// (`combinedSlip`), from its longitudinal or `lateral` slip table.
///
/// Without a table it is `clamp(angle / 0.18, 0, 1)` laterally and `clamp(percent / 15, 0, 1)` longitudinally.
/// Otherwise rows are keyed by their first value, in degrees: the angle is interpolated between the row before the
/// first one at or above it (the last two rows if none is) and the next, and the interpolated row is looked up at
/// `percent * 0.19` (lateral, at most 20 columns) or `percent * 0.1` (longitudinal, at most 10 columns).
///
/// Rows may be ragged: a value read past the end of a row is JavaScript's `undefined`, which makes the result NaN,
/// as in TypeScript.
pub fn combined_slip(rows: Option<&[Vec<f64>]>, percent: f64, angle: f64, lateral: bool) -> f64 {
    let Some(rows) = rows.filter(|rows| !rows.is_empty()) else {
        return if lateral {
            clamp(angle / 0.18, 0.0, 1.0)
        } else {
            clamp(percent / 15.0, 0.0, 1.0)
        };
    };
    let degrees = angle / DEGREE;
    let upper = rows.iter().position(|row| number_at(row, 0.0) >= degrees);
    let len = rows.len() as f64;
    let index = clamp(upper.map_or(len - 2.0, |upper| upper as f64 - 1.0), 0.0, len - 1.0);
    // `index` is an integer in 0..rows.len().
    let a = &rows[index as usize];
    let b = rows.get(index as usize + 1).unwrap_or(a);
    let (a0, b0) = (number_at(a, 0.0), number_at(b, 0.0));
    let t = if b0 > a0 {
        clamp((degrees - a0) / (b0 - a0), 0.0, 1.0)
    } else {
        0.0
    };
    // Interpolate the slip columns of rows a and b at t, then look the column table up at the slip percentage.
    let columns = js_min(
        js_min(a.len() as f64 - 1.0, b.len() as f64 - 1.0),
        if lateral { 20.0 } else { 10.0 },
    );
    let x = percent * if lateral { 0.19 } else { 0.1 };
    let cell = clamp(x.trunc(), 0.0, columns - 2.0);
    if columns == 1.0 {
        lerp(number_at(a, 1.0), number_at(b, 1.0), t)
    } else {
        lerp(
            lerp(number_at(a, cell + 1.0), number_at(b, cell + 1.0), t),
            lerp(number_at(a, cell + 2.0), number_at(b, cell + 2.0), t),
            clamp(x - cell, 0.0, 1.0),
        )
    }
}

/// A tyre's contact patch and force capacities (`TyreCapacity`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TyreCapacity {
    pub patch: f64,
    pub capacity: f64,
    pub long_capacity: f64,
}

/// Tyre lateral and longitudinal force capacity at a vertical `load`, surface `friction` and `camber`
/// (`tyreCapacity`), for a wheel of this tyre and mass.
///
/// The patch is `TYRE_PATCH_LENGTH * WIDTH` (defaults 0.08 and 0.24) shrunk by `(1 - camber²)^54`. On the road the
/// grip is `ROAD_MAGIC_GRIP_NUMBER` (default 45); off it, `OFFROAD_MAGIC_GRIP_NUMBER` (default the road grip), or 0.88
/// of the road grip when that is not positive. The load proxy `load / gravity + wheel_mass` is looked up in the tyre's
/// `VERTICAL_LOAD` table at a hundredth of itself (the hundredth itself without a table). The longitudinal capacity is
/// rescaled to the road grip.
pub fn tyre_capacity(
    tyre: &TyreRecord,
    wheel_mass: f64,
    load: f64,
    friction: f64,
    road: bool,
    camber: f64,
) -> TyreCapacity {
    let fields = &tyre.fields;
    // `x ** 54` is V8's `pow`; see `js::pow`.
    let patch = js_max(
        0.0,
        fields.tyre_patch_length.unwrap_or(0.08)
            * fields.width.unwrap_or(0.24)
            * pow(js_max(0.0, 1.0 - camber * camber), 54.0),
    );
    let grip = friction * (1.0 - 0.15 * clamp(patch / 0.1, 0.0, 1.0));
    let road_grip = fields.road_magic_grip_number.unwrap_or(45.0);
    // A few road tyres author OFFROAD_MAGIC_GRIP_NUMBER 0, which would leave the car with no grip at all on gravel or
    // grass; a non-positive value is treated as unspecified.
    let offroad_grip = fields.offroad_magic_grip_number.unwrap_or(road_grip);
    let runtime_grip = if road {
        road_grip
    } else if offroad_grip > 0.0 {
        offroad_grip
    } else {
        road_grip * DEFAULT_OFFROAD_GRIP_RATIO
    };
    let load_proxy = js_max(0.0, load / GRAVITY + wheel_mass);
    let capacity = (0.8 + 5.4 * patch)
        * runtime_grip
        * (100.0 * TYRE_GRIP_SCALE)
        * lookup_pairs(tyre.vertical_load.as_deref(), load_proxy * 0.01, load_proxy * 0.01)
        * grip;
    let long_capacity = if runtime_grip > 0.0 {
        capacity * road_grip / runtime_grip
    } else {
        0.0
    };
    TyreCapacity {
        patch,
        capacity,
        long_capacity,
    }
}

/// Rolling resistance of one grounded wheel, in newtons at the tread (`wheelRollingResistance`).
///
/// The tyre's `ROLLING_RESISTANCE` (default 0.001, negative as 0) is a load-proportional coefficient; the surface drag
/// (negative as 0) adds a wheel-spin drag growing with the cube of the wheel's revolutions per second. The sum is
/// clamped to 5..100,000 N.
pub fn wheel_rolling_resistance(tyre: &TyreRecord, load: f64, angular_speed: f64, surface_drag: f64) -> f64 {
    let coefficient = js_max(0.0, tyre.fields.rolling_resistance.unwrap_or(0.001)) * load;
    // `x ** 3` is V8's `pow`; see `js::pow`.
    let spin = pow(angular_speed / (2.0 * PI), 3.0) * (js_max(0.0, surface_drag) * 0.1 + 0.001);
    clamp(coefficient + spin, 5.0, 100000.0)
}

#[cfg(test)]
mod tests {
    use fr3_formats::databases::{BodyFields, ControlFields, PointMass, SetupFields, TyreFields};

    use super::*;

    fn same(a: f64, b: f64) -> bool {
        a.to_bits() == b.to_bits() || (a.is_nan() && b.is_nan())
    }

    fn near(value: f64, expected: f64) {
        assert!((value - expected).abs() <= 1e-6, "expected {value} ≈ {expected}");
    }

    fn point(component: &str, mass: f64, position: [f64; 3]) -> PointMass {
        PointMass {
            component: component.to_owned(),
            mass,
            position,
        }
    }

    fn body(masses: Vec<PointMass>, dimensions: Option<[f64; 3]>) -> BodyRecord {
        BodyRecord {
            id: "example".to_owned(),
            parent_id: None,
            fields: BodyFields {
                dimensions,
                ..Default::default()
            },
            masses,
            collision_spheres: Vec::new(),
            aerofoils: Vec::new(),
        }
    }

    fn setup(ballast: Option<PointMass>) -> SetupRecord {
        SetupRecord {
            id: "example".to_owned(),
            parent_id: None,
            fields: SetupFields::default(),
            gear_ratios: Vec::new(),
            ballast,
        }
    }

    /// `ten` in `engine/tests/physics.test.ts`.
    fn ten(f: impl Fn(f64) -> f64) -> Vec<Pair> {
        (0..10).map(|i| [f64::from(i) / 10.0, f(f64::from(i))]).collect()
    }

    /// The control record of `baseConfig` in `engine/tests/physics.test.ts`.
    fn control() -> ControlRecord {
        ControlRecord {
            id: "example".to_owned(),
            fields: ControlFields {
                steering_angle_max_speed: Some(60.0),
                steering_speed_max_speed: Some(60.0),
                steering_return_speed: Some(3.0),
                steering_angle_array: Some(ten(|i| 30.0 - i * 2.0)),
                steering_speed_array: Some(ten(|i| 90.0 - i * 5.0)),
                dpad_input_array: Some(ten(|i| (i / 9.0) * (i / 9.0))),
                ..Default::default()
            },
        }
    }

    fn tyre(fields: TyreFields) -> TyreRecord {
        TyreRecord {
            id: "example".to_owned(),
            parent_id: None,
            fields,
            longitudinal_slip: None,
            lateral_slip: None,
            vertical_load: None,
            camber_thrust: None,
            sounds: Vec::new(),
        }
    }

    #[test]
    fn point_masses_produce_the_origin_tensor_and_setup_ballast_replaces_the_placeholder() {
        let masses = vec![
            point("frame", 3.0, [1.0, 2.0, 0.0]),
            point("ballast", 99.0, [5.0, 5.0, 5.0]),
        ];
        let ballast = Some(point("BALLAST", 1.0, [0.0, 0.0, 2.0]));
        let result = compute_mass_properties(&body(masses.clone(), None), &setup(ballast.clone()));
        assert_eq!(result.mass, 4.0);
        assert_eq!(result.center_of_mass, [0.75, 1.5, 0.5]);
        assert_eq!(result.inertia_tensor, [16.0, -6.0, 0.0, -6.0, 7.0, 0.0, 0.0, 0.0, 15.0]);
        // With no BALLAST point, the setup's ballast is appended.
        let appended = compute_mass_properties(&body(masses[..1].to_vec(), None), &setup(ballast));
        assert_eq!(appended, result);
        // Without a setup ballast the placeholder counts as authored.
        assert_eq!(compute_mass_properties(&body(masses, None), &setup(None)).mass, 102.0);
    }

    #[test]
    fn ballast_matches_with_javascript_upper_case() {
        // "ſ" (long s) upper-cases to "S" in JavaScript.
        let masses = vec![
            point("ballaſt", 50.0, [1.0, 1.0, 1.0]),
            point("frame", 1.0, [0.0, 0.0, 0.0]),
        ];
        let result = compute_mass_properties(&body(masses, None), &setup(Some(point("x", 3.0, [0.0, 0.0, 0.0]))));
        assert_eq!(result.mass, 4.0);
    }

    #[test]
    fn massless_bodies_fall_back_to_a_box() {
        let masses = vec![
            point("frame", 0.0, [1.0, 2.0, 3.0]),
            point("frame", -5.0, [1.0, 2.0, 3.0]),
        ];
        let result = compute_mass_properties(&body(masses.clone(), Some([1.8, 1.5, 4.0])), &setup(None));
        assert_eq!(result.mass, 1000.0);
        assert_eq!(result.center_of_mass, [0.0, 0.0, 0.0]);
        let [xx, xy, xz, _, yy, yz, _, _, zz] = result.inertia_tensor;
        assert!(same(xx, 1000.0 * (1.5 * 1.5 + 4.0 * 4.0) / 12.0));
        assert!(same(yy, 1000.0 * (1.8 * 1.8 + 4.0 * 4.0) / 12.0));
        assert!(same(zz, 1000.0 * (1.8 * 1.8 + 1.5 * 1.5) / 12.0));
        assert_eq!([xy, xz, yz], [0.0, 0.0, 0.0]);
        let default = compute_mass_properties(&body(masses, None), &setup(None));
        assert!(same(default.inertia_tensor[0], 1000.0 * (1.5 * 1.5 + 4.0 * 4.0) / 12.0));
        // A NaN mass is not skipped (NaN <= 0 is false).
        let nan = compute_mass_properties(&body(vec![point("frame", f64::NAN, [0.0; 3])], None), &setup(None));
        assert!(nan.mass.is_nan());
    }

    #[test]
    fn lookup_pairs_interpolates_and_falls_back() {
        let rows = [[0.0, 10.0], [1.0, 20.0], [2.0, 40.0]];
        assert_eq!(lookup_pairs(None, 1.0, 7.0), 7.0);
        assert_eq!(lookup_pairs(Some(&[]), 1.0, 7.0), 7.0);
        assert_eq!(lookup_pairs(Some(&rows[..1]), 5.0, 7.0), 10.0);
        assert_eq!(lookup_pairs(Some(&rows), 0.5, 7.0), 15.0);
        assert_eq!(lookup_pairs(Some(&rows), 1.5, 7.0), 30.0);
        assert_eq!(lookup_pairs(Some(&rows), 9.0, 7.0), 40.0);
        assert_eq!(lookup_pairs(Some(&rows), -3.0, 7.0), 10.0);
        assert_eq!(lookup_pairs(Some(&rows), f64::INFINITY, 7.0), 40.0);
        // TypeScript throws here.
        assert!(lookup_pairs(Some(&rows), f64::NAN, 7.0).is_nan());
        assert_eq!(lookup_pairs(Some(&rows[..1]), f64::NAN, 7.0), 10.0);
    }

    #[test]
    fn torque_interpolates_uniform_samples_and_limits_free_revs() {
        let fields = EngineFields {
            max_rpm: Some(7000.0),
            torque_modifier: Some(2.0),
            ..Default::default()
        };
        let short = [100.0, 160.0, 220.0, 250.0, 270.0, 250.0, 240.0, 210.0];
        let mut padded = [0.0; 18];
        padded[..8].copy_from_slice(&short);
        for torque in [&short[..], &padded[..]] {
            near(torque_at_rpm(&fields, torque, 1500.0), 380.0);
            near(torque_at_rpm(&fields, torque, 7000.0), 420.0);
            near(torque_at_rpm(&fields, torque, 8000.0), -300.0);
        }
        // A MAX_RPM past the short table bounds the last sample at its end; the padded table reads a 0 there.
        let high = EngineFields {
            max_rpm: Some(9000.0),
            ..Default::default()
        };
        assert_eq!(torque_at_rpm(&high, &short, 9500.0), lerp(210.0, -300.0, 0.5));
        assert_eq!(torque_at_rpm(&high, &padded, 9500.0), lerp(0.0, -300.0, 0.5));
        // Defaults: MAX_RPM 7000 and TORQUE_MODIFIER 1; an empty table reads 0.
        let defaults = EngineFields::default();
        assert_eq!(torque_at_rpm(&defaults, &short, 2000.0), 220.0);
        assert_eq!(torque_at_rpm(&defaults, &[], 2000.0), 0.0);
        assert_eq!(torque_at_rpm(&defaults, &[5.0], 2000.0), 5.0);
        assert!(torque_at_rpm(&defaults, &short, f64::NAN).is_nan());
    }

    #[test]
    fn steering_uses_the_analog_and_dpad_curves() {
        let control = control();
        near(steering_target(&control, 0.0, 0.5, true), 15.0 * DEGREE);
        near(steering_target(&control, 30.0, -1.0, true), -20.0 * DEGREE);
        assert!(steering_target(&control, 0.0, 0.5, false) < steering_target(&control, 0.0, 0.5, true));
        // Math.sign keeps a -0 input's sign, where f64::signum would steer +0.
        assert!(same(steering_target(&control, 0.0, -0.0, true), -0.0));
        assert!(same(steering_target(&control, 0.0, 0.0, true), 0.0));
        // Inputs beyond ±1 are clamped.
        assert_eq!(
            steering_target(&control, 0.0, 3.0, true),
            steering_target(&control, 0.0, 1.0, true)
        );
        // The fallbacks: maximum speed 100 and 30°.
        let empty = ControlRecord {
            id: "empty".to_owned(),
            fields: ControlFields {
                steering_angle_max_speed: Some(0.0),
                ..Default::default()
            },
        };
        assert!(same(steering_target(&empty, 50.0, 1.0, true), 30.0 * DEGREE));
        assert!(same(steering_target(&empty, 50.0, 0.25, false), 0.25 * (30.0 * DEGREE)));
        // Where TypeScript throws (a NaN speed), the target is NaN.
        assert!(steering_target(&control, f64::NAN, 1.0, true).is_nan());
    }

    #[test]
    fn combined_slip_falls_back_and_interpolates_rows() {
        assert_eq!(combined_slip(None, 7.5, 0.0, false), 0.5);
        assert_eq!(combined_slip(None, 30.0, 0.0, false), 1.0);
        assert_eq!(combined_slip(Some(&[]), 0.0, 0.09, true), 0.5);
        assert_eq!(combined_slip(None, 0.0, -1.0, true), 0.0);
        // Two rows at 0° and 10°, columns rising by 1 (longitudinal) per 10% slip.
        let rows = vec![vec![0.0, 0.0, 1.0, 2.0, 3.0], vec![10.0, 0.0, 2.0, 4.0, 6.0]];
        assert_eq!(combined_slip(Some(&rows), 15.0, 0.0, false), 1.5);
        near(combined_slip(Some(&rows), 15.0, 5.0 * DEGREE, false), 2.25);
        near(combined_slip(Some(&rows), 15.0, 40.0 * DEGREE, false), 3.0);
        // Past the last column the last pair is extrapolated toward, then clamped to it.
        assert_eq!(combined_slip(Some(&rows), 90.0, 0.0, false), 3.0);
        // A one-column table interpolates column 1 only.
        let one = vec![vec![0.0, 0.25], vec![10.0, 0.75]];
        near(combined_slip(Some(&one), 50.0, 5.0 * DEGREE, false), 0.5);
        // A row too short to have the column reads undefined: NaN.
        let ragged = vec![vec![0.0], vec![10.0, 1.0, 2.0]];
        assert!(combined_slip(Some(&ragged), 5.0, 0.0, false).is_nan());
        assert!(combined_slip(Some(&rows), f64::NAN, 0.0, false).is_nan());
    }

    #[test]
    fn tyre_capacity_follows_the_grip_rules() {
        let plain = tyre(TyreFields::default());
        let at = |tyre: &TyreRecord, road: bool, camber: f64| tyre_capacity(tyre, 30.0, 4000.0, 1.0, road, camber);
        let base = at(&plain, true, 0.0);
        assert!(same(base.patch, 0.08 * 0.24));
        let proxy = js_max(0.0, 4000.0 / GRAVITY + 30.0) * 0.01;
        let grip = 1.0 - 0.15 * clamp(0.08 * 0.24 / 0.1, 0.0, 1.0);
        assert!(same(
            base.capacity,
            (0.8 + 5.4 * base.patch) * 45.0 * (100.0 * TYRE_GRIP_SCALE) * proxy * grip
        ));
        assert!(same(base.long_capacity, base.capacity * 45.0 / 45.0));
        // Camber shrinks the patch by (1 - camber²)^54; a camber beyond ±1 leaves no patch.
        assert!(at(&plain, true, 0.1).patch < base.patch);
        assert!(same(at(&plain, true, 2.0).patch, 0.0));
        // Off-road grip: authored, else road × 0.88 when not positive.
        let offroad = tyre(TyreFields {
            road_magic_grip_number: Some(50.0),
            offroad_magic_grip_number: Some(0.0),
            ..Default::default()
        });
        let off = at(&offroad, false, 0.0);
        let on = at(&offroad, true, 0.0);
        assert!(same(
            off.capacity,
            (0.8 + 5.4 * off.patch) * (50.0 * 0.88) * (100.0 * TYRE_GRIP_SCALE) * proxy * grip
        ));
        assert!(same(off.long_capacity, off.capacity * 50.0 / (50.0 * 0.88)));
        assert!(same(on.long_capacity, on.capacity * 50.0 / 50.0));
        // No positive grip: no longitudinal capacity.
        let gripless = tyre(TyreFields {
            road_magic_grip_number: Some(-1.0),
            ..Default::default()
        });
        assert_eq!(at(&gripless, false, 0.0).long_capacity, 0.0);
        // A vertical-load table replaces the proxy; a NaN load (where TypeScript throws) gives a NaN capacity.
        let mut loaded = tyre(TyreFields::default());
        loaded.vertical_load = Some(vec![[0.0, 1.0], [1.0, 2.0]]);
        assert!(same(
            tyre_capacity(&loaded, 0.0, 0.0, 1.0, true, 0.0).capacity,
            (0.8 + 5.4 * base.patch) * 45.0 * (100.0 * TYRE_GRIP_SCALE) * 1.0 * grip
        ));
        assert!(tyre_capacity(&loaded, 0.0, f64::NAN, 1.0, true, 0.0).capacity.is_nan());
    }

    #[test]
    fn rolling_resistance_adds_the_spin_drag_and_clamps() {
        let plain = tyre(TyreFields::default());
        assert_eq!(wheel_rolling_resistance(&plain, 1000.0, 0.0, 0.0), 5.0);
        assert!(same(
            wheel_rolling_resistance(&plain, 10000.0, 0.0, 0.0),
            0.001 * 10000.0
        ));
        let rally = tyre(TyreFields {
            rolling_resistance: Some(0.05),
            ..Default::default()
        });
        let spin = pow(100.0 / (2.0 * PI), 3.0) * (0.5 * 0.1 + 0.001);
        assert!(same(
            wheel_rolling_resistance(&rally, 4000.0, 100.0, 0.5),
            0.05 * 4000.0 + spin
        ));
        // Negative coefficients and drags count as 0; the sum is clamped to 100 kN.
        let negative = tyre(TyreFields {
            rolling_resistance: Some(-1.0),
            ..Default::default()
        });
        assert_eq!(wheel_rolling_resistance(&negative, 4000.0, 0.0, -5.0), 5.0);
        assert_eq!(wheel_rolling_resistance(&rally, 1e9, 0.0, 0.0), 100000.0);
        assert!(wheel_rolling_resistance(&rally, f64::NAN, 0.0, 0.0).is_nan());
    }
}
