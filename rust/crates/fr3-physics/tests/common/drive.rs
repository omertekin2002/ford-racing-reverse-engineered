//! Replays `engine/scripts/rust-oracle-drive.ts`'s runs with `fr3_physics::sim::Vehicle` and compares every frame.
//! Shared by `tests/drive_oracle.rs` and `examples/drive_parity.rs` (which also runs on wasm32-wasip1).

use std::io::BufRead;
use std::path::Path;

use fr3_formats::databases::{decode_database_text, load_vehicle_databases, resolve_car_config};
use fr3_physics::VehicleOptions;
use fr3_physics::sim::{DrivingInput, Vehicle};
use fr3_physics::track::{GroundSurface, PlaneTrack};
use fr3_vfs::{DirVfs, Vfs};
use serde_json::Value;

/// The script's number encoding: the hex of the little-endian IEEE 754 bits.
fn number(value: &Value) -> f64 {
    let hex = value
        .as_str()
        .unwrap_or_else(|| panic!("expected a number, got {value}"));
    f64::from_bits(u64::from_str_radix(hex, 16).unwrap())
}

fn optional(value: &Value) -> Option<f64> {
    (!value.is_null()).then(|| number(value))
}

/// The script's `stateVector`, in its order.
pub fn state_vector(car: &Vehicle) -> Vec<f64> {
    let s = &car.state;
    let flag = |value: bool| if value { 1.0 } else { 0.0 };
    let mut values = Vec::with_capacity(120);
    values.extend(s.position);
    values.extend(s.orientation);
    values.extend(s.forward);
    values.extend(s.right);
    values.extend(s.up);
    values.extend(s.linear_velocity);
    values.extend(s.angular_velocity);
    values.extend([
        s.speed_mps,
        s.speed_mph,
        s.speed_kph,
        s.rpm,
        s.induction_pressure,
        s.turbo_speed,
        s.gear,
        s.throttle,
        s.brake,
        s.steer_angle_rad,
        flag(s.handbrake),
        s.boost_charges,
        s.boost_timer,
        flag(s.boost_active),
        s.last_impact_impulse,
        f64::from(car.rollover_resets()),
    ]);
    for w in &s.wheels {
        values.extend(w.world_pos);
        values.extend([
            w.compression,
            w.steer_angle,
            w.spin_angle,
            w.angular_vel,
            w.slip_ratio,
            w.slip_angle,
            flag(w.grounded),
            flag(w.surface_name != 0),
        ]);
    }
    let p = car.internals();
    values.extend([
        p.auto_shift_timer,
        p.clutch,
        p.shift_remaining,
        p.handbrake_amount,
        p.launch_grip,
        p.hill_hold,
        flag(p.boost_held),
        p.fuel,
        p.fuel_output,
        p.engine_phase,
        p.engine_load,
        p.flipped_time,
    ]);
    for runtime in &p.wheel_runtime {
        values.extend([runtime.length, runtime.extension_speed, runtime.lateral_force]);
    }
    values
}

/// What each entry of [`state_vector`] is, for mismatch reports.
pub fn state_names() -> Vec<String> {
    let mut names: Vec<String> = Vec::new();
    let mut push = |prefix: &str, fields: &[&str]| names.extend(fields.iter().map(|field| format!("{prefix}{field}")));
    push("position.", &["x", "y", "z"]);
    push("orientation.", &["x", "y", "z", "w"]);
    for v in ["forward", "right", "up", "linearVelocity", "angularVelocity"] {
        push(&format!("{v}."), &["x", "y", "z"]);
    }
    push(
        "",
        &[
            "speedMps",
            "speedMph",
            "speedKph",
            "rpm",
            "inductionPressure",
            "turboSpeed",
            "gear",
            "throttle",
            "brake",
            "steerAngleRad",
            "handbrake",
            "boostCharges",
            "boostTimer",
            "boostActive",
            "lastImpactImpulse",
            "rolloverResets",
        ],
    );
    for i in 0..4 {
        push(
            &format!("wheels[{i}]."),
            &[
                "worldPos.x",
                "worldPos.y",
                "worldPos.z",
                "compression",
                "steerAngle",
                "spinAngle",
                "angularVel",
                "slipRatio",
                "slipAngle",
                "grounded",
                "surfaceName",
            ],
        );
    }
    push(
        "",
        &[
            "autoShiftTimer",
            "clutch",
            "shiftRemaining",
            "handbrakeAmount",
            "launchGrip",
            "hillHold",
            "boostHeld",
            "fuel",
            "fuelOutput",
            "enginePhase",
            "engineLoad",
            "flippedTime",
        ],
    );
    for i in 0..4 {
        push(
            &format!("wheelRuntime[{i}]."),
            &["length", "extensionSpeed", "lateralForce"],
        );
    }
    names
}

