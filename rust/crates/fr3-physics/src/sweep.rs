//! A whole AI race: `runSweepTrack` from `engine/src/game/raceSweep.ts`, the headless race the TypeScript engine's
//! race sweep runs through the same race-step functions as the browser build.
//!
//! Six (or any number of) [`Vehicle`] cars start on [`RaceManager`]'s grid, are held there through the intro and the
//! 3-2-1 countdown, then each is driven by its own [`AiDriver`], with the car-to-car collisions resolved after every
//! frame and the AI's flip and stall recovery, until the time runs out or the race finishes. The first car stands in
//! for the player (RaceManager needs one, and catch-up measures every gap against it); it is AI-driven like the rest.
//! Besides the TypeScript sweep's measurements (distance, spin-outs and what preceded them, wrong-way and reversing
//! time, flip resets, NaN), [`SweepOptions::laps`] races to the finish, where TypeScript's sweep runs 99 laps.

use fr3_formats::databases::{AiFields, RacingLine, ResolvedCarConfig};

use crate::ai::{AiCarLimits, AiDifficulty, AiDriver, AiDriverOptions};
use crate::js::{js_max, js_min};
use crate::jsmath::{acos, atan2, hypot};
use crate::race::{
    OVERTAKE_LAPS, OvertakeResult, OvertakeRules, RaceEntrant, RaceManager, RaceMode, RaceObservation, RaceOptions,
    RacePhase, ai_power_multiplier, js_round,
};
use crate::race_step::{
    AI_GRID_HOLD_THROTTLE, RaceStepRacer, ai_control_to_driving_input, apply_overtake_recycle, drive_ai_racer,
    grid_hold_input, hold_on_grid, observe, overtake_top_speed, resolve_racer_collisions,
    resolve_track_difficulty_scales, sample_racers, update_ai_recovery,
};
use crate::setup::VehicleOptions;
use crate::sim::{Vehicle, VehicleError};
use crate::track::Track;
use crate::track_spatial::{TrackSpatial, track_progress_delta};

/// `SWEEP_LINEUP`.
pub const SWEEP_LINEUP: [&str; 6] = ["SHELBY_GR1", "FORD_GT", "MODEL_T", "RS200", "F150", "CHAMP_CAR"];
pub const SWEEP_SECONDS: f64 = 45.0;
pub const SWEEP_DT: f64 = 1.0 / 60.0;
/// A spin-out: heading more than 60° off the velocity at more than 5 m/s while the AI drives forward; it ends back
/// within 30° or below 2 m/s.
pub const SPIN_ANGLE_RAD: f64 = 60.0 * std::f64::consts::PI / 180.0;
pub const SPIN_SPEED_MPS: f64 = 5.0;
pub const SPIN_END_ANGLE_RAD: f64 = 30.0 * std::f64::consts::PI / 180.0;
pub const SPIN_END_SPEED_MPS: f64 = 2.0;
/// An impact above this counts as contact when it came at most `CONTACT_WINDOW_SECONDS` before a spin-out.
pub const CONTACT_IMPULSE: f64 = 50.0;
pub const CONTACT_WINDOW_SECONDS: f64 = 1.5;
/// `COUNTDOWN_RACE_START_TIME / 3` (hudModel.ts: `3 * 0.9 + 0.2`).
pub const SWEEP_COUNTDOWN_STEP: f64 = (3.0 * 0.9 + 0.2) / 3.0;

/// What a spin-out followed (`SweepContact`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SweepContact {
    Car,
    Wall,
    Both,
}

/// `SweepSpinOut`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SweepSpinOut {
    /// Race seconds after GO, rounded to 3 places.
    pub time: f64,
    pub contact: Option<SweepContact>,
}

/// `spinOutContact`.
pub fn spin_out_contact(time: f64, last_car_contact: f64, last_wall_contact: f64) -> Option<SweepContact> {
    let car = time - last_car_contact <= CONTACT_WINDOW_SECONDS;
    let wall = time - last_wall_contact <= CONTACT_WINDOW_SECONDS;
    match (car, wall) {
        (true, true) => Some(SweepContact::Both),
        (true, false) => Some(SweepContact::Car),
        (false, true) => Some(SweepContact::Wall),
        (false, false) => None,
    }
}

/// `SweepCarResult`.
#[derive(Clone, Debug, PartialEq)]
pub struct SweepCarResult {
    pub car: String,
    /// Metres along the racing line from the grid, net of backwards travel, rounded to 1 place.
    pub distance: f64,
    pub spin_outs: Vec<SweepSpinOut>,
    pub wrong_way_seconds: f64,
    pub reversing_seconds: f64,
    pub flip_resets: u32,
    pub nan: bool,
}

