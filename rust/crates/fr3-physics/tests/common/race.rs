//! Replays `engine/scripts/rust-oracle-race-rules.ts` against `fr3_physics::race::RaceManager`: the setups it must
//! reject, the synthetic scenarios (the same mulberry32 generator drives the same cars) and, with `--races`, real races
//! of `fr3_physics::sim::Vehicle` cars on `fr3_physics::track_spatial::TrackSpatial`. Shared by `tests/race_oracle.rs`,
//! `examples/race_parity.rs` (which also runs on wasm32-wasip1) and `examples/race.rs`.

#![allow(dead_code)]

use std::io::BufRead;
use std::path::Path;

use fr3_formats::databases::{
    RacingLine, decode_database_text, load_vehicle_databases, parse_racing_line, resolve_car_config,
};
use fr3_physics::VehicleOptions;
use fr3_physics::jsmath::{atan2, hypot};
use fr3_physics::race::{
    CarControl, DraftingRules, DraftingStatus, OvertakeResult, OvertakeRules, RaceEntrant, RaceManager, RaceMode,
    RaceObservation, RaceOptions, RacePhase, RuleLimits, TrackProgressSample, sample_racing_line,
};
use fr3_physics::sim::{DrivingInput, Vehicle};
use fr3_physics::track_spatial::{TrackProgress, TrackSpatial, wrap_track_progress};
use fr3_vfs::DirVfs;
use serde_json::Value;

use super::drive::digest;
use super::track::{TrackTables, load_tables, load_track, read_text};

fn number(value: &Value) -> f64 {
    f64::from_bits(u64::from_str_radix(value.as_str().unwrap(), 16).unwrap())
}

fn optional(value: &Value) -> Option<f64> {
    (!value.is_null()).then(|| number(value))
}

fn numbers(value: &Value) -> Vec<f64> {
    value.as_array().unwrap().iter().map(number).collect()
}

fn same(a: f64, b: f64) -> bool {
    a.to_bits() == b.to_bits()
}

/// The first index at which two vectors differ, described.
fn first_difference(got: &[f64], wanted: &[f64]) -> Option<String> {
    if let Some(i) = (0..got.len().min(wanted.len())).find(|&i| !same(got[i], wanted[i])) {
        return Some(format!("value {i}: {} (ts {})", got[i], wanted[i]));
    }
    (got.len() != wanted.len()).then(|| format!("{} values (ts {})", got.len(), wanted.len()))
}

/// mulberry32, as the script's `random`.
pub struct Random(u32);

impl Random {
    pub fn new(seed: u32) -> Self {
        Random(seed)
    }

    pub fn next(&mut self) -> f64 {
        self.0 = self.0.wrapping_add(0x6d2b79f5);
        let mut t = self.0;
        t = (t ^ (t >> 15)).wrapping_mul(t | 1);
        t ^= t.wrapping_add((t ^ (t >> 7)).wrapping_mul(t | 61));
        f64::from(t ^ (t >> 14)) / 4294967296.0
    }
}

/// The script's synthetic ground.
pub fn synthetic_ground(x: f64, z: f64) -> Option<f64> {
    let h = (x * 0.37 - z * 0.11) % 7.0;
    if h > 5.0 {
        None
    } else if h < -5.0 {
        Some(f64::NAN)
    } else {
        Some(h)
    }
}

/// The app's ground: the track's ground 4 m above the racing line's nearest point, or that point's height.
pub fn track_ground(spatial: &TrackSpatial, x: f64, z: f64) -> Option<f64> {
    let p = spatial.query_progress(x, z, None);
    let h = spatial.query_ground(x, p.point[1] + 4.0, z);
    Some(if h.hit { h.height } else { p.point[1] })
}

/// `lineLateralOffset`: the progress's lateral offset signed along the racing line's own lateral axis.
pub fn line_lateral_offset(line: &RacingLine, progress: &TrackProgress) -> f64 {
    let Some(point) = line.points.get(progress.segment_index as usize) else {
        return progress.lateral_offset;
    };
    let align = point.lateral[0] * progress.right[0] + point.lateral[2] * progress.right[2];
    if align < 0.0 {
        -progress.lateral_offset
    } else {
        progress.lateral_offset
    }
}

