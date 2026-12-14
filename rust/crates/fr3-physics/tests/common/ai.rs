//! Replays `engine/scripts/rust-oracle-ai.ts` output against `fr3_physics::ai` (the AI driver and its car limits),
//! `fr3_physics::collision` (car-to-car contacts) and `fr3_physics::sweep` (whole AI races). Shared by
//! `tests/ai_oracle.rs`, `examples/ai_parity.rs` (which also runs on wasm32-wasip1) and `examples/ai_race.rs`.

#![allow(dead_code)]

use std::io::BufRead;
use std::path::Path;

use fr3_formats::databases::{
    DraftingTables, GameSettings, RacingLine, VehicleDatabases, load_drafting_tables, load_vehicle_databases,
    parse_game_data, resolve_car_config,
};
use fr3_physics::VehicleOptions;
use fr3_physics::ai::{
    AiCarLimits, AiDifficulty, AiDriver, AiDriverOptions, AiFrame, AiObstacle, CarTelemetry, catchup_power,
    limits_road, measure_ai_car_limits,
};
use fr3_physics::collision::resolve_car_collision;
use fr3_physics::race::{DraftingRules, OvertakeRules, RaceMode, RacePhase, TrackProgressSample, drafting_rules};
use fr3_physics::race_step::{
    RaceStepRacer, ai_control_to_driving_input, is_ai_car_blocked, resolve_track_difficulty_scales,
    update_ai_flipped_timer, update_ai_recovery,
};
use fr3_physics::sim::Vehicle;
use fr3_physics::sweep::{SweepContact, SweepFrame, SweepOptions, SweepResult, run_sweep_track};
use fr3_physics::track_spatial::TrackSpatial;
use fr3_vfs::DirVfs;
use serde_json::Value;

use super::drive::digest;
use super::track::{TrackTables, load_tables, load_track, read_text};

/// Base64 (standard alphabet, padded) to bytes.
pub fn base64(text: &str) -> Vec<u8> {
    let value = |c: u8| -> u32 {
        match c {
            b'A'..=b'Z' => u32::from(c - b'A'),
            b'a'..=b'z' => u32::from(c - b'a') + 26,
            b'0'..=b'9' => u32::from(c - b'0') + 52,
            b'+' => 62,
            b'/' => 63,
            _ => panic!("not base64: {c}"),
        }
    };
    let bytes = text.trim_end_matches('=').as_bytes();
    let mut out = Vec::with_capacity(bytes.len() * 3 / 4);
    for chunk in bytes.chunks(4) {
        let mut acc = 0u32;
        for (i, &c) in chunk.iter().enumerate() {
            acc |= value(c) << (18 - 6 * i);
        }
        let n = chunk.len() * 6 / 8;
        out.extend_from_slice(&acc.to_be_bytes()[1..1 + n]);
    }
    out
}

/// A base64 string of little-endian doubles.
pub fn doubles(value: &Value) -> Vec<f64> {
    base64(value.as_str().unwrap())
        .as_chunks::<8>()
        .0
        .iter()
        .map(|b| f64::from_le_bytes(*b))
        .collect()
}

fn bits(value: &Value) -> f64 {
    f64::from_bits(u64::from_str_radix(value.as_str().unwrap(), 16).unwrap())
}

fn same(a: f64, b: f64) -> bool {
    a.to_bits() == b.to_bits() || (a.is_nan() && b.is_nan())
}

fn first_difference(got: &[f64], wanted: &[f64], names: impl Fn(usize) -> String) -> Option<String> {
    if got.len() != wanted.len() {
        return Some(format!("{} values (ts {})", got.len(), wanted.len()));
    }
    let i = (0..got.len()).find(|&i| !same(got[i], wanted[i]))?;
    Some(format!("{} = {:e} (ts {:e})", names(i), got[i], wanted[i]))
}