/// `SweepOvertakeResult`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SweepOvertakeResult {
    pub time_limit: f64,
    pub required: f64,
    pub overtakes: u32,
    pub reached: bool,
    pub time_left: f64,
    pub recycles: u32,
}

/// `SweepTrackResult`, plus how the race ended.
#[derive(Clone, Debug, PartialEq)]
pub struct SweepResult {
    pub cars: Vec<SweepCarResult>,
    pub overtake: Option<SweepOvertakeResult>,
    pub frames: usize,
}

/// `SweepOptions`, with what the TypeScript sweep reads from its tables passed in.
#[derive(Clone, Debug)]
pub struct SweepOptions {
    /// Seconds of racing after GO (OVERTAKE stops at its time limit at the latest).
    pub seconds: f64,
    /// RACING, RACING_BOOST, RACELINE or OVERTAKE (ELIMINATION's cuts would take cars out, which the sweep does not
    /// model).
    pub mode: RaceMode,
    /// The race's laps (TypeScript's sweep: 99, so the race never finishes); OVERTAKE always runs `OVERTAKE_LAPS`.
    pub laps: f64,
    /// The `GAMEDATA.DAT` difficulty level's values.
    pub difficulty: AiFields,
    /// The track's TRACKS.DAT difficulty offsets for that level.
    pub track_offsets: Option<[f64; 3]>,
    /// OVERTAKE's rules (`overtakeRules(tables.overtake, track, the first car's group, level)`).
    pub overtake: Option<OvertakeRules>,
}

/// One racer of the sweep, as the frame callback sees it.
pub struct SweepRacer<'l> {
    pub step: RaceStepRacer,
    pub ai: AiDriver<'l>,
    pub car: String,
    last_u: f64,
    distance: f64,
    spin_outs: Vec<SweepSpinOut>,
    spinning: bool,
    last_car_contact: f64,
    last_wall_contact: f64,
    wrong_way_seconds: f64,
    reversing_seconds: f64,
    flip_resets: u32,
    nan: bool,
}

/// The state after each frame, for a caller that watches the race (the oracle digests it).
pub struct SweepFrame<'f, 'l, 'g> {
    pub frame: usize,
    pub race: &'f RaceManager<'g>,
    pub racers: &'f [SweepRacer<'l>],
    /// Each car's largest car-to-car impulse this frame.
    pub car_impulse: &'f [f64],
}

/// `horizontalAngle`: the angle between two vectors in the ground plane, in [0, π], 0 when either has no horizontal
/// length.
fn horizontal_angle(a: [f64; 3], b: [f64; 3]) -> f64 {
    let la = hypot([a[0], a[2]]);
    let lb = hypot([b[0], b[2]]);
    if !(la > 1e-9 && lb > 1e-9) {
        return 0.0;
    }
    acos(js_max(-1.0, js_min(1.0, (a[0] * b[0] + a[2] * b[2]) / (la * lb))))
}

/// `round(value, digits)`: `Math.round(value * 10 ** digits) / 10 ** digits`.
fn round(value: f64, scale: f64) -> f64 {
    js_round(value * scale) / scale
}

/// `track_ground`: the race's ground sample, as `runSweepTrack` builds it.
pub fn sweep_ground(spatial: &TrackSpatial, x: f64, z: f64) -> Option<f64> {
    let p = spatial.query_progress(x, z, None);
    let h = spatial.ground(x, p.point[1] + 4.0, z);
    Some(if h.hit { h.height } else { p.point[1] })
}