/// Rebuilds a script `options` object (except the ground and the line, which the caller supplies).
pub fn decode_options<'a>(value: &Value, line: RacingLine) -> RaceOptions<'a> {
    let mode = RaceMode::parse(value["mode"].as_str().unwrap()).unwrap();
    let entrants = value["entrants"]
        .as_array()
        .unwrap()
        .iter()
        .map(|e| RaceEntrant {
            id: e[0].as_str().unwrap().to_owned(),
            car_id: e[1].as_str().unwrap().to_owned(),
            is_player: e[2].as_i64() == Some(1),
            top_speed: optional(&e[3]),
        })
        .collect();
    let mut options = RaceOptions::new(line, entrants, number(&value["laps"]), mode);
    options.rule = value["rule"].as_array().map(|rule| RuleLimits {
        min_cars: optional(&rule[0]),
        max_cars: optional(&rule[1]),
        max_laps: optional(&rule[2]),
    });
    options.start_u = optional(&value["startU"]);
    options.checkpoints = (!value["checkpoints"].is_null()).then(|| numbers(&value["checkpoints"]));
    options.intro_seconds = optional(&value["intro"]);
    options.countdown_step_seconds = optional(&value["countdown"]);
    options.boost_charges_per_lap = optional(&value["boostCharges"]);
    options.boost_duration = optional(&value["boostDuration"]);
    options.overtake = value["overtake"].as_array().map(|o| OvertakeRules {
        time_limit: number(&o[0]),
        required: number(&o[1]),
        start_spacing: number(&o[2]),
        race_spacing: number(&o[3]),
        ai_mod: number(&o[4]),
    });
    options.drafting = value["drafting"].as_array().map(|d| DraftingRules {
        time_limit: number(&d[0]),
        ai_power: number(&d[1]),
    });
    options
}

fn flag(value: bool) -> f64 {
    f64::from(u8::from(value))
}

fn push_opt(values: &mut Vec<f64>, value: Option<f64>) {
    match value {
        Some(v) => values.extend([1.0, v]),
        None => values.extend([0.0, 0.0]),
    }
}

/// The script's `statusVector`.
pub fn status_vector(race: &RaceManager<'_>, ids: &[String]) -> Vec<f64> {
    let slot = |id: &str| ids.iter().position(|other| other == id).map_or(-1.0, |i| i as f64);
    let phase = match race.phase() {
        RacePhase::Intro => 0.0,
        RacePhase::Countdown => 1.0,
        RacePhase::Racing => 2.0,
        RacePhase::Finished => 3.0,
    };
    let label = race.countdown_label().map_or(-1.0, |label| {
        ["3", "2", "1", "GO!"].iter().position(|l| *l == label).unwrap() as f64
    });
    let mut values = vec![
        phase,
        race.phase_elapsed(),
        label,
        flag(race.can_move()),
        race.elapsed_race_time(),
        race.racing_count() as f64,
        flag(race.final_standings().is_some()),
    ];
    for s in race.standings() {
        values.extend([
            slot(&s.entrant.id),
            s.place as f64,
            s.progress,
            s.lap,
            s.completed_laps,
            s.lap_time,
        ]);
        push_opt(&mut values, s.best_lap_time);
        values.push(s.total_race_time);
        push_opt(&mut values, s.finish_time);
        values.extend([flag(s.wrong_way), s.boost_charges, flag(s.boost_active)]);
        push_opt(&mut values, s.eliminated_on_lap.map(|lap| lap as f64));
    }
    values.push(race.eliminations().len() as f64);
    for e in race.eliminations() {
        values.extend([slot(&e.id), e.lap as f64, e.place as f64, flag(e.is_player)]);
    }
    match race.overtake() {
        Some(o) => values.extend([
            1.0,
            o.time_limit,
            o.time_left,
            f64::from(o.overtakes),
            o.required,
            match o.result {
                None => 0.0,
                Some(OvertakeResult::Won) => 1.0,
                Some(OvertakeResult::Lost) => 2.0,
            },
            f64::from(o.recycles),
        ]),
        None => values.push(0.0),
    }
    // DRAFTING only, so the other modes' vectors stay as they were.
    if let Some(d) = race.drafting() {
        values.extend(drafting_vector(&d, slot));
    }
    for id in ids {
        values.extend([flag(race.is_eliminated(id)), flag(race.can_start_boost(id))]);
        match race.raceline(id) {
            Some(r) => {
                values.extend([1.0, r.energy, flag(r.on_line), r.lap_share]);
                push_opt(&mut values, r.last_lap_share);
            }
            None => values.push(0.0),
        }
    }
    values
}

/// The script's `draftingVector`: the clock, the catches and the result, the followed rival (slot, bar, following, or
/// -1) and every catch (slot and race time).
pub fn drafting_vector(d: &DraftingStatus, slot: impl Fn(&str) -> f64) -> Vec<f64> {
    let mut values = vec![
        d.time_limit,
        d.time_left,
        d.caught as f64,
        d.rivals as f64,
        match d.result {
            None => 0.0,
            Some(OvertakeResult::Won) => 1.0,
            Some(OvertakeResult::Lost) => 2.0,
        },
    ];
    match &d.target {
        Some(t) => values.extend([slot(&t.id), t.power, flag(t.following)]),
        None => values.extend([-1.0, 0.0, 0.0]),
    }
    for c in &d.catches {
        values.extend([slot(&c.id), c.time]);
    }
    values
}

