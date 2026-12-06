//! Compares what `VehicleSetup::new` derives from a car with what the TypeScript engine's `VehiclePhysics` constructor
//! derives, as written by `engine/scripts/rust-oracle-vehicle-setup.ts` to the file named by
//! `FR3_TS_VEHICLE_SETUP_ORACLE`: every installed car (read from `game/` through `fr3-formats`) with four option sets,
//! and fuzzed variants of them, each with the steady-state powertrain and road-resistance helpers over fixed grids.
//! Every number must have the same bits (floats compared as TypeScript's `Float32Array` reads them), except that any
//! NaN matches any NaN.
//!
//! Two deliberate differences, both reached only by fuzzed records:
//! - where TypeScript's drag calibration throws (a tyre table lookup at a NaN load), Rust calibrates with a NaN
//!   traction, which falls back to the `MODEL_CD_FACTOR` drag;
//! - where TypeScript's constructor throws reading a `null` inverse inertia (even the raised tensor is singular), Rust
//!   keeps `inverse_inertia: None`.
//!
//! The test is skipped without `game/` or its oracle, except under CI, where either one missing is a failure.

use std::borrow::Cow;
use std::io::BufRead;
use std::path::Path;

use fr3_formats::databases::{
    CollisionSphere, GearRatio, ResolvedCarConfig, decode_database_text, load_vehicle_databases, resolve_car_config,
};
use fr3_physics::{VehicleOptions, VehicleSetup};
use fr3_vfs::{DirVfs, Vfs};
use serde_json::Value;

/// The script's number encoding: the hex of the little-endian IEEE 754 bits.
fn number(value: &Value) -> f64 {
    let hex = value
        .as_str()
        .unwrap_or_else(|| panic!("expected a number, got {value}"));
    f64::from_bits(u64::from_str_radix(hex, 16).unwrap())
}

fn numbers(value: &Value) -> Vec<f64> {
    value.as_array().unwrap().iter().map(number).collect()
}

fn same(a: f64, b: f64) -> bool {
    a.to_bits() == b.to_bits() || (a.is_nan() && b.is_nan())
}

fn options(value: &Value) -> VehicleOptions {
    let flag = |name: &str| value.get(name).and_then(Value::as_bool);
    let scalar = |name: &str| value.get(name).map(number);
    VehicleOptions {
        automatic: flag("automatic"),
        boost_torque_multiplier: scalar("boostTorqueMultiplier"),
        power_multiplier: scalar("powerMultiplier"),
        traction_control: flag("tractionControl"),
        stability_control: flag("stabilityControl"),
    }
}

/// A patched field: `Some(patch)` when the patch names it (`patch` is `None` to delete it).
fn field<'v>(object: &'v Value, name: &str) -> Option<Option<&'v Value>> {
    object.get(name).map(|value| (!value.is_null()).then_some(value))
}

fn set_number(target: &mut Option<f64>, object: &Value, name: &str) {
    if let Some(value) = field(object, name) {
        *target = value.map(number);
    }
}

fn set_pair(target: &mut Option<[f64; 2]>, object: &Value, name: &str) {
    if let Some(value) = field(object, name) {
        *target = value.map(|value| numbers(value).try_into().unwrap());
    }
}

fn set_text(target: &mut Option<String>, object: &Value, name: &str) {
    if let Some(value) = field(object, name) {
        *target = value.map(|value| value.as_str().unwrap().to_owned());
    }
}

