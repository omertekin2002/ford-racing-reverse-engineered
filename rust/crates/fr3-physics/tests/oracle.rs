//! Compares the vehicle model's pure functions with the TypeScript engine's, as written by
//! `engine/scripts/rust-oracle-physics.ts` to the file named by `FR3_TS_PHYSICS_ORACLE`: every installed car (read from
//! `game/` through `fr3-formats`, as the TypeScript engine reads it) over fixed input grids, and fuzzed records with
//! edge-case inputs. Every number must have the same bits, except that any NaN matches any NaN (JavaScript cannot
//! tell NaN payloads apart, and V8 and Rust produce different ones).
//!
//! The one deliberate difference: where TypeScript throws (a table lookup at a NaN position), Rust must return NaN
//! (a NaN `capacity` for `tyre_capacity`); see `fr3_physics::vehicle`.
//!
//! The test is skipped without `game/` or its oracle, except under CI, where either one missing is a failure.

use std::io::BufRead;
use std::path::Path;

use fr3_formats::databases::{
    BodyFields, BodyRecord, ControlFields, ControlRecord, EngineFields, Pair, PointMass, SetupFields, SetupRecord,
    TyreFields, TyreRecord, decode_database_text, load_vehicle_databases, resolve_car_config,
};
use fr3_physics::{
    MassProperties, TyreCapacity, combined_slip, compute_mass_properties, engine_torque_at_rpm, steering_target,
    torque_at_rpm, tyre_capacity, wheel_rolling_resistance,
};
use fr3_vfs::{DirVfs, Vfs};
use serde_json::Value;

/// `engine/scripts/rust-oracle-physics.ts`'s number encoding: the hex of the little-endian IEEE 754 bits.
fn number(value: &Value) -> f64 {
    let hex = value
        .as_str()
        .unwrap_or_else(|| panic!("expected a number, got {value}"));
    f64::from_bits(u64::from_str_radix(hex, 16).unwrap())
}

fn optional(value: &Value) -> Option<f64> {
    (!value.is_null()).then(|| number(value))
}

fn numbers(value: &Value) -> Vec<f64> {
    value.as_array().unwrap().iter().map(number).collect()
}

fn pairs(value: &Value) -> Option<Vec<Pair>> {
    (!value.is_null()).then(|| {
        value
            .as_array()
            .unwrap()
            .iter()
            .map(|pair| numbers(pair).try_into().unwrap())
            .collect()
    })
}

fn flag(value: &Value) -> bool {
    value.as_bool().unwrap()
}

/// What TypeScript computed: numbers, or the message it threw.
#[derive(Debug)]
enum Expected {
    Values(Vec<f64>),
    Threw(String),
}

/// A result: a number, or [patch, capacity, longCapacity], or [message] when TypeScript threw.
fn expected(value: &Value) -> Expected {
    match value {
        Value::Array(items) if items.len() == 1 && !is_bits(&items[0]) => {
            Expected::Threw(items[0].as_str().unwrap().to_owned())
        }
        Value::Array(items) => Expected::Values(items.iter().map(number).collect()),
        _ => Expected::Values(vec![number(value)]),
    }
}

fn is_bits(value: &Value) -> bool {
    value
        .as_str()
        .is_some_and(|text| text.len() == 16 && text.bytes().all(|byte| byte.is_ascii_hexdigit()))
}

fn same(a: f64, b: f64) -> bool {
    a.to_bits() == b.to_bits() || (a.is_nan() && b.is_nan())
}

fn mass_values(mass: &MassProperties) -> Vec<f64> {
    let mut values = vec![mass.mass];
    values.extend(mass.center_of_mass);
    values.extend(mass.inertia_tensor);
    values
}

fn capacity_values(capacity: &TyreCapacity) -> Vec<f64> {
    vec![capacity.patch, capacity.capacity, capacity.long_capacity]
}

#[derive(Default)]
struct Tally {
    values: usize,
    throws: usize,
    mismatches: usize,
}