/// The script's `gridVector`.
pub fn grid_vector(race: &RaceManager<'_>) -> Vec<f64> {
    let mut values = Vec::new();
    for g in race.grid() {
        values.extend(g.position);
        values.extend(g.forward);
        values.extend(g.rotation);
        values.extend([g.track.u, g.track.lateral_offset, g.progress]);
    }
    if let Some(r) = race.overtake_rules() {
        values.extend([r.time_limit, r.required, r.start_spacing, r.race_spacing, r.ai_mod]);
    }
    if let Some(r) = race.drafting_rules() {
        values.extend([r.time_limit, r.ai_power]);
    }
    values
}

fn control_values(c: &CarControl) -> [f64; 7] {
    [
        c.throttle,
        c.brake,
        c.steer,
        flag(c.handbrake),
        flag(c.boost),
        c.power_multiplier,
        c.drive_direction,
    ]
}

/// A synthetic car of the scenarios.
pub struct SyntheticCar {
    pub u: f64,
    pub lat: f64,
    pub speed: f64,
    pub reverse: f64,
    pub pace: f64,
}

const SNAPS: [f64; 6] = [0.0, 0.3, 0.65, 0.5, 0.25, 0.75];
const SPEEDS: [f64; 4] = [1.0, 5.0, 0.0, 1.0000001];
const IMPULSES: [f64; 8] = [50.0, 50.000001, 49.99, 120.0, 0.0, f64::NAN, 300.0, 75.0];

/// The script's `Chase`: DRAFTING's synthetic driving.
#[derive(Clone, Debug, Default)]
pub struct Chase {
    pub player: usize,
    pub target: usize,
    pub left: f64,
    pub gap: f64,
    pub lat: f64,
    pub contact_left: f64,
    pub contact_with: usize,
}

/// The script's `chaseFrame`: maybe start or drift a chase and a contact burst; the contacts to report this frame.
fn chase_frame(
    chase: &mut Chase,
    race: &RaceManager<'_>,
    ids: &[String],
    next: &mut Random,
) -> Vec<(String, String, f64)> {
    let (a, b, c, d, e) = (next.next(), next.next(), next.next(), next.next(), next.next());
    let rivals: Vec<usize> = (0..ids.len())
        .filter(|&i| i != chase.player && !race.is_eliminated(&ids[i]))
        .collect();
    let index = |x: f64, len: usize| (x * len as f64).floor() as usize;
    if chase.left > 0.0 {
        chase.left -= 1.0;
        chase.gap += (b - 0.5) * 0.4;
        chase.lat += (c - 0.5) * 0.1;
        if race.is_eliminated(&ids[chase.target]) {
            chase.left = 0.0;
        }
    } else if a < 0.05 && !rivals.is_empty() {
        chase.target = rivals[index(b, rivals.len())];
        chase.gap = 3.0 + c * 20.0;
        chase.lat = (a * 20.0 - 0.5) * 3.4;
        chase.left = 120.0 + (c * 400.0).floor();
    }
    let mut contacts = Vec::new();
    if chase.contact_left > 0.0 {
        chase.contact_left -= 1.0;
        if d < 0.8 {
            let impulse = IMPULSES[index(e, IMPULSES.len())];
            let (first, second) = (ids[chase.player].clone(), ids[chase.contact_with].clone());
            contacts.push(if e < 0.5 {
                (first, second, impulse)
            } else {
                (second, first, impulse)
            });
        }
    } else if d < 0.04 && !rivals.is_empty() {
        chase.contact_left = 1.0 + (e * 40.0).floor();
        chase.contact_with = if chase.left > 0.0 && e < 0.5 {
            chase.target
        } else {
            rivals[index(e, rivals.len())]
        };
    }
    if d > 0.99 {
        let first = index(e, ids.len());
        let second = if e < 0.3 {
            "nobody".to_owned()
        } else {
            ids[(first + 1) % ids.len()].clone()
        };
        contacts.push((ids[first].clone(), second, 500.0));
    }
    contacts
}