/// The databases the AI oracle needs.
pub struct AiTables {
    pub track: TrackTables,
    pub vehicles: VehicleDatabases,
    pub game: GameSettings,
    pub drafting: DraftingTables,
}

pub fn load_ai_tables(vfs: &DirVfs) -> AiTables {
    AiTables {
        track: load_tables(vfs),
        vehicles: load_vehicle_databases(|path: &str| {
            fr3_vfs::Vfs::read_unpacked(vfs, path).map(|bytes| fr3_formats::databases::decode_database_text(&bytes))
        })
        .unwrap(),
        game: parse_game_data(&read_text(vfs, "DATA/ASCII/GAMEDATA.DAT")).unwrap(),
        drafting: load_drafting_tables(|path: &str| {
            fr3_vfs::Vfs::exists(vfs, path).then(|| {
                fr3_vfs::Vfs::read_unpacked(vfs, path).map(|bytes| fr3_formats::databases::decode_database_text(&bytes))
            })
        })
        .unwrap(),
    }
}

/// `draftingRules` for a sweep: the track, the lineup's first car's group and the difficulty level (0 to 2).
pub fn sweep_drafting_rules(tables: &AiTables, track: &str, level: usize) -> DraftingRules {
    let config = resolve_car_config(&tables.vehicles, fr3_physics::sweep::SWEEP_LINEUP[0]).unwrap();
    drafting_rules(
        &tables.drafting,
        track,
        config.car.fields.time_car_group_type.as_deref(),
        level,
        tables.game.difficulty[level]
            .ai_drafting_power_modifier
            .unwrap_or(f64::NAN),
    )
}

const MODES: [RaceMode; 5] = [
    RaceMode::Racing,
    RaceMode::RacingBoost,
    RaceMode::Elimination,
    RaceMode::Raceline,
    RaceMode::Overtake,
];

/// A numeric cursor over a decoded array.
struct Cursor<'v> {
    values: &'v [f64],
    at: usize,
}

impl Cursor<'_> {
    fn next(&mut self) -> f64 {
        self.at += 1;
        self.values[self.at - 1]
    }
    fn opt(&mut self) -> Option<f64> {
        let present = self.next() != 0.0;
        let value = self.next();
        present.then_some(value)
    }
    fn flag(&mut self) -> bool {
        self.next() != 0.0
    }
    fn vec3(&mut self) -> [f64; 3] {
        [self.next(), self.next(), self.next()]
    }
}

/// The car body fields the pair inputs set, in order.
fn set_body(car: &mut Vehicle, c: &mut Cursor<'_>) {
    let s = &mut car.state;
    s.position = c.vec3();
    s.orientation = [c.next(), c.next(), c.next(), c.next()];
    s.right = c.vec3();
    s.up = c.vec3();
    s.forward = c.vec3();
    s.linear_velocity = c.vec3();
    s.angular_velocity = c.vec3();
}

fn body_after(car: &Vehicle, out: &mut Vec<f64>) {
    let s = &car.state;
    out.extend(s.position);
    out.extend(s.linear_velocity);
    out.extend(s.angular_velocity);
    out.push(s.speed_mps);
    for wheel in &s.wheels {
        out.extend(wheel.world_pos);
    }
}

/// The driver's outputs and internals, as the script lists them for each frame.
const AI_OUTPUT_NAMES: [&str; 23] = [
    "throttle",
    "brake",
    "steer",
    "handbrake",
    "boost",
    "powerMultiplier",
    "driveDirection",
    "laneOffset",
    "laneDeviation",
    "steer (state)",
    "pedal",
    "previousError",
    "blockedTime",
    "stallTime",
    "reverseTime",
    "reverseSteer",
    "reverseAttempts",
    "lastU",
    "lastLateralOffset",
    "lastSlip",
    "slipRate",
    "crests",
    "catchupPower",
];