impl Tally {
    /// Compares `actual` with what TypeScript computed. `nan_at` is the value that must be NaN where TypeScript threw.
    fn check(&mut self, what: impl FnOnce() -> String, wanted: &Value, actual: &[f64], nan_at: usize) {
        let ok = match expected(wanted) {
            Expected::Values(values) => {
                self.values += values.len();
                values.len() == actual.len() && values.iter().zip(actual).all(|(a, b)| same(*a, *b))
            }
            Expected::Threw(message) => {
                self.throws += 1;
                message.starts_with("Cannot read properties of undefined") && actual[nan_at].is_nan()
            }
        };
        if !ok {
            self.mismatches += 1;
            if self.mismatches <= 10 {
                let bits: Vec<String> = actual.iter().map(|value| format!("{:016x}", value.to_bits())).collect();
                eprintln!("{} mismatch:\n  typescript: {wanted}\n  rust:       {bits:?}", what());
            }
        }
    }
}

fn point(value: &Value) -> PointMass {
    PointMass {
        component: value[0].as_str().unwrap().to_owned(),
        mass: number(&value[1]),
        position: numbers(&value[2]).try_into().unwrap(),
    }
}

/// A fuzz tyre: [TYRE_PATCH_LENGTH, WIDTH, ROAD_MAGIC_GRIP_NUMBER, OFFROAD_MAGIC_GRIP_NUMBER, ROLLING_RESISTANCE,
/// verticalLoad].
fn tyre(value: &Value) -> TyreRecord {
    TyreRecord {
        id: "fuzz".to_owned(),
        parent_id: None,
        fields: TyreFields {
            tyre_patch_length: optional(&value[0]),
            width: optional(&value[1]),
            road_magic_grip_number: optional(&value[2]),
            offroad_magic_grip_number: optional(&value[3]),
            rolling_resistance: optional(&value[4]),
            ..Default::default()
        },
        longitudinal_slip: None,
        lateral_slip: None,
        vertical_load: pairs(&value[5]),
        camber_thrust: None,
        sounds: Vec::new(),
    }
}

fn cases(line: &Value) -> &[Value] {
    line["cases"].as_array().unwrap()
}