/// The script's `scenarioFrame`, call for call; `start` is the options' start progress, `chase` DRAFTING's driving.
pub fn scenario_frame(
    race: &mut RaceManager<'_>,
    ids: &[String],
    cars: &mut [SyntheticCar],
    next: &mut Random,
    start: f64,
    mut chase: Option<&mut Chase>,
) -> Vec<f64> {
    let line_length = race.line().length;
    let r = next.next();
    let dt = if r < 0.005 {
        f64::NAN
    } else if r < 0.01 {
        -1.0 / 60.0
    } else if r < 0.02 {
        0.0
    } else if r < 0.04 {
        0.5
    } else if r < 0.05 {
        0.225
    } else if r < 0.055 {
        0.45
    } else if r < 0.3 {
        1.0 / 30.0
    } else {
        1.0 / 60.0
    };
    let contacts = match chase.as_deref_mut() {
        Some(chase) => chase_frame(chase, race, ids, next),
        None => Vec::new(),
    };
    let moving = race.can_move();
    let step = if dt.is_finite() {
        fr3_physics::js::js_max(0.0, dt)
    } else {
        0.0
    };
    let mut observations: Vec<RaceObservation<'_>> = Vec::new();
    for i in 0..cars.len() {
        let (a, b, c, d, e, f) = (
            next.next(),
            next.next(),
            next.next(),
            next.next(),
            next.next(),
            next.next(),
        );
        let car = &mut cars[i];
        car.speed = if moving {
            fr3_physics::js::js_min(
                car.pace * 1.3,
                fr3_physics::js::js_max(0.0, car.speed + (car.pace - car.speed) * 0.05 + (a - 0.5) * 3.0),
            )
        } else {
            0.0
        };
        if car.reverse > 0.0 {
            car.reverse -= 1.0;
        } else if b < 0.002 {
            car.reverse = 30.0 + (c * 90.0).floor();
        }
        if moving {
            let direction = if car.reverse > 0.0 { -1.0 } else { 1.0 };
            car.u = wrap_track_progress(car.u + direction * car.speed * step / line_length);
            if b > 0.9985 {
                car.u = wrap_track_progress(car.u + (c - 0.5) * 0.1);
            }
            if f < 0.004 {
                car.u = wrap_track_progress(start + SNAPS[(f * 1500.0).floor() as usize]);
            }
        }
        car.lat = fr3_physics::js::js_max(-14.0, fr3_physics::js::js_min(14.0, car.lat + (d - 0.5) * 0.8));
        if e < 0.01 {
            let sample = sample_racing_line(race.line(), car.u, 0.0, true);
            car.lat = fr3_physics::js::js_max(
                -sample.half_width,
                fr3_physics::js::js_min(sample.half_width, sample.offset),
            ) + if e < 0.005 { 2.5 } else { -2.5 };
        }
        // DRAFTING: the chasing player sits behind its target (where the target is now).
        if let Some(chase) = chase.as_deref()
            && chase.left > 0.0
            && i == chase.player
        {
            let (target_u, target_lat) = (cars[chase.target].u, cars[chase.target].lat);
            let car = &mut cars[i];
            car.u = wrap_track_progress(target_u - chase.gap / line_length);
            car.lat = target_lat + chase.lat;
        }
        let car = &cars[i];
        if c < 0.01 {
            continue;
        }
        let forward = sample_racing_line(race.line(), car.u, 0.0, false).forward;
        let sign = if car.reverse > 0.0 && d < 0.8 { -1.0 } else { 1.0 };
        let skew = (e - 0.5) * 6.0;
        let speed = if d < 0.003 {
            f64::NAN
        } else if d < 0.01 {
            SPEEDS[(d * 1000.0).floor() as usize % SPEEDS.len()]
        } else {
            car.speed
        };
        observations.push(RaceObservation {
            id: &ids[i],
            forward: [
                forward[0] * sign + skew * forward[2],
                forward[1],
                forward[2] * sign - skew * forward[0],
            ],
            speed,
            track: TrackProgressSample {
                u: if c > 0.996 { f64::NAN } else { car.u },
                lateral_offset: if d > 0.997 { f64::NAN } else { car.lat },
            },
        });
    }
    if next.next() < 0.02 && !observations.is_empty() {
        let first = observations[0];
        observations.push(RaceObservation {
            track: TrackProgressSample {
                u: wrap_track_progress(first.track.u + 0.01),
                lateral_offset: first.track.lateral_offset,
            },
            ..first
        });
    }
    let mut values = Vec::new();
    if next.next() < 0.08 {
        let target = (next.next() * (ids.len() as f64 + 1.0)).floor() as usize;
        let ok = race.try_boost(ids.get(target).map_or("nobody", String::as_str));
        values.extend([target as f64, flag(ok)]);
    }
    let player = CarControl {
        throttle: next.next(),
        brake: next.next(),
        steer: next.next() * 2.0 - 1.0,
        handbrake: next.next() < 0.5,
        boost: true,
        power_multiplier: 1.0,
        drive_direction: 1.0,
    };
    let ai = CarControl {
        throttle: next.next(),
        brake: next.next(),
        steer: next.next() * 2.0 - 1.0,
        handbrake: next.next() < 0.5,
        boost: false,
        power_multiplier: 1.2,
        drive_direction: if next.next() < 0.3 { -1.0 } else { 1.0 },
    };
    for (a, b, impulse) in &contacts {
        race.report_contact(a, b, *impulse);
    }
    race.update(dt, &observations);
    for recycle in race.take_recycles() {
        let slot = ids.iter().position(|id| *id == recycle.id).unwrap();
        let car = &mut cars[slot];
        car.u = recycle.u;
        car.speed = recycle.speed;
        car.reverse = 0.0;
        values.extend([slot as f64, recycle.u, recycle.progress]);
        values.extend(recycle.position);
        values.extend(recycle.forward);
        values.extend([recycle.yaw, recycle.speed]);
    }
    let replenished = race.replenished();
    values.push((replenished.len() * 2) as f64);
    for &slot in replenished {
        values.extend([slot as f64, race.boost_charges_per_lap()]);
    }
    values.extend(control_values(&race.finish_control(player, ai)));
    values.extend(status_vector(race, ids));
    values
}