/// `runSweepTrack(track, tables, options)`: race `lineup` from the grid on one track at a fixed 60 Hz step, calling
/// `on_frame` after every frame, and return the result with the race as it ended. `limits` holds each car's
/// `measureAiCarLimits` (see [`crate::ai::measure_ai_car_limits`]).
pub fn run_sweep_track<'s, 'l>(
    spatial: &'s TrackSpatial,
    line: &'l RacingLine,
    lineup: &[ResolvedCarConfig<'_>],
    limits: &[Option<AiCarLimits>],
    options: &SweepOptions,
    mut on_frame: impl FnMut(&SweepFrame<'_, 'l, 's>),
) -> Result<(SweepResult, RaceManager<'s>), SweepError> {
    let mode = options.mode;
    let overtake = if mode == RaceMode::Overtake {
        options.overtake
    } else {
        None
    };
    let race_seconds = match overtake {
        Some(rules) => js_min(options.seconds, rules.time_limit),
        None => options.seconds,
    };
    let entrants: Vec<RaceEntrant> = lineup
        .iter()
        .enumerate()
        .map(|(index, config)| RaceEntrant {
            id: format!("car-{index}"),
            car_id: config.car.id.clone(),
            is_player: index == 0,
            top_speed: if overtake.is_some() {
                overtake_top_speed(config)
            } else {
                None
            },
        })
        .collect();
    let laps = if overtake.is_some() {
        OVERTAKE_LAPS
    } else {
        options.laps
    };
    let mut race_options = RaceOptions::new(line.clone(), entrants, laps, mode);
    race_options.ground = Some(Box::new(move |x, z| sweep_ground(spatial, x, z)));
    race_options.start_u = Some(0.02);
    race_options.intro_seconds = Some(1.4);
    race_options.countdown_step_seconds = Some(SWEEP_COUNTDOWN_STEP);
    race_options.overtake = overtake;
    let mut race = RaceManager::new(race_options).map_err(SweepError::Race)?;

    let difficulty = AiDifficulty::from(&options.difficulty);
    let track_scales = resolve_track_difficulty_scales(options.track_offsets);
    let line_heights = spatial.line_heights();
    let power_multiplier = ai_power_multiplier(
        mode,
        options.difficulty.ai_raceline_power_boost.unwrap_or(f64::NAN),
        options.difficulty.ai_overtake_power_modifier.unwrap_or(f64::NAN),
    );
    let count = lineup.len();
    let mut racers: Vec<SweepRacer<'l>> = Vec::with_capacity(count);
    for (index, config) in lineup.iter().enumerate() {
        let slot = &race.grid()[index];
        let physics = Vehicle::new(
            config,
            VehicleOptions {
                automatic: Some(true),
                power_multiplier: Some(power_multiplier),
                ..VehicleOptions::default()
            },
            spatial,
            [slot.position[0], slot.position[1] + 0.05, slot.position[2]],
            atan2(slot.forward[0], slot.forward[2]),
        )
        .map_err(SweepError::Vehicle)?;
        let ai = AiDriver::new(
            line,
            AiDriverOptions {
                track_scales: Some(track_scales),
                mode: Some(mode),
                pack_slot: Some(if count > 1 {
                    (index as f64 / (count - 1) as f64) * 2.0 - 1.0
                } else {
                    0.0
                }),
                car_limits: limits.get(index).copied().flatten(),
                line_heights: Some(line_heights.clone()),
                power_multiplier: Some(power_multiplier),
                // The first car stands in for the player: the rivals block it with the track's OTMOD strength.
                overtake_block: overtake.as_ref().filter(|_| index != 0).map(|rules| rules.ai_mod),
                ..AiDriverOptions::new(difficulty)
            },
        )
        .map_err(SweepError::Race)?;
        racers.push(SweepRacer {
            step: RaceStepRacer::new(physics),
            ai,
            car: config.car.id.to_uppercase(),
            last_u: slot.track.u,
            distance: 0.0,
            spin_outs: Vec::new(),
            spinning: false,
            last_car_contact: f64::NEG_INFINITY,
            last_wall_contact: f64::NEG_INFINITY,
            wrong_way_seconds: 0.0,
            reversing_seconds: 0.0,
            flip_resets: 0,
            nan: false,
        });
    }

    let dt = SWEEP_DT;
    let mut forward = vec![false; count];
    let mut car_impulse = vec![0.0; count];
    let mut frame = 0usize;
    while race.elapsed_race_time() < race_seconds
        && race.phase() != RacePhase::Finished
        && (frame as f64) < (race_seconds + 30.0) / dt
    {
        let mobile = race.can_move();
        let standings = race.standings();
        let player_progress = standings
            .iter()
            .find(|s| s.entrant.is_player)
            .map_or(0.0, |s| s.progress);
        let samples = sample_racers(spatial, line, racers.iter().map(|r| &r.step));
        let phase = race.phase();
        let phase_elapsed = race.phase_elapsed();
        let mut observed = Vec::with_capacity(count);
        for i in 0..count {
            let r = &mut racers[i];
            if !mobile {
                forward[i] = false;
                r.step
                    .physics
                    .step(spatial, dt, &grid_hold_input(AI_GRID_HOLD_THROTTLE));
                let slot = &race.grid()[i];
                hold_on_grid(&mut r.step.physics, spatial, slot.position, slot.forward);
            } else {
                // `stepMobileSweepRacer`: recovery, then the AI's input, then the step.
                let mut resets = u32::from(update_ai_recovery(&mut r.step, spatial, dt, phase, phase_elapsed));
                let rollovers_before = r.step.physics.rollover_resets();
                let id = format!("car-{i}");
                let standing = standings.iter().find(|s| s.entrant.id == id);
                let gap = (standing.map_or(0.0, |s| s.progress) - player_progress) * line.length;
                let control = drive_ai_racer(
                    &mut r.ai,
                    &r.step,
                    dt,
                    &samples,
                    i,
                    if overtake.is_some() { None } else { Some(gap) },
                    Some(0),
                );
                forward[i] = control.drive_direction > 0.0;
                if control.drive_direction < 0.0 {
                    r.reversing_seconds += dt;
                }
                let state = &r.step.physics.state;
                let input = ai_control_to_driving_input(&control, state.gear, state.speed_mps);
                r.step.physics.step(spatial, dt, &input);
                resets += r.step.physics.rollover_resets() - rollovers_before;
                r.flip_resets += resets;
            }
            let after = &r.step.physics.state;
            observed.push((after.forward, after.speed_mps, observe(spatial, line, after.position)));
        }
        car_impulse.fill(0.0);
        if mobile {
            let mut bodies: Vec<&mut Vehicle> = racers.iter_mut().map(|r| &mut r.step.physics).collect();
            resolve_racer_collisions(&mut bodies, |a, b, impulse| {
                car_impulse[a] = js_max(car_impulse[a], impulse);
                car_impulse[b] = js_max(car_impulse[b], impulse);
            });
        }
        let ids: Vec<String> = (0..count).map(|i| format!("car-{i}")).collect();
        let observations: Vec<RaceObservation<'_>> = observed
            .iter()
            .enumerate()
            .map(|(i, &(forward, speed, track))| RaceObservation {
                id: &ids[i],
                forward,
                speed,
                track,
            })
            .collect();
        race.update(dt, &observations);
        // OVERTAKE: move each recycled rival's body where the race put it; the jump is not distance driven.
        for recycle in race.take_recycles() {
            let Some(r) = ids.iter().position(|id| *id == recycle.id).map(|i| &mut racers[i]) else {
                continue;
            };
            apply_overtake_recycle(&mut r.step, Some(&mut r.ai), spatial, &recycle);
            r.last_u = recycle.u;
            r.spinning = false;
        }
        on_frame(&SweepFrame {
            frame,
            race: &race,
            racers: &racers,
            car_impulse: &car_impulse,
        });
        if mobile {
            let time = race.elapsed_race_time();
            for (i, r) in racers.iter_mut().enumerate() {
                let state = &r.step.physics.state;
                let finite = |v: [f64; 3]| v.iter().all(|x| x.is_finite());
                if !finite(state.position) || !finite(state.linear_velocity) || !finite(state.angular_velocity) {
                    r.nan = true;
                }
                if state.last_impact_impulse > CONTACT_IMPULSE {
                    r.last_wall_contact = time;
                }
                if car_impulse[i] > CONTACT_IMPULSE {
                    r.last_car_contact = time;
                }
                let progress = spatial.query_progress(state.position[0], state.position[2], None);
                r.distance += track_progress_delta(r.last_u, progress.interpolant) * line.length;
                r.last_u = progress.interpolant;
                let v = state.linear_velocity;
                let speed = hypot([v[0], v[2]]);
                let slip = horizontal_angle(state.forward, v);
                if r.spinning {
                    if slip < SPIN_END_ANGLE_RAD || speed < SPIN_END_SPEED_MPS {
                        r.spinning = false;
                    }
                } else if forward[i] && speed > SPIN_SPEED_MPS && slip > SPIN_ANGLE_RAD {
                    r.spinning = true;
                    r.spin_outs.push(SweepSpinOut {
                        time: round(time, 1000.0),
                        contact: spin_out_contact(time, r.last_car_contact, r.last_wall_contact),
                    });
                }
                if forward[i] && horizontal_angle(state.forward, progress.forward) > std::f64::consts::PI / 2.0 {
                    r.wrong_way_seconds += dt;
                }
            }
        }
        frame += 1;
    }

    let overtake_result = race.overtake().map(|status| {
        let won = status.result == Some(OvertakeResult::Won);
        SweepOvertakeResult {
            time_limit: status.time_limit,
            required: status.required,
            overtakes: status.overtakes,
            reached: won,
            time_left: if won { round(status.time_left, 100.0) } else { 0.0 },
            recycles: status.recycles,
        }
    });
    let cars = racers
        .iter()
        .map(|r| SweepCarResult {
            car: r.car.clone(),
            distance: round(r.distance, 10.0),
            spin_outs: r.spin_outs.clone(),
            wrong_way_seconds: round(r.wrong_way_seconds, 100.0),
            reversing_seconds: round(r.reversing_seconds, 100.0),
            flip_resets: r.flip_resets,
            nan: r.nan,
        })
        .collect();
    Ok((
        SweepResult {
            cars,
            overtake: overtake_result,
            frames: frame,
        },
        race,
    ))
}

/// Why a sweep could not start.
#[derive(Clone, Debug, PartialEq)]
pub enum SweepError {
    Race(crate::race::RaceError),
    Vehicle(VehicleError),
}

impl std::fmt::Display for SweepError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            SweepError::Race(error) => write!(f, "{error}"),
            SweepError::Vehicle(error) => write!(f, "{error:?}"),
        }
    }
}

impl std::error::Error for SweepError {}