#[test]
fn vehicle_model_matches_the_typescript_engine() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../..");
    let game = root.join("game");
    let oracle = std::env::var_os("FR3_TS_PHYSICS_ORACLE").filter(|path| Path::new(path).is_file());
    let (Some(oracle), true) = (oracle, game.is_dir()) else {
        let reason = "needs game/ and FR3_TS_PHYSICS_ORACLE pointing at engine/scripts/rust-oracle-physics.ts output";
        assert!(
            std::env::var_os("CI").is_none(),
            "physics oracle test cannot run in CI: it {reason}"
        );
        eprintln!("skipping the physics oracle test: it {reason}");
        return;
    };

    // Read as TypeScript's vfs.readText reads them.
    let vfs = DirVfs::open(&game).unwrap();
    let read_text = |path: &str| vfs.read_unpacked(path).map(|bytes| decode_database_text(&bytes));
    let db = load_vehicle_databases(read_text).unwrap();

    let mut lines = std::io::BufReader::new(std::fs::File::open(oracle).unwrap())
        .lines()
        .map(|line| serde_json::from_str::<Value>(&line.unwrap()).unwrap());
    let header = lines.next().expect("an empty oracle");
    let grid = |name: &str| numbers(&header["grid"][name]);
    let (speeds, inputs) = (grid("steeringSpeeds"), grid("steeringInputs"));
    let (percents, angles) = (grid("slipPercents"), grid("slipAngles"));
    let (loads, frictions, cambers) = (grid("loads"), grid("frictions"), grid("cambers"));
    let (rolling_loads, angular_speeds, drags) = (grid("rollingLoads"), grid("angularSpeeds"), grid("surfaceDrags"));

    let mut tally = Tally::default();
    let mut cars = 0;
    let mut fuzz = std::collections::BTreeMap::<String, usize>::new();
    for line in lines {
        if let Some(car) = line.get("car").and_then(Value::as_str) {
            cars += 1;
            let config = resolve_car_config(&db, car).unwrap();
            let tyres = [config.front_tyre, config.rear_tyre];
            let wheel_masses = numbers(&line["wheelMasses"]);
            for (tyre, mass) in tyres.iter().zip(&wheel_masses) {
                let expected = fr3_physics::js::js_max(1.0, tyre.fields.mass.unwrap_or(30.0));
                assert!(same(*mass, expected), "{car} wheel mass {mass} != {expected}");
            }

            let mass = compute_mass_properties(&config.body, config.setup);
            tally.check(|| format!("{car} mass"), &line["mass"], &mass_values(&mass), 0);

            for case in line["torque"].as_array().unwrap() {
                let rpm = number(&case[0]);
                let torque = engine_torque_at_rpm(config.engine, rpm);
                tally.check(|| format!("{car} torque at {rpm}"), &case[1], &[torque], 0);
            }

            let mut steering = line["steering"].as_array().unwrap().iter();
            for &speed in &speeds {
                for &input in &inputs {
                    for analog in [false, true] {
                        let target = steering_target(config.control, speed, input, analog);
                        let what = || format!("{car} steering at {speed}, {input}, {analog}");
                        tally.check(what, steering.next().unwrap(), &[target], 0);
                    }
                }
            }
            assert!(steering.next().is_none(), "{car}: extra steering results");

            let (mut slip, mut capacity, mut rolling) = (
                line["slip"].as_array().unwrap().iter(),
                line["capacity"].as_array().unwrap().iter(),
                line["rolling"].as_array().unwrap().iter(),
            );
            for (t, (tyre, &wheel_mass)) in tyres.iter().zip(&wheel_masses).enumerate() {
                for lateral in [false, true] {
                    let table = if lateral {
                        &tyre.lateral_slip
                    } else {
                        &tyre.longitudinal_slip
                    };
                    for &percent in &percents {
                        for &angle in &angles {
                            let value = combined_slip(table.as_deref(), percent, angle, lateral);
                            let what = || format!("{car} tyre {t} slip at {percent}, {angle}, {lateral}");
                            tally.check(what, slip.next().unwrap(), &[value], 0);
                        }
                    }
                }
                for &load in &loads {
                    for &friction in &frictions {
                        for road in [false, true] {
                            for &camber in &cambers {
                                let value = tyre_capacity(tyre, wheel_mass, load, friction, road, camber);
                                let what =
                                    || format!("{car} tyre {t} capacity at {load}, {friction}, {road}, {camber}");
                                tally.check(what, capacity.next().unwrap(), &capacity_values(&value), 1);
                            }
                        }
                    }
                }
                for &load in &rolling_loads {
                    for &angular in &angular_speeds {
                        for &drag in &drags {
                            let value = wheel_rolling_resistance(tyre, load, angular, drag);
                            let what = || format!("{car} tyre {t} rolling at {load}, {angular}, {drag}");
                            tally.check(what, rolling.next().unwrap(), &[value], 0);
                        }
                    }
                }
            }
            assert!(
                slip.next().is_none() && capacity.next().is_none() && rolling.next().is_none(),
                "{car}: extra tyre results"
            );
        } else if let Some(kind) = line.get("fuzz").and_then(Value::as_str) {
            let index = *fuzz.entry(kind.to_owned()).and_modify(|count| *count += 1).or_insert(1);
            let record = &line["record"];
            let what = |detail: String| move || format!("fuzz {kind} #{index} {detail}");
            match kind {
                "mass" => {
                    let body = BodyRecord {
                        id: "fuzz".to_owned(),
                        parent_id: None,
                        fields: BodyFields {
                            dimensions: (!record[1].is_null()).then(|| numbers(&record[1]).try_into().unwrap()),
                            ..Default::default()
                        },
                        masses: record[0].as_array().unwrap().iter().map(point).collect(),
                        collision_spheres: Vec::new(),
                        aerofoils: Vec::new(),
                    };
                    let setup = SetupRecord {
                        id: "fuzz".to_owned(),
                        parent_id: None,
                        fields: SetupFields::default(),
                        gear_ratios: Vec::new(),
                        ballast: (!record[2].is_null()).then(|| point(&record[2])),
                    };
                    let mass = compute_mass_properties(&body, &setup);
                    tally.check(what(String::new()), &cases(&line)[0], &mass_values(&mass), 0);
                }
                "torque" => {
                    let fields = EngineFields {
                        max_rpm: optional(&record[0]),
                        torque_modifier: optional(&record[1]),
                        ..Default::default()
                    };
                    let torque = numbers(&record[2]);
                    for case in cases(&line) {
                        let rpm = number(&case[0]);
                        let value = torque_at_rpm(&fields, &torque, rpm);
                        tally.check(what(format!("at {rpm}")), &case[1], &[value], 0);
                    }
                }
                "steering" => {
                    let control = ControlRecord {
                        id: "fuzz".to_owned(),
                        fields: ControlFields {
                            steering_angle_max_speed: optional(&record[0]),
                            steering_angle_array: pairs(&record[1]),
                            dpad_input_array: pairs(&record[2]),
                            ..Default::default()
                        },
                    };
                    for case in cases(&line) {
                        let (speed, input, analog) = (number(&case[0]), number(&case[1]), flag(&case[2]));
                        let value = steering_target(&control, speed, input, analog);
                        tally.check(what(format!("at {speed}, {input}, {analog}")), &case[3], &[value], 0);
                    }
                }
                "slip" => {
                    let table: Option<Vec<Vec<f64>>> =
                        (!record.is_null()).then(|| record.as_array().unwrap().iter().map(numbers).collect());
                    for case in cases(&line) {
                        let (lateral, percent, angle) = (flag(&case[0]), number(&case[1]), number(&case[2]));
                        let value = combined_slip(table.as_deref(), percent, angle, lateral);
                        tally.check(what(format!("at {percent}, {angle}, {lateral}")), &case[3], &[value], 0);
                    }
                }
                "capacity" => {
                    let tyre = tyre(record);
                    for case in cases(&line) {
                        let (mass, load, friction) = (number(&case[0]), number(&case[1]), number(&case[2]));
                        let (road, camber) = (flag(&case[3]), number(&case[4]));
                        let value = tyre_capacity(&tyre, mass, load, friction, road, camber);
                        let detail = format!("at {mass}, {load}, {friction}, {road}, {camber}");
                        tally.check(what(detail), &case[5], &capacity_values(&value), 1);
                    }
                }
                "rolling" => {
                    let tyre = tyre(record);
                    for case in cases(&line) {
                        let (load, angular, drag) = (number(&case[0]), number(&case[1]), number(&case[2]));
                        let value = wheel_rolling_resistance(&tyre, load, angular, drag);
                        tally.check(what(format!("at {load}, {angular}, {drag}")), &case[3], &[value], 0);
                    }
                }
                _ => panic!("unknown fuzz kind {kind}"),
            }
        } else {
            panic!("unexpected oracle line {line}");
        }
    }

    eprintln!(
        "physics oracle: {cars} cars and {fuzz:?} fuzz records, {} values compared bit for bit, {} TypeScript throws \
         matched by NaN, {} mismatches",
        tally.values, tally.throws, tally.mismatches
    );
    assert_eq!(cars, 148, "every installed car");
    for (kind, count) in [
        ("mass", 400),
        ("torque", 300),
        ("steering", 300),
        ("slip", 400),
        ("capacity", 300),
        ("rolling", 300),
    ] {
        assert_eq!(fuzz.get(kind), Some(&count), "{kind} fuzz records");
    }
    assert!(tally.throws > 0, "the fuzz should reach TypeScript's throwing lookups");
    assert_eq!(
        tally.mismatches, 0,
        "the vehicle model differs from the TypeScript engine"
    );
}