/// The script's pure-pursuit driver.
pub fn pursuit(line: &RacingLine, segment: f64, car: &Vehicle, lane: f64) -> (f64, f64, f64) {
    let s = &car.state;
    let points = &line.points;
    let count = points.len() as f64;
    let spacing = line.length / count;
    let speed = s.speed_mps;
    let at = |i: f64| &points[(i % count) as usize];
    let target = at(segment + ((12.0 + speed * 0.7) / spacing).floor() + 1.0);
    let here = at(segment);
    let corner = at(segment + ((30.0 + speed * 1.6) / spacing).floor() + 1.0);
    let or_one = |x: f64| if x == 0.0 || x.is_nan() { 1.0 } else { x };
    let lateral_length = or_one(hypot([target.lateral[0], target.lateral[2]]));
    let tx = target.position[0] + target.lateral[0] / lateral_length * lane - s.position[0];
    let tz = target.position[2] + target.lateral[2] / lateral_length * lane - s.position[2];
    let mut error = atan2(tx, tz) - atan2(s.forward[0], s.forward[2]);
    while error > std::f64::consts::PI {
        error -= 2.0 * std::f64::consts::PI;
    }
    while error < -std::f64::consts::PI {
        error += 2.0 * std::f64::consts::PI;
    }
    let norm = or_one(hypot([here.forward[0], here.forward[2]]) * hypot([corner.forward[0], corner.forward[2]]));
    let dot = fr3_physics::js::js_max(
        0.0,
        (here.forward[0] * corner.forward[0] + here.forward[2] * corner.forward[2]) / norm,
    );
    let dot2 = dot * dot;
    let target_speed = 14.0 + 62.0 * dot2 * dot2;
    (
        if speed < target_speed { 1.0 } else { 0.2 },
        if speed > target_speed + 6.0 { 1.0 } else { 0.0 },
        fr3_physics::js::js_max(-1.0, fr3_physics::js::js_min(1.0, 1.8 * error)),
    )
}

fn to_control((throttle, brake, steer): (f64, f64, f64)) -> CarControl {
    CarControl {
        throttle,
        brake,
        steer,
        handbrake: false,
        boost: false,
        power_multiplier: 1.0,
        drive_direction: 1.0,
    }
}

/// One real race, as the script's `runRace` runs it, frame by frame; `on_frame` sees each frame's values.
pub struct RaceRun<'a> {
    pub race: RaceManager<'a>,
    pub cars: Vec<Vehicle>,
    pub ids: Vec<String>,
    pub frames: usize,
}

pub const RACE_DT: f64 = 1.0 / 60.0;