/// The sweep frame vector (`sweepVector` in the script).
pub fn sweep_vector(frame: &SweepFrame<'_, '_, '_>) -> Vec<f64> {
    let race = frame.race;
    let phase = match race.phase() {
        RacePhase::Intro => 0.0,
        RacePhase::Countdown => 1.0,
        RacePhase::Racing => 2.0,
        RacePhase::Finished => 3.0,
    };
    let mut values = vec![phase, race.phase_elapsed(), race.elapsed_race_time()];
    for s in race.standings() {
        values.extend([
            s.slot as f64,
            s.place as f64,
            s.progress,
            s.lap,
            s.completed_laps,
            s.lap_time,
        ]);
        match s.finish_time {
            Some(t) => values.extend([1.0, t]),
            None => values.extend([0.0, 0.0]),
        }
        values.push(s.boost_charges);
    }
    if let Some(o) = race.overtake() {
        values.extend([o.time_left, f64::from(o.overtakes), f64::from(o.recycles)]);
    }
    if let Some(d) = race.drafting() {
        values.extend(drafting_values(&d, |id| id[4..].parse::<f64>().unwrap()));
    }
    for (i, r) in frame.racers.iter().enumerate() {
        let s = &r.step.physics.state;
        values.extend(s.position);
        values.extend(s.orientation);
        values.extend(s.linear_velocity);
        values.extend(s.angular_velocity);
        values.extend([
            s.speed_mps,
            s.gear,
            s.rpm,
            s.boost_charges,
            f64::from(u8::from(s.boost_active)),
            s.last_impact_impulse,
            r.step.low_speed_timer,
            r.step.flipped_timer,
            f64::from(r.step.physics.rollover_resets()),
            frame.car_impulse[i],
        ]);
        values.extend(r.ai.internals());
    }
    values
}

/// Names for the sweep vector's entries, for mismatch reports.
fn sweep_name(i: usize, standings: usize, overtake: bool, drafting: usize, values: usize) -> String {
    const RACER: [&str; 39] = [
        "x",
        "y",
        "z",
        "qx",
        "qy",
        "qz",
        "qw",
        "vx",
        "vy",
        "vz",
        "wx",
        "wy",
        "wz",
        "speed",
        "gear",
        "rpm",
        "boostCharges",
        "boostActive",
        "lastImpactImpulse",
        "lowSpeedTimer",
        "flippedTimer",
        "rolloverResets",
        "carImpulse",
        "ai.laneOffset",
        "ai.laneDeviation",
        "ai.steer",
        "ai.pedal",
        "ai.previousError",
        "ai.blockedTime",
        "ai.stallTime",
        "ai.reverseTime",
        "ai.reverseSteer",
        "ai.reverseAttempts",
        "ai.lastU",
        "ai.lastLateralOffset",
        "ai.lastSlip",
        "ai.slipRate",
        "ai.crests",
        "",
    ];
    let head = 3 + standings * 9 + if overtake { 3 } else { 0 } + drafting;
    if i < 3 {
        return ["phase", "phaseElapsed", "elapsedRaceTime"][i].to_owned();
    }
    if i < 3 + standings * 9 {
        return format!("standing {} field {}", (i - 3) / 9, (i - 3) % 9);
    }
    if i < head {
        return format!("overtake or drafting field {}", i - 3 - standings * 9);
    }
    let per = 38;
    let _ = values;
    format!("car-{} {}", (i - head) / per, RACER[(i - head) % per])
}

/// The totals of a replay.
#[derive(Default)]
pub struct Report {
    pub limits: usize,
    pub steps: usize,
    pub pairs: usize,
    pub contacts: usize,
    pub sequences: usize,
    pub ai_frames: usize,
    pub sweeps: usize,
    pub finished: usize,
    pub sweep_frames: usize,
    pub mismatches: Vec<String>,
}

/// The loaded track the oracle's current lines are on.
struct Loaded {
    id: String,
    spatial: TrackSpatial,
    line: RacingLine,
}

fn mode_name(mode: &str) -> RaceMode {
    RaceMode::parse(mode).unwrap()
}