/// The script's FNV-1a digest over each value's low then high 32-bit word.
pub fn digest(values: &[f64]) -> u32 {
    let mut hash: u32 = 0x811c9dc5;
    for value in values {
        let bits = value.to_bits();
        for word in [bits as u32, (bits >> 32) as u32] {
            hash = (hash ^ word).wrapping_mul(0x01000193);
        }
    }
    hash
}

fn same(a: f64, b: f64) -> bool {
    a.to_bits() == b.to_bits()
}

/// The totals of a replay.
#[derive(Debug, Default)]
pub struct Report {
    pub runs: usize,
    pub cars: std::collections::BTreeSet<String>,
    pub frames: usize,
    pub values: usize,
    pub threw: usize,
    /// One message per run that diverged, naming its first differing frame.
    pub mismatches: Vec<String>,
    /// How many frames reached each situation, to show what the scenarios exercise.
    pub coverage: std::collections::BTreeMap<&'static str, usize>,
}

/// Counts the situations a frame's state shows.
fn cover(coverage: &mut std::collections::BTreeMap<&'static str, usize>, car: &Vehicle) {
    let s = &car.state;
    let p = car.internals();
    let mut count = |name: &'static str, hit: bool| {
        if hit {
            *coverage.entry(name).or_default() += 1;
        }
    };
    count("reverse gear", s.gear < 0.0);
    count("neutral", s.gear == 0.0);
    count("gear 4 or higher", s.gear >= 4.0);
    count("barrier or ground impact", s.last_impact_impulse > 0.0);
    count("boost active", s.boost_active);
    count("handbrake", s.handbrake);
    count("hill-start grip", p.launch_grip > 1.0);
    count("hill hold", p.hill_hold > 0.0);
    count("some wheel airborne", s.wheels.iter().any(|w| !w.grounded));
    count("all wheels airborne", s.wheels.iter().all(|w| !w.grounded));
    count("upside down", s.up[1] < 0.35);
    count("rollover recovered (cumulative)", car.rollover_resets() > 0);
    count("shifting", p.shift_remaining > 0.0);
    count("above 50 m/s", s.speed_mps > 50.0);
    count("turbo spooled", s.induction_pressure > 0.0);
    count(
        "sliding (|slip angle| > 0.2)",
        s.wheels.iter().any(|w| w.slip_angle.abs() > 0.2),
    );
    count(
        "wheelspin (|slip ratio| > 0.3)",
        s.wheels.iter().any(|w| w.slip_ratio.abs() > 0.3),
    );
    count("rev limiter (rpm > redline)", s.rpm > s.redline_rpm);
}