pub fn run_race<'a>(
    spatial: &'a TrackSpatial,
    cars: Vec<Vehicle>,
    options: RaceOptions<'a>,
    mut on_frame: impl FnMut(usize, &RaceRun<'a>, &[f64]),
) -> RaceRun<'a> {
    let mode = options.mode;
    let race = RaceManager::new(options).expect("a valid race");
    let ids: Vec<String> = race.grid().iter().map(|g| g.id.clone()).collect();
    let mut run = RaceRun {
        race,
        cars,
        ids,
        frames: 0,
    };
    for (car, slot) in run.cars.iter_mut().zip(run.race.grid()) {
        hold_on_grid(car, spatial, slot.position, slot.forward);
    }
    let lanes: Vec<f64> = (0..run.ids.len()).map(|i| ((i % 3) as f64 - 1.0) * 1.5).collect();
    let mut stuck = vec![0.0; run.ids.len()];
    let progress_of = |car: &Vehicle| spatial.query_progress(car.state.position[0], car.state.position[2], None);
    let mut progress: Vec<TrackProgress> = run.cars.iter().map(progress_of).collect();
    for frame in 0..60 * 600 {
        let mut values = Vec::new();
        for i in 0..run.cars.len() {
            if i > 0 && run.race.is_eliminated(&run.ids[i]) {
                continue;
            }
            let car = &mut run.cars[i];
            if !run.race.can_move() {
                let input = DrivingInput {
                    throttle: if i == 0 { 0.8 } else { 0.45 },
                    brake: 1.0,
                    handbrake: true,
                    ..DrivingInput::default()
                };
                car.step(spatial, RACE_DT, &input);
                let slot = &run.race.grid()[i];
                hold_on_grid(car, spatial, slot.position, slot.forward);
                continue;
            }
            let segment = progress[i].segment_index;
            let line = run.race.line();
            let mut control = to_control(pursuit(line, segment, car, lanes[i]));
            if i == 0 {
                let (throttle, brake, steer) = pursuit(line, segment, car, 0.0);
                control = run
                    .race
                    .finish_control(control, to_control((throttle * 0.6, brake, steer)));
            }
            stuck[i] = if car.state.speed_mps < 1.5 {
                stuck[i] + RACE_DT
            } else {
                0.0
            };
            if stuck[i] > 3.0 {
                car.reset_to_track(spatial);
                stuck[i] = 0.0;
            }
            let input = DrivingInput {
                throttle: control.throttle,
                brake: control.brake,
                steer: control.steer,
                handbrake: control.handbrake,
                is_analog_steer: true,
                ..DrivingInput::default()
            };
            car.step(spatial, RACE_DT, &input);
            if matches!(mode, RaceMode::RacingBoost | RaceMode::Raceline) && (frame + i * 37) % 240 == 0 {
                let ok = run.race.try_boost(&run.ids[i]);
                values.extend([i as f64, flag(ok)]);
            }
        }
        progress = run.cars.iter().map(progress_of).collect();
        let observations: Vec<RaceObservation<'_>> = run
            .cars
            .iter()
            .enumerate()
            .filter(|&(i, _)| i == 0 || !run.race.is_eliminated(&run.ids[i]))
            .map(|(i, car)| RaceObservation {
                id: &run.ids[i],
                forward: car.state.forward,
                speed: car.state.speed_mps,
                track: TrackProgressSample {
                    u: progress[i].interpolant,
                    lateral_offset: line_lateral_offset(run.race.line(), &progress[i]),
                },
            })
            .collect();
        // The observations borrow the ids; copy them out so the race can be updated mutably.
        let observations: Vec<(String, [f64; 3], f64, TrackProgressSample)> = observations
            .into_iter()
            .map(|o| (o.id.to_owned(), o.forward, o.speed, o.track))
            .collect();
        let observations: Vec<RaceObservation<'_>> = observations
            .iter()
            .map(|(id, forward, speed, track)| RaceObservation {
                id,
                forward: *forward,
                speed: *speed,
                track: *track,
            })
            .collect();
        run.race.update(RACE_DT, &observations);
        for recycle in run.race.take_recycles() {
            let i = run.ids.iter().position(|id| *id == recycle.id).unwrap();
            let [x, y, z] = recycle.position;
            run.cars[i].place_rolling(spatial, [x, y + 0.05, z], recycle.yaw, recycle.speed);
            values.extend([i as f64, recycle.u, recycle.progress]);
            values.extend(recycle.position);
            values.extend([recycle.yaw, recycle.speed]);
        }
        values.extend(status_vector(&run.race, &run.ids));
        for car in &run.cars {
            values.extend(car.state.position);
            values.push(car.state.speed_mps);
        }
        run.frames = frame + 1;
        on_frame(frame, &run, &values);
        if run.race.phase() == RacePhase::Finished && run.race.phase_elapsed() >= 2.0 {
            break;
        }
    }
    run
}

/// `holdOnGrid`: the slot's pose, 5 cm up.
fn hold_on_grid(car: &mut Vehicle, spatial: &TrackSpatial, position: [f64; 3], forward: [f64; 3]) {
    car.set_pose(
        spatial,
        [position[0], position[1] + 0.05, position[2]],
        atan2(forward[0], forward[2]),
    );
}