/// Runs `check` on the car `config` with the script's `applyPatch(patch)` applied.
fn with_patch<R>(config: &ResolvedCarConfig<'_>, patch: &Value, check: impl FnOnce(&ResolvedCarConfig<'_>) -> R) -> R {
    let none = Value::Null;
    let part = |name: &str| patch.get(name).unwrap_or(&none);
    let mut car = config.car.clone();
    set_number(
        &mut car.fields.car_approximate_top_speed,
        part("car"),
        "CAR_APPROXIMATE_TOP_SPEED",
    );

    let mut body = config.body.clone().into_owned();
    let fields = part("body");
    if let Some(value) = field(fields, "DIMENSIONS") {
        body.fields.dimensions = value.map(|value| numbers(value).try_into().unwrap());
    }
    set_pair(&mut body.fields.bumper_height, fields, "BUMPER_HEIGHT");
    set_number(&mut body.fields.model_cd_factor, fields, "MODEL_CD_FACTOR");
    set_number(
        &mut body.fields.model_downforce_factor,
        fields,
        "MODEL_DOWNFORCE_FACTOR",
    );
    let no_masses = patch.get("noMasses").is_some();
    if no_masses {
        body.masses.clear();
    }
    if let Some(spheres) = patch.get("spheres") {
        body.collision_spheres = spheres
            .as_array()
            .unwrap()
            .iter()
            .map(|sphere| {
                let [x, y, z, radius] = numbers(sphere).try_into().unwrap();
                CollisionSphere {
                    position: [x, y, z],
                    radius,
                }
            })
            .collect();
    }

    let mut engine = config.engine.clone();
    let fields = part("engine");
    let engine_fields = &mut engine.fields;
    set_number(&mut engine_fields.max_rpm, fields, "MAX_RPM");
    set_number(&mut engine_fields.tickover_rpm, fields, "TICKOVER_RPM");
    set_number(&mut engine_fields.flywheel_mass, fields, "FLYWHEEL_MASS");
    set_number(&mut engine_fields.flywheel_radius, fields, "FLYWHEEL_RADIUS");
    set_number(&mut engine_fields.max_turbo_pressure, fields, "MAX_TURBO_PRESSURE");
    set_number(&mut engine_fields.number_of_turbos, fields, "NUMBER_OF_TURBOS");
    set_number(&mut engine_fields.torque_modifier, fields, "TORQUE_MODIFIER");
    set_text(&mut engine_fields.aspiration_type, fields, "ASPIRATION_TYPE");
    if let Some(rpm) = patch.get("peakPowerRpm") {
        engine.peak_power_rpm = number(rpm);
    }

    let mut gearbox = config.gearbox.clone();
    let fields = part("gearbox");
    set_number(&mut gearbox.fields.clutch_speed, fields, "CLUTCH_SPEED");
    set_number(&mut gearbox.fields.clutch_max_power, fields, "CLUTCH_MAX_POWER");
    set_number(&mut gearbox.fields.drive_split, fields, "DRIVE_SPLIT");
    set_text(&mut gearbox.fields.drive_type, fields, "DRIVE_TYPE");

    let tyre = |index: usize| {
        let mut tyre = if index == 0 {
            config.front_tyre
        } else {
            config.rear_tyre
        }
        .clone();
        let fields = &patch["tyres"][index];
        if fields.is_object() {
            set_number(&mut tyre.fields.radius, fields, "RADIUS");
            set_number(&mut tyre.fields.mass, fields, "MASS");
            set_number(
                &mut tyre.fields.road_magic_grip_number,
                fields,
                "ROAD_MAGIC_GRIP_NUMBER",
            );
            set_number(&mut tyre.fields.rolling_resistance, fields, "ROLLING_RESISTANCE");
        }
        match &patch["longitudinalSlip"][index] {
            Value::Null => {}
            Value::String(none) if none == "none" => tyre.longitudinal_slip = None,
            rows => tyre.longitudinal_slip = Some(rows.as_array().unwrap().iter().map(numbers).collect()),
        }
        tyre
    };
    let (front_tyre, rear_tyre) = (tyre(0), tyre(1));

    let mut setup = config.setup.clone();
    let fields = part("setup");
    let setup_fields = &mut setup.fields;
    set_pair(
        &mut setup_fields.suspension_natural_length,
        fields,
        "SUSPENSION_NATURAL_LENGTH",
    );
    set_pair(&mut setup_fields.suspension_moe, fields, "SUSPENSION_MOE");
    set_pair(&mut setup_fields.suspension_damping, fields, "SUSPENSION_DAMPING");
    set_pair(&mut setup_fields.wheel_spacing, fields, "WHEEL_SPACING");
    set_pair(&mut setup_fields.car_ground_clearance, fields, "CAR_GROUND_CLEARANCE");
    set_pair(
        &mut setup_fields.suspension_min_extension,
        fields,
        "SUSPENSION_MIN_EXTENSION",
    );
    set_pair(
        &mut setup_fields.suspension_max_extension,
        fields,
        "SUSPENSION_MAX_EXTENSION",
    );
    if let Some(gears) = patch.get("gears") {
        setup.gear_ratios = gears
            .as_array()
            .unwrap()
            .iter()
            .map(|gear| GearRatio {
                index: number(&gear[0]),
                ratio: number(&gear[1]),
            })
            .collect();
    }
    if no_masses {
        setup.ballast = None;
    }

    check(&ResolvedCarConfig {
        car: &car,
        body: Cow::Owned(body),
        engine: &engine,
        gearbox: &gearbox,
        front_tyre: &front_tyre,
        rear_tyre: &rear_tyre,
        setup: &setup,
        ..config.clone()
    })
}