fn level_index(level: &str) -> usize {
    ["EASY", "MEDIUM", "HARD"].iter().position(|l| *l == level).unwrap()
}

/// Run one sweep line, checking every frame against its digest.
pub fn replay_sweep(tables: &AiTables, spatial: &TrackSpatial, line: &RacingLine, value: &Value, report: &mut Report) {
    let track = value["track"].as_str().unwrap();
    let mode = mode_name(value["mode"].as_str().unwrap());
    let level = level_index(value["difficulty"].as_str().unwrap());
    let laps = value["laps"].as_f64().unwrap();
    let label = format!("{track} {} {} laps", mode.name(), laps);
    let configs: Vec<_> = fr3_physics::sweep::SWEEP_LINEUP
        .iter()
        .map(|id| resolve_car_config(&tables.vehicles, id).unwrap())
        .collect();
    let road = limits_road();
    let limits: Vec<Option<AiCarLimits>> = configs
        .iter()
        .map(|config| measure_ai_car_limits(config, &road).unwrap())
        .collect();
    let options = SweepOptions {
        seconds: value["seconds"].as_f64().unwrap(),
        mode,
        laps,
        difficulty: tables.game.difficulty[level].clone(),
        track_offsets: value["trackOffsets"]
            .as_array()
            .map(|o| [bits(&o[0]), bits(&o[1]), bits(&o[2])]),
        overtake: value["overtake"].as_array().map(|o| OvertakeRules {
            time_limit: bits(&o[0]),
            required: bits(&o[1]),
            start_spacing: bits(&o[2]),
            race_spacing: bits(&o[3]),
            ai_mod: bits(&o[4]),
        }),
        // DRAFTING's rules as Rust looks them up, checked against the script's below.
        drafting: (mode == RaceMode::Drafting).then(|| sweep_drafting_rules(tables, track, level)),
    };
    if let Some(rules) = options.drafting {
        let wanted = value["drafting"].as_array().map(|d| (bits(&d[0]), bits(&d[1])));
        if wanted.is_none_or(|(time, power)| !same(rules.time_limit, time) || !same(rules.ai_power, power)) {
            report
                .mismatches
                .push(format!("{label}: drafting rules {rules:?} (ts {wanted:?})"));
            return;
        }
    }
    let digests = value["digests"].as_array().unwrap();
    let dumps = value["dumps"].as_array().unwrap();
    let mut diverged: Option<String> = None;
    let mut frames = 0;
    let outcome = run_sweep_track(spatial, line, &configs, &limits, &options, |frame| {
        frames = frame.frame + 1;
        if diverged.is_some() {
            return;
        }
        let values = sweep_vector(frame);
        let Some(want) = digests.get(frame.frame).and_then(Value::as_str) else {
            diverged = Some(format!("Rust ran past the script's {} frames", digests.len()));
            return;
        };
        if format!("{:08x}", digest(&values)) != want {
            let standings = frame.race.standings().len();
            let overtake = frame.race.overtake().is_some();
            let drafting = frame.race.drafting().map_or(0, |d| drafting_values(&d, |_| 0.0).len());
            let detail = dumps
                .iter()
                .find(|d| d[0].as_u64() == Some(frame.frame as u64))
                .map_or_else(
                    || "no dump at that frame".to_owned(),
                    |d| {
                        first_difference(&values, &doubles(&d[1]), |i| {
                            sweep_name(i, standings, overtake, drafting, values.len())
                        })
                        .unwrap_or_default()
                    },
                );
            diverged = Some(format!("frame {} diverged ({detail})", frame.frame));
        }
    });
    report.sweeps += 1;
    report.sweep_frames += frames;
    let (result, race) = match outcome {
        Ok(done) => done,
        Err(error) => {
            report.mismatches.push(format!("{label}: {error}"));
            return;
        }
    };
    if race.phase() == RacePhase::Finished {
        report.finished += 1;
    }
    if let Some(problem) = diverged {
        report.mismatches.push(format!("{label}: {problem}"));
        return;
    }
    if frames != digests.len() {
        report
            .mismatches
            .push(format!("{label}: Rust ran {frames} frames (ts {})", digests.len()));
        return;
    }
    let got = result_vector(&result);
    let wanted = doubles(&value["resultBits"]);
    if let Some(difference) = first_difference(&got, &wanted, |i| format!("result[{i}]")) {
        report.mismatches.push(format!("{label}: result {difference}"));
    }
}