/// The cars `raceSweep`'s lineup races, each where `new VehiclePhysics` puts a car with no position.
pub fn lineup_cars(game: &Path, spatial: &TrackSpatial, ids: &[&str]) -> Vec<Vehicle> {
    lineup_cars_with(game, spatial, ids, |_| VehicleOptions::default())
}

/// [`lineup_cars`] with each car's options, by its index in `ids`.
pub fn lineup_cars_with(
    game: &Path,
    spatial: &TrackSpatial,
    ids: &[&str],
    options: impl Fn(usize) -> VehicleOptions,
) -> Vec<Vehicle> {
    let vfs = DirVfs::open(game).unwrap();
    let vehicles = load_vehicle_databases(|path: &str| {
        fr3_vfs::Vfs::read_unpacked(&vfs, path).map(|bytes| decode_database_text(&bytes))
    })
    .unwrap();
    let start = spatial.start_progress();
    ids.iter()
        .enumerate()
        .map(|(i, id)| {
            let config = resolve_car_config(&vehicles, id).unwrap();
            let mut car = Vehicle::new(&config, options(i), spatial, start.point, 0.0).unwrap();
            car.reset_to(spatial, start.point, start.forward);
            car
        })
        .collect()
}

/// The totals of a replay.
#[derive(Default)]
pub struct Report {
    pub errors: usize,
    pub scenarios: usize,
    pub frames: usize,
    pub finished: usize,
    pub races: usize,
    pub race_frames: usize,
    pub mismatches: Vec<String>,
}

fn compare_frames(report: &mut Report, label: &str, line: &Value, frame: usize, values: &[f64], diverged: &mut bool) {
    if *diverged {
        return;
    }
    let wanted = line["digests"].as_array().unwrap();
    let Some(want) = wanted.get(frame).and_then(Value::as_str) else {
        report
            .mismatches
            .push(format!("{label}: Rust ran past the script's {} frames", wanted.len()));
        *diverged = true;
        return;
    };
    if format!("{:08x}", digest(values)) == want {
        return;
    }
    *diverged = true;
    let dump = line["dumps"]
        .as_array()
        .unwrap()
        .iter()
        .find(|d| d[0].as_u64() == Some(frame as u64));
    let detail = dump.map_or_else(
        || "no dump at that frame".to_owned(),
        |d| first_difference(values, &numbers(&d[1])).unwrap_or_default(),
    );
    report
        .mismatches
        .push(format!("{label}: frame {frame} diverged ({detail})"));
}

fn line_for<'c>(cache: &'c mut Vec<(String, RacingLine)>, vfs: &DirVfs, id: &str) -> &'c RacingLine {
    if let Some(i) = cache.iter().position(|(loaded, _)| loaded == id) {
        return &cache[i].1;
    }
    let line = parse_racing_line(&read_text(vfs, &format!("DATA/ASCII/TRACKS/{id}.DAT"))).unwrap();
    cache.clear();
    cache.push((id.to_owned(), line));
    &cache[0].1
}