/// The script's `describe`, of the Rust setup (every key but `threw`).
fn describe(setup: &VehicleSetup) -> Vec<(&'static str, Vec<f64>)> {
    let floats = |values: &[f32; 16]| values.iter().map(|&value| f64::from(value)).collect::<Vec<_>>();
    let flag = |value: bool| if value { 1.0 } else { 0.0 };
    let gear_count = setup.gear_count;
    let mut gears = Vec::new();
    let mut gear = -2.0;
    while gear <= gear_count + 1.0 {
        gears.push(gear);
        gear += 1.0;
    }
    let speeds = [
        -30.0, -0.0, 0.0, 1.0, 5.0, 10.0, 22.5, 40.0, 55.5, 70.0, 90.0, 120.0, 200.0,
    ];
    let rpms = [
        -1000.0, -0.0, 0.0, 1.0, 500.0, 999.5, 1000.0, 1500.0, 2250.0, 3000.0, 4100.0, 5000.0, 5999.9, 6000.0, 7000.0,
        7500.0, 8000.0, 9000.0, 10000.0, 13000.0, 20000.0,
    ];
    let limits = [-1.0, 0.0, 3000.0, 6650.65, 7000.0, 9500.0, f64::INFINITY];
    let mut forces = Vec::new();
    let mut gear = 1.0;
    while gear <= gear_count + 1.0 {
        for speed in speeds {
            for limit in limits {
                forces.push(setup.steady_wheel_force(gear, speed, limit));
            }
        }
        gear += 1.0;
    }
    let mut ratio: Vec<f64> = gears.iter().map(|&gear| setup.ratio(gear, false)).collect();
    ratio.extend(gears.iter().map(|&gear| setup.ratio(gear, true)));
    vec![
        ("mass", vec![setup.mass_properties.mass, setup.inverse_mass]),
        ("inertia", floats(&setup.inertia)),
        (
            "gears",
            setup
                .gears
                .entries()
                .iter()
                .flat_map(|&(index, ratio)| [index, ratio])
                .collect(),
        ),
        (
            "scalars",
            vec![
                gear_count,
                setup.final_drive,
                setup.max_rpm,
                setup.redline_rpm,
                setup.idle_rpm,
                setup.derived_rpm,
                setup.flywheel,
                setup.shift_delay,
                setup.boost_torque_multiplier,
                setup.power_multiplier,
                setup.driven_radius,
                setup.drag_coefficient,
            ],
        ),
        (
            "flags",
            vec![
                flag(setup.automatic),
                flag(setup.traction_control),
                flag(setup.stability_control),
                flag(setup.driven_axles[0]),
                flag(setup.driven_axles[1]),
            ],
        ),
        ("driveWeights", setup.drive_weights.to_vec()),
        (
            "collisionSpheres",
            setup
                .collision_spheres
                .iter()
                .flat_map(|sphere| {
                    [
                        sphere.position[0],
                        sphere.position[1],
                        sphere.position[2],
                        sphere.radius,
                    ]
                })
                .collect(),
        ),
        (
            "wheels",
            setup
                .wheels
                .iter()
                .flat_map(|wheel| {
                    let [x, y, z] = wheel.mount;
                    [
                        x,
                        y,
                        z,
                        wheel.natural,
                        wheel.radius,
                        wheel.spring,
                        wheel.mass,
                        wheel.minimum,
                        wheel.maximum,
                        wheel.damper,
                        wheel.peak_longitudinal,
                    ]
                })
                .collect(),
        ),
        ("groundProbes", setup.ground_probes.iter().flatten().copied().collect()),
        ("upshiftRpm", setup.upshift_rpm.clone()),
        ("lowestGear", vec![setup.lowest_gear()]),
        ("ratio", ratio),
        ("rawRatio", gears.iter().map(|&gear| setup.raw_ratio(gear)).collect()),
        (
            "steadyTorque",
            rpms.iter().map(|&rpm| setup.steady_torque(rpm)).collect(),
        ),
        (
            "steadyTransfer",
            rpms.iter().map(|&rpm| setup.steady_transfer(rpm)).collect(),
        ),
        ("steadyWheelForce", forces),
        (
            "rollingResistance",
            speeds.iter().map(|&speed| setup.rolling_resistance(speed)).collect(),
        ),
        (
            "roadResistance",
            speeds.iter().map(|&speed| setup.road_resistance(speed)).collect(),
        ),
    ]
}