/// `resultVector` in the script.
pub fn result_vector(result: &SweepResult) -> Vec<f64> {
    let mut values = Vec::new();
    for car in &result.cars {
        values.extend([
            car.distance,
            car.wrong_way_seconds,
            car.reversing_seconds,
            f64::from(car.flip_resets),
            f64::from(u8::from(car.nan)),
            car.spin_outs.len() as f64,
        ]);
        for spin in &car.spin_outs {
            let contact = match spin.contact {
                Some(SweepContact::Car) => 0.0,
                Some(SweepContact::Wall) => 1.0,
                Some(SweepContact::Both) => 2.0,
                None => -1.0,
            };
            values.extend([spin.time, contact, f64::from(u8::from(spin.contact.is_some()))]);
        }
    }
    match result.overtake {
        Some(o) => values.extend([
            1.0,
            o.time_limit,
            o.required,
            f64::from(o.overtakes),
            f64::from(u8::from(o.reached)),
            o.time_left,
            f64::from(o.recycles),
        ]),
        None => values.push(0.0),
    }
    if let Some(d) = result.drafting {
        values.extend([
            1.0,
            d.time_limit,
            d.ai_power,
            d.caught as f64,
            d.rivals as f64,
            f64::from(u8::from(d.won)),
            d.race_time,
            d.time_left,
        ]);
    }
    values
}

/// DRAFTING's status as numbers, as the scripts' `draftingVector` writes it: the clock, the catches and the result, the
/// followed rival (`slot` of its id, its bar and whether it is followed, or -1) and every catch (slot and time).
pub fn drafting_values(d: &fr3_physics::race::DraftingStatus, slot: impl Fn(&str) -> f64) -> Vec<f64> {
    let mut values = vec![
        d.time_limit,
        d.time_left,
        d.caught as f64,
        d.rivals as f64,
        match d.result {
            None => 0.0,
            Some(fr3_physics::race::OvertakeResult::Won) => 1.0,
            Some(fr3_physics::race::OvertakeResult::Lost) => 2.0,
        },
    ];
    match &d.target {
        Some(t) => values.extend([slot(&t.id), t.power, f64::from(u8::from(t.following))]),
        None => values.extend([-1.0, 0.0, 0.0]),
    }
    for c in &d.catches {
        values.extend([slot(&c.id), c.time]);
    }
    values
}

fn replay_pairs(tables: &AiTables, value: &Value, report: &mut Report) {
    let lineup: Vec<_> = value["lineup"]
        .as_array()
        .unwrap()
        .iter()
        .map(|id| resolve_car_config(&tables.vehicles, id.as_str().unwrap()).unwrap())
        .collect();
    let road = limits_road();
    let inputs = doubles(&value["inputs"]);
    let outputs = doubles(&value["outputs"]);
    let count = value["count"].as_u64().unwrap() as usize;
    let mut input = Cursor { values: &inputs, at: 0 };
    let per_output = outputs.len() / count.max(1);
    let options = VehicleOptions {
        automatic: Some(true),
        ..VehicleOptions::default()
    };
    let mut bad = 0;
    for pair in 0..count {
        let (ia, ib) = (input.next() as usize, input.next() as usize);
        let mut a = Vehicle::new(&lineup[ia], options, &road, [0.0, 0.6, 0.0], 0.0).unwrap();
        let mut b = Vehicle::new(&lineup[ib], options, &road, [0.0, 0.6, 0.0], 0.0).unwrap();
        set_body(&mut a, &mut input);
        set_body(&mut b, &mut input);
        let mut got = vec![resolve_car_collision(&mut a, &mut b)];
        if got[0] != 0.0 {
            report.contacts += 1;
        }
        body_after(&a, &mut got);
        body_after(&b, &mut got);
        let wanted = &outputs[pair * per_output..(pair + 1) * per_output];
        if let Some(difference) = first_difference(&got, wanted, |i| format!("output[{i}]")) {
            bad += 1;
            if bad <= 5 {
                report.mismatches.push(format!("contact pair {pair}: {difference}"));
            }
        }
        report.pairs += 1;
    }
    if bad > 5 {
        report.mismatches.push(format!("{bad} contact pairs differ in all"));
    }
}