pub fn replay(game: &Path, oracle: &Path) -> Report {
    let vfs = DirVfs::open(game).unwrap();
    let tables: TrackTables = load_tables(&vfs);
    let mut report = Report::default();
    let mut lines = Vec::new();
    for text in std::io::BufReader::new(std::fs::File::open(oracle).unwrap()).lines() {
        let line: Value = serde_json::from_str(&text.unwrap()).unwrap();
        let track = line["track"].as_str().unwrap().to_owned();
        let racing_line = line_for(&mut lines, &vfs, &track).clone();
        match line["kind"].as_str().unwrap() {
            "error" => {
                report.errors += 1;
                let mut options_line = racing_line;
                if let Some(changed) = line["line"].as_array() {
                    options_line.points.truncate(changed[0].as_u64().unwrap() as usize);
                    options_line.length = number(&changed[1]);
                }
                let options = decode_options(&line["options"], options_line);
                let got = RaceManager::new(options).err().map(|error| error.0);
                let wanted = line["error"].as_str();
                if got != wanted {
                    report.mismatches.push(format!(
                        "{track}: setup {} gave {got:?} (ts {wanted:?})",
                        line["options"]
                    ));
                }
            }
            "rules" => {
                report.scenarios += 1;
                let label = format!("{track} scenario {}", line["seed"]);
                let mut options = decode_options(&line["options"], racing_line);
                if line["options"]["ground"] == 1 {
                    options.ground = Some(Box::new(synthetic_ground));
                }
                let mut next = Random::new(line["seed"].as_u64().unwrap() as u32);
                // `scenarioOptions` drew from the generator; draw the same values again.
                redraw_options(&line["options"], &mut next);
                let mut race = match RaceManager::new(options) {
                    Ok(race) => race,
                    Err(error) => {
                        report.mismatches.push(format!("{label}: rejected ({error})"));
                        continue;
                    }
                };
                if let Some(diff) = first_difference(&grid_vector(&race), &numbers(&line["grid"])) {
                    report.mismatches.push(format!("{label}: grid {diff}"));
                    continue;
                }
                let ids: Vec<String> = race.grid().iter().map(|g| g.id.clone()).collect();
                let lap_seconds = 20.0 + 10.0 * next.next();
                let length = race.line().length;
                let mut cars: Vec<SyntheticCar> = race
                    .grid()
                    .iter()
                    .enumerate()
                    .map(|(i, g)| SyntheticCar {
                        u: g.track.u,
                        lat: g.track.lateral_offset,
                        speed: 0.0,
                        reverse: 0.0,
                        pace: length / lap_seconds
                            * if line["options"]["entrants"][i][2] == 1 {
                                1.08
                            } else {
                                0.9 + 0.2 * next.next()
                            },
                    })
                    .collect();
                let mut diverged = false;
                let mut frame = 0;
                let start = optional(&line["options"]["startU"]).unwrap_or(0.0);
                let mut chase = (race.mode() == RaceMode::Drafting).then(|| Chase {
                    player: line["options"]["entrants"]
                        .as_array()
                        .unwrap()
                        .iter()
                        .position(|e| e[2] == 1)
                        .unwrap(),
                    ..Chase::default()
                });
                loop {
                    let values = scenario_frame(&mut race, &ids, &mut cars, &mut next, start, chase.as_mut());
                    compare_frames(&mut report, &label, &line, frame, &values, &mut diverged);
                    frame += 1;
                    if diverged || frame >= 9000 || (race.phase() == RacePhase::Finished && race.phase_elapsed() > 1.0)
                    {
                        break;
                    }
                }
                report.frames += frame;
                report.finished += usize::from(race.phase() == RacePhase::Finished);
                let wanted_frames = line["digests"].as_array().unwrap().len();
                if !diverged && frame != wanted_frames {
                    report
                        .mismatches
                        .push(format!("{label}: {frame} frames (ts {wanted_frames})"));
                }
            }
            "race" => {
                report.races += 1;
                let (spatial, _) = load_track(&vfs, &tables, &track);
                let label = format!("{track} race {}", line["options"]["mode"]);
                let mut options = decode_options(&line["options"], racing_line);
                options.ground = Some(Box::new(|x, z| track_ground(&spatial, x, z)));
                let car_ids: Vec<&str> = line["options"]["entrants"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .map(|e| e[1].as_str().unwrap())
                    .collect();
                let cars = lineup_cars(game, &spatial, &car_ids);
                let mut diverged = false;
                let mut grid_checked = false;
                let run = run_race(&spatial, cars, options, |frame, run, values| {
                    if !grid_checked {
                        grid_checked = true;
                        if let Some(diff) = first_difference(&grid_vector(&run.race), &numbers(&line["grid"])) {
                            report.mismatches.push(format!("{label}: grid {diff}"));
                            diverged = true;
                        }
                    }
                    compare_frames(&mut report, &label, &line, frame, values, &mut diverged);
                });
                report.race_frames += run.frames;
                let wanted_frames = line["digests"].as_array().unwrap().len();
                if !diverged && run.frames != wanted_frames {
                    report
                        .mismatches
                        .push(format!("{label}: {} frames (ts {wanted_frames})", run.frames));
                }
            }
            kind => panic!("unknown line kind {kind}"),
        }
    }
    report
}

/// Draws what the script's `scenarioOptions` drew for `options`, so the generator continues where the script's did.
fn redraw_options(options: &Value, next: &mut Random) {
    let mode = options["mode"].as_str().unwrap();
    let fixed = matches!(mode, "ELIMINATION" | "RACELINE" | "OVERTAKE" | "DRAFTING");
    let count = options["entrants"].as_array().unwrap().len();
    if !fixed {
        next.next();
    }
    next.next(); // player
    if !matches!(mode, "ELIMINATION" | "OVERTAKE") {
        next.next(); // laps
    }
    for _ in 0..count {
        if next.next() >= 0.3 {
            next.next(); // top speed
        }
    }
    for _ in 0..8 {
        next.next(); // checkpoints, intro, countdown, start, charges, duration, ground, rule
    }
    if mode == "OVERTAKE" {
        for _ in 0..4 {
            next.next();
        }
    }
    if mode == "DRAFTING" {
        next.next(); // time limit
        next.next(); // power
    }
}