/// TypeScript's value of a `describe` key, flattened, with booleans as 1 and 0 and `null` as nothing.
fn flatten(value: &Value, out: &mut Vec<f64>) {
    match value {
        Value::Null => {}
        Value::Array(items) => items.iter().for_each(|item| flatten(item, out)),
        Value::Bool(flag) => out.push(if *flag { 1.0 } else { 0.0 }),
        Value::Number(_) => out.push(value.as_f64().unwrap()),
        _ => out.push(number(value)),
    }
}

#[test]
fn vehicle_setup_matches_the_typescript_engine() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../..");
    let game = root.join("game");
    let oracle = std::env::var_os("FR3_TS_VEHICLE_SETUP_ORACLE").filter(|path| Path::new(path).is_file());
    let (Some(oracle), true) = (oracle, game.is_dir()) else {
        let reason = "needs game/ and FR3_TS_VEHICLE_SETUP_ORACLE pointing at engine/scripts/rust-oracle-vehicle-setup.ts output";
        assert!(
            std::env::var_os("CI").is_none(),
            "vehicle setup oracle test cannot run in CI: it {reason}"
        );
        eprintln!("skipping the vehicle setup oracle test: it {reason}");
        return;
    };

    let vfs = DirVfs::open(&game).unwrap();
    let read_text = |path: &str| vfs.read_unpacked(path).map(|bytes| decode_database_text(&bytes));
    let db = load_vehicle_databases(read_text).unwrap();

    let (mut lines, mut fuzzed, mut values, mut mismatches) = (0, 0, 0usize, 0);
    let (mut nan_loads, mut singular) = (0, 0);
    let mut cars = std::collections::BTreeSet::new();
    for line in std::io::BufReader::new(std::fs::File::open(oracle).unwrap()).lines() {
        let line: Value = serde_json::from_str(&line.unwrap()).unwrap();
        lines += 1;
        let car = line["car"].as_str().unwrap();
        let config = resolve_car_config(&db, car).unwrap();
        let options = options(&line["options"]);
        let patch = line.get("patch");
        if patch.is_some() {
            fuzzed += 1;
        } else {
            cars.insert(car.to_owned());
        }
        let wanted = &line["setup"];
        let setup = match patch {
            Some(patch) => with_patch(&config, patch, |config| VehicleSetup::new(config, options)),
            None => VehicleSetup::new(&config, options),
        };
        let what = || format!("{car} (line {lines}, options {}, patch {patch:?})", line["options"]);
        if let Some(message) = wanted.get("threw").and_then(Value::as_str) {
            assert!(
                patch.is_some(),
                "{}: TypeScript threw {message} for an installed car",
                what()
            );
            if message.starts_with("Cannot read properties of null") {
                assert!(
                    setup.inverse_inertia.is_none(),
                    "{}: TypeScript's inverse inertia is null",
                    what()
                );
                singular += 1;
            } else {
                assert!(
                    message.starts_with("Cannot read properties of undefined"),
                    "{}: {message}",
                    what()
                );
                nan_loads += 1;
            }
            continue;
        }
        let mut expected_inverse = Vec::new();
        flatten(&wanted["inverseInertia"], &mut expected_inverse);
        let actual_inverse: Vec<f64> = setup
            .inverse_inertia
            .map(|inverse| inverse.iter().map(|&value| f64::from(value)).collect())
            .unwrap_or_default();
        let mut sections = describe(&setup);
        sections.push(("inverseInertia", actual_inverse));
        for (key, actual) in sections {
            let mut expected = Vec::new();
            flatten(&wanted[key], &mut expected);
            values += expected.len();
            let ok = expected.len() == actual.len() && expected.iter().zip(&actual).all(|(a, b)| same(*a, *b));
            if !ok {
                mismatches += 1;
                if mismatches <= 10 {
                    eprintln!(
                        "{} {key} mismatch:\n  typescript: {expected:?}\n  rust:       {actual:?}",
                        what()
                    );
                }
            }
        }
    }
    eprintln!(
        "vehicle setup oracle: {} cars, {lines} setups ({fuzzed} fuzzed), {values} values compared bit for bit, \
         {nan_loads} NaN-load and {singular} singular-inertia throws",
        cars.len()
    );
    assert_eq!(mismatches, 0, "setups differ from TypeScript's");
    assert_eq!(cars.len(), 148, "every installed car");
    assert_eq!(lines - fuzzed, 148 * 4, "four option sets per car");
    assert_eq!(fuzzed, 1500, "fuzzed variants");
}