const STEP_OUTPUT_NAMES: [&str; 18] = [
    "input.throttle",
    "input.brake",
    "input.steer",
    "input.handbrake",
    "input.boost",
    "input.isAnalogSteer",
    "isAiCarBlocked",
    "flipped.timer",
    "flipped.shouldReset",
    "scales[0]",
    "scales[1]",
    "scales[2]",
    "recovery reset",
    "lowSpeedTimer",
    "flippedTimer",
    "x",
    "y",
    "z",
];

fn replay_steps(tables: &AiTables, value: &Value, report: &mut Report) {
    let config = resolve_car_config(&tables.vehicles, value["car"].as_str().unwrap()).unwrap();
    let road = limits_road();
    let options = VehicleOptions {
        automatic: Some(true),
        ..VehicleOptions::default()
    };
    let mut car = Vehicle::new(&config, options, &road, [0.0, 0.6, 0.0], 0.0).unwrap();
    let inputs = doubles(&value["inputs"]);
    let outputs = doubles(&value["outputs"]);
    let count = value["count"].as_u64().unwrap() as usize;
    let mut c = Cursor { values: &inputs, at: 0 };
    let phases = [
        RacePhase::Intro,
        RacePhase::Countdown,
        RacePhase::Racing,
        RacePhase::Finished,
    ];
    let mut bad = 0;
    for case in 0..count {
        let control = fr3_physics::race::CarControl {
            throttle: c.next(),
            brake: c.next(),
            steer: c.next(),
            handbrake: c.flag(),
            boost: c.flag(),
            power_multiplier: 1.0,
            drive_direction: c.next(),
        };
        let (gear, speed, impulse, low_speed, timer, up_y, dt) =
            (c.next(), c.next(), c.next(), c.next(), c.next(), c.next(), c.next());
        let has_offsets = c.flag();
        let offsets = c.vec3();
        let (yaw, phase, phase_elapsed) = (c.next(), phases[c.next() as usize], c.next());
        let input = ai_control_to_driving_input(&control, gear, speed);
        let (flip_timer, flip_reset) = update_ai_flipped_timer(timer, up_y, dt);
        let scales = resolve_track_difficulty_scales(has_offsets.then_some(offsets));
        car.set_pose(&road, [0.0, 0.6, 0.0], yaw);
        car.state.speed_mps = speed;
        car.state.up = [0.0, up_y, 0.0];
        let mut racer = RaceStepRacer {
            physics: car,
            low_speed_timer: low_speed,
            flipped_timer: timer,
        };
        let reset = update_ai_recovery(&mut racer, &road, dt, phase, phase_elapsed);
        car = racer.physics.clone();
        let flag = |b: bool| f64::from(u8::from(b));
        let mut got = vec![
            input.throttle,
            input.brake,
            input.steer,
            flag(input.handbrake),
            flag(input.boost),
            flag(input.is_analog_steer),
            flag(is_ai_car_blocked(impulse, speed, low_speed)),
            flip_timer,
            flag(flip_reset),
        ];
        got.extend(scales);
        got.extend([flag(reset), racer.low_speed_timer, racer.flipped_timer]);
        got.extend(car.state.position);
        let per = STEP_OUTPUT_NAMES.len();
        let wanted = &outputs[case * per..(case + 1) * per];
        if let Some(difference) = first_difference(&got, wanted, |i| STEP_OUTPUT_NAMES[i].to_owned()) {
            bad += 1;
            if bad <= 5 {
                report.mismatches.push(format!("race-step case {case}: {difference}"));
            }
        }
        report.steps += 1;
    }
    if bad > 5 {
        report.mismatches.push(format!("{bad} race-step cases differ in all"));
    }
}