/// Replays every run of the oracle at `oracle` with the cars of `game`.
pub fn replay(game: &Path, oracle: &Path) -> Report {
    let vfs = DirVfs::open(game).unwrap();
    let read_text = |path: &str| vfs.read_unpacked(path).map(|bytes| decode_database_text(&bytes));
    let db = load_vehicle_databases(read_text).unwrap();
    let names = state_names();
    let mut report = Report::default();
    for line in std::io::BufReader::new(std::fs::File::open(oracle).unwrap()).lines() {
        let line: Value = serde_json::from_str(&line.unwrap()).unwrap();
        let car_id = line["car"].as_str().unwrap();
        let scenario = line["scenario"].as_str().unwrap();
        report.runs += 1;
        report.cars.insert(car_id.to_owned());
        let config = resolve_car_config(&db, car_id).unwrap();
        let track = &line["track"];
        let surface = &track["surface"];
        let track = PlaneTrack::new(
            number(&track["height"]),
            number(&track["slopeX"]),
            number(&track["slopeZ"]),
            track["surfaceName"].as_str().unwrap(),
            (!surface.is_null()).then(|| GroundSurface {
                friction: optional(&surface["friction"]),
                drag: optional(&surface["drag"]),
                valid_racing_surface: surface["validRacingSurface"].as_bool(),
            }),
            optional(&track["wallX"]),
        );
        let options = &line["options"];
        let options = VehicleOptions {
            automatic: options.get("automatic").and_then(Value::as_bool),
            boost_torque_multiplier: options.get("boostTorqueMultiplier").map(number),
            power_multiplier: options.get("powerMultiplier").map(number),
            traction_control: options.get("tractionControl").and_then(Value::as_bool),
            stability_control: options.get("stabilityControl").and_then(Value::as_bool),
        };
        let start = &line["start"];
        let position: [f64; 3] = start["position"]
            .as_array()
            .unwrap()
            .iter()
            .map(number)
            .collect::<Vec<_>>()
            .try_into()
            .unwrap();
        let yaw = number(&start["yaw"]);
        let mut car = match Vehicle::new(&config, options, &track, position, yaw) {
            Ok(car) => car,
            Err(error) => {
                assert!(
                    line.get("threw").is_some(),
                    "{car_id} {scenario}: Rust failed ({error:?}) where TypeScript ran"
                );
                report.threw += 1;
                continue;
            }
        };
        assert!(
            line.get("threw").is_none(),
            "{car_id} {scenario}: TypeScript threw where Rust ran"
        );
        if let Some(speed) = optional(&start["rolling"]) {
            car.place_rolling(&track, position, yaw, speed);
        }
        let dumps: std::collections::HashMap<i64, Vec<f64>> = line["dumps"]
            .as_array()
            .unwrap()
            .iter()
            .map(|dump| {
                (
                    dump[0].as_i64().unwrap(),
                    dump[1].as_array().unwrap().iter().map(number).collect(),
                )
            })
            .collect();
        let compare = |frame: i64, values: &[f64]| -> Option<String> {
            let wanted = dumps.get(&frame)?;
            let differing: Vec<String> = values
                .iter()
                .zip(wanted)
                .enumerate()
                .filter(|(_, (got, wanted))| !same(**got, **wanted))
                .take(8)
                .map(|(i, (got, wanted))| format!("{} {got:e} (ts {wanted:e})", names[i]))
                .collect();
            (!differing.is_empty() || values.len() != wanted.len()).then(|| differing.join(", "))
        };
        if let Some(diff) = compare(-1, &state_vector(&car)) {
            report
                .mismatches
                .push(format!("{car_id} {scenario}: differs before the first frame: {diff}"));
            continue;
        }
        let digests = line["digests"].as_array().unwrap();
        let kicks: Vec<u64> = line["kicks"]
            .as_array()
            .unwrap()
            .iter()
            .map(|kick| kick.as_u64().unwrap())
            .collect();
        for (frame, input) in line["frames"].as_array().unwrap().iter().enumerate() {
            if kicks.contains(&(frame as u64)) {
                let (center, right) = (car.center_of_mass_world(), car.state.right);
                car.apply_impulse(
                    [0.0, car.setup.mass_properties.mass * 4.0, 0.0],
                    [center[0] + right[0], center[1] + right[1], center[2] + right[2]],
                );
            }
            let flags = input[4].as_u64().unwrap();
            let input_dt = number(&input[0]);
            let driving = DrivingInput {
                throttle: number(&input[1]),
                brake: number(&input[2]),
                steer: number(&input[3]),
                handbrake: flags & 1 != 0,
                boost: flags & 2 != 0,
                gear_up_pressed: flags & 4 != 0,
                gear_down_pressed: flags & 8 != 0,
                reset_pressed: flags & 16 != 0,
                is_analog_steer: flags & 32 != 0,
            };
            car.step(&track, input_dt, &driving);
            let values = state_vector(&car);
            report.frames += 1;
            report.values += values.len();
            cover(&mut report.coverage, &car);
            let wanted = u32::from_str_radix(digests[frame].as_str().unwrap(), 16).unwrap();
            if digest(&values) != wanted {
                let detail = compare(frame as i64, &values)
                    .unwrap_or_else(|| "(no dump at this frame; rerun the script with --full for one)".to_owned());
                report
                    .mismatches
                    .push(format!("{car_id} {scenario}: first differs at frame {frame}: {detail}"));
                break;
            }
        }
    }
    report
}