fn replay_sequence(tables: &AiTables, loaded: &Loaded, value: &Value, report: &mut Report) {
    let track = &loaded.id;
    let options_values = doubles(&value["options"]);
    let mut o = Cursor {
        values: &options_values,
        at: 0,
    };
    let level = o.next() as usize;
    let mut difficulty = AiDifficulty::from(&tables.game.difficulty[level]);
    difficulty.line_variation = o.next();
    difficulty.overtake_clearance = o.next();
    difficulty.catchup_additional_power = o.next();
    difficulty.catchup_subtractive_power = o.next();
    difficulty.catchup_range_ahead = o.next();
    difficulty.catchup_range_behind = o.next();
    difficulty.catchup_start_fadeout = o.next();
    difficulty.catchup_stop_fadeout = o.next();
    difficulty.catchup_pack_spread = o.next();
    difficulty.car_base_difficulty_level = o.next();
    difficulty.car_difficulty_level_spread = o.next();
    let mut options = AiDriverOptions::new(difficulty);
    if o.flag() {
        options.track_scales = Some(o.vec3());
    } else {
        o.vec3();
    }
    options.max_speed = o.opt();
    options.pack_slot = o.opt();
    let mode = o.next();
    options.mode = (mode >= 0.0).then(|| MODES[mode as usize]);
    options.half_width = o.opt();
    options.half_length = o.opt();
    let has_limits = o.flag();
    let (braking, cornering) = (o.next(), o.next());
    options.car_limits = has_limits.then_some(AiCarLimits { braking, cornering });
    options.line_heights = match o.next() as u32 {
        1 => Some(loaded.spatial.line_heights()),
        2 => Some(doubles(&value["heights"])),
        3 => Some(vec![1.0, 2.0, 3.0]),
        _ => None,
    };
    options.power_multiplier = o.opt();
    options.overtake_block = o.opt();
    let mut ai = AiDriver::new(&loaded.line, options.clone()).unwrap();
    let frames = doubles(&value["frames"]);
    let outputs = doubles(&value["outputs"]);
    let mut f = Cursor { values: &frames, at: 0 };
    let per = AI_OUTPUT_NAMES.len();
    let mut obstacles = Vec::new();
    let mut frame = 0;
    report.sequences += 1;
    while f.at < frames.len() {
        let dt = f.next();
        let reset = f.flag();
        let position = f.vec3();
        let forward = f.vec3();
        let speed = f.next();
        let grip = f.opt();
        let braking_deceleration = f.opt();
        let blocked = f.flag();
        let has_velocity = f.flag();
        let velocity = f.vec3();
        let u = f.next();
        let lateral_offset = f.next();
        let reference_gap = f.opt();
        let boost_charges = f.opt();
        let boost_active = f.next();
        let count = f.next() as usize;
        obstacles.clear();
        for _ in 0..count {
            obstacles.push(AiObstacle {
                u: f.next(),
                lateral_offset: f.next(),
                speed: f.opt(),
                half_width: f.opt(),
                half_length: f.opt(),
            });
        }
        let player_index = f.next();
        let player = (player_index >= 0.0).then(|| obstacles[player_index as usize]);
        if reset {
            ai.reset();
        }
        let control = ai.update(
            dt,
            &AiFrame {
                car: CarTelemetry {
                    position,
                    forward,
                    speed,
                    grip,
                    braking_deceleration,
                    blocked,
                    velocity: has_velocity.then_some(velocity),
                },
                track: TrackProgressSample { u, lateral_offset },
                obstacles: &obstacles,
                reference_gap,
                boost_charges,
                boost_active: boost_active == 1.0,
                player,
            },
        );
        let mut got = vec![
            control.throttle,
            control.brake,
            control.steer,
            f64::from(u8::from(control.handbrake)),
            f64::from(u8::from(control.boost)),
            control.power_multiplier,
            control.drive_direction,
        ];
        got.extend(ai.internals());
        got.push(catchup_power(
            &options.difficulty,
            reference_gap.unwrap_or(0.0),
            options.pack_slot.unwrap_or(0.0),
        ));
        let wanted = &outputs[frame * per..(frame + 1) * per];
        report.ai_frames += 1;
        if let Some(difference) = first_difference(&got, wanted, |i| AI_OUTPUT_NAMES[i].to_owned()) {
            report.mismatches.push(format!(
                "{track} AI sequence {}: frame {frame} diverged ({difference})",
                report.sequences
            ));
            return;
        }
        frame += 1;
    }
}

pub fn replay(game: &Path, oracle: &Path) -> Report {
    let vfs = DirVfs::open(game).unwrap();
    let tables = load_ai_tables(&vfs);
    let mut report = Report::default();
    let mut loaded: Option<Loaded> = None;
    let road = limits_road();
    for text in std::io::BufReader::new(std::fs::File::open(oracle).unwrap()).lines() {
        let value: Value = serde_json::from_str(&text.unwrap()).unwrap();
        match value["kind"].as_str().unwrap() {
            "limits" => {
                let car = value["car"].as_str().unwrap();
                let config = resolve_car_config(&tables.vehicles, car).unwrap();
                let got = measure_ai_car_limits(&config, &road).unwrap();
                let wanted = (!value["braking"].is_null()).then(|| AiCarLimits {
                    braking: bits(&value["braking"]),
                    cornering: bits(&value["cornering"]),
                });
                let matches = match (got, wanted) {
                    (Some(g), Some(w)) => same(g.braking, w.braking) && same(g.cornering, w.cornering),
                    (None, None) => true,
                    _ => false,
                };
                if !matches {
                    report.mismatches.push(format!("{car}: limits {got:?} (ts {wanted:?})"));
                }
                report.limits += 1;
            }
            "pairs" => replay_pairs(&tables, &value, &mut report),
            "steps" => replay_steps(&tables, &value, &mut report),
            kind @ ("ai" | "sweep") => {
                let track = value["track"].as_str().unwrap();
                if loaded.as_ref().is_none_or(|l| l.id != track) {
                    let (spatial, _) = load_track(&vfs, &tables.track, track);
                    let line = fr3_formats::databases::parse_racing_line(&read_text(
                        &vfs,
                        &format!("DATA/ASCII/TRACKS/{track}.DAT"),
                    ))
                    .unwrap();
                    loaded = Some(Loaded {
                        id: track.to_owned(),
                        spatial,
                        line,
                    });
                }
                let current = loaded.as_ref().unwrap();
                if kind == "ai" {
                    replay_sequence(&tables, current, &value, &mut report);
                } else {
                    replay_sweep(&tables, &current.spatial, &current.line, &value, &mut report);
                }
            }
            other => report.mismatches.push(format!("unknown line kind {other}")),
        }
    }
    report
}

/// The report as one line.
pub fn summary(report: &Report) -> String {
    format!(
        "{} car limits, {} race-step cases, {} contact pairs ({} with an impulse), {} AI sequences ({} frames), {} races ({} finished, {} frames); {} mismatches",
        report.limits,
        report.steps,
        report.pairs,
        report.contacts,
        report.sequences,
        report.ai_frames,
        report.sweeps,
        report.finished,
        report.sweep_frames,
        report.mismatches.len()
    )
}
