//! The race rules: `RaceManager` from `engine/src/game/raceManager.ts`, with the racing-line sampling it reads
//! (`sampleRacingLine`, `validateCircuit` from `aiDriver.ts`).
//!
//! A [`RaceManager`] builds the start grid, runs the phases (intro, the 3-2-1 countdown, racing, finished), credits laps
//! through ordered checkpoints from each car's observed track progress, times laps and the finish to the fraction of a
//! step at which the line was crossed, keeps the standings, and plays the five modes the engine supports: RACING,
//! RACING_BOOST (boost charges per lap), ELIMINATION (the last two cars cut on each lap but the last), RACELINE (boost
//! energy charged on the racing line) and OVERTAKE (a clock, a pass count and passed rivals recycled ahead).
//!
//! Every number is computed as TypeScript computes it, in the same order, so the grid, the standings and every status
//! match the TypeScript engine bit for bit; `tests/race_oracle.rs` checks that on every installed track.

use fr3_formats::databases::RacingLine;

use crate::js::{clamp, js_max, js_min, lerp};
use crate::jsmath::{atan2, cos, hypot, sin};
use crate::track_spatial::{track_progress_delta, wrap_track_progress};

type Vec3 = [f64; 3];
type Quat = [f64; 4];

/// `RaceMode`: the RULES.DAT modes the engine plays.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum RaceMode {
    Racing,
    RacingBoost,
    Elimination,
    Raceline,
    Overtake,
}

impl RaceMode {
    pub const ALL: [RaceMode; 5] = [
        RaceMode::Racing,
        RaceMode::RacingBoost,
        RaceMode::Elimination,
        RaceMode::Raceline,
        RaceMode::Overtake,
    ];

    /// The RULES.DAT name.
    pub fn name(self) -> &'static str {
        match self {
            RaceMode::Racing => "RACING",
            RaceMode::RacingBoost => "RACING_BOOST",
            RaceMode::Elimination => "ELIMINATION",
            RaceMode::Raceline => "RACELINE",
            RaceMode::Overtake => "OVERTAKE",
        }
    }

    /// `isSupportedRaceMode`: the mode a RULES.DAT name plays, if the engine plays it.
    pub fn parse(name: &str) -> Option<RaceMode> {
        RaceMode::ALL.into_iter().find(|mode| mode.name() == name)
    }
}

/// ELIMINATION: the grid, the laps, and the cars cut on each lap but the last.
pub const ELIMINATION_CARS: usize = 6;
pub const ELIMINATION_LAPS: f64 = 3.0;
pub const ELIMINATED_PER_LAP: usize = 2;
/// RACELINE: the grid, the distance (m) from the line that counts as on it, the seconds on it that fill the bar, and
/// the speed (m/s) under which time on it charges nothing.
pub const RACELINE_CARS: usize = 6;
pub const RACELINE_TOLERANCE: f64 = 2.5;
pub const RACELINE_CHARGE_SECONDS: f64 = 8.0;
pub const RACELINE_MIN_SPEED: f64 = 5.0;
/// OVERTAKE: the field, the lap count a race is built with, and the recycling and spacing limits.
pub const OVERTAKE_CARS: usize = 6;
pub const OVERTAKE_LAPS: f64 = 1.0;
pub const OVERTAKE_RECYCLE_BEHIND: f64 = 40.0;
pub const OVERTAKE_MIN_SPACING: f64 = 8.0;
pub const OVERTAKE_MAX_GRID_SPREAD: f64 = 0.4;
pub const OVERTAKE_MAX_AHEAD: f64 = 0.45;
pub const OVERTAKE_RECYCLE_HEADWAY: f64 = 2.0;

const GO_SECONDS: f64 = 0.8;
const TAKEOVER_SECONDS: f64 = 0.6;

/// `aiPowerMultiplier`: the AI's engine power multiplier for a mode, from GAMEDATA.DAT's `AI_RACELINE_POWER_BOOST`
/// (RACELINE, as `1 + boost`) and `AI_OVERTAKE_POWER_MODIFIER` (OVERTAKE, as a multiplier); 1 elsewhere.
pub fn ai_power_multiplier(mode: RaceMode, raceline_power_boost: f64, overtake_power_modifier: f64) -> f64 {
    match mode {
        RaceMode::Overtake if overtake_power_modifier.is_finite() => js_max(0.0, overtake_power_modifier),
        RaceMode::Raceline if raceline_power_boost.is_finite() => js_max(0.0, 1.0 + raceline_power_boost),
        _ => 1.0,
    }
}

/// `overtakeCarGroup`: the tuning-table group for a car's `TIME_CAR_GROUP_TYPE` (`HIGH_PERFORMANCE` reads
/// `PERFORMANCE`).
pub fn overtake_car_group(time_car_group: Option<&str>) -> String {
    let group = time_car_group.unwrap_or("").trim().to_uppercase();
    if group == "HIGH_PERFORMANCE" {
        "PERFORMANCE".to_owned()
    } else {
        group
    }
}

/// `validateCircuit`: a circuit needs a positive length and at least three points.
pub fn validate_circuit(line: &RacingLine) -> Result<(), RaceError> {
    if !line.length.is_finite() || line.length <= 0.0 || line.points.len() < 3 {
        return Err(RaceError(
            "A circuit needs a positive length and at least three line points",
        ));
    }
    Ok(())
}

/// `sampleRacingLine`'s result.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LineSample {
    pub position: Vec3,
    pub forward: Vec3,
    /// The line's lateral axis (unnormalized), along which lateral offsets are measured.
    pub lateral: Vec3,
    pub offset: f64,
    pub half_width: f64,
    pub curvature_radius: f64,
}

/// `sampleRacingLine(line, u, lane, useAuthoredOffset)`: the closed, evenly sampled centreline at progress `u`
/// (Catmull-Rom), `lane` metres across it plus the authored offset when asked, kept within the road's half width.
/// `u` must be finite (TypeScript reads past the points otherwise).
pub fn sample_racing_line(line: &RacingLine, u: f64, lane: f64, use_authored_offset: bool) -> LineSample {
    let count = line.points.len();
    let count_f = count as f64;
    let index = wrap_track_progress(u) * count_f;
    let base = index.floor();
    let t = index - base;
    let at = |i: f64| &line.points[(i % count_f) as usize];
    let a = at(base);
    let b = at(base + 1.0);
    let previous = at(base + count_f - 1.0);
    let next = at(base + 2.0);
    let width = js_max(0.0, lerp(a.width, b.width, t) / 2.0);
    let offset = lerp(a.offset, b.offset, t);
    let lateral = clamp(lane + if use_authored_offset { offset } else { 0.0 }, -width, width);
    let lateral_x = lerp(a.lateral[0], b.lateral[0], t);
    let lateral_z = lerp(a.lateral[2], b.lateral[2], t);
    let lateral_length = or_one(hypot([lateral_x, lateral_z]));
    let mut position = [0.0; 3];
    let mut forward = [0.0; 3];
    for axis in 0..3 {
        let start = a.position[axis];
        let end = b.position[axis];
        let start_slope = (end - previous.position[axis]) / 2.0;
        let end_slope = (next.position[axis] - start) / 2.0;
        let curve = start
            + t * (start_slope
                + t * (3.0 * (end - start) - 2.0 * start_slope - end_slope
                    + t * (2.0 * (start - end) + start_slope + end_slope)));
        position[axis] = curve + lateral * lerp(a.lateral[axis], b.lateral[axis], t) / lateral_length;
        forward[axis] = lerp(a.forward[axis], b.forward[axis], t);
    }
    LineSample {
        position,
        forward,
        lateral: [lateral_x, lerp(a.lateral[1], b.lateral[1], t), lateral_z],
        offset,
        half_width: width,
        curvature_radius: lerp(a.curvature_radius, b.curvature_radius, t).abs(),
    }
}

/// `x || 1` for a number: 1 for 0 and NaN.
#[inline]
fn or_one(x: f64) -> f64 {
    if x == 0.0 || x.is_nan() { 1.0 } else { x }
}

/// `racingLineOffset`: the signed lateral offset (m) of a car at `track` from the racing line the AI drives.
pub fn racing_line_offset(line: &RacingLine, track: TrackProgressSample) -> f64 {
    let sample = sample_racing_line(line, track.u, 0.0, true);
    track.lateral_offset - clamp(sample.offset, -sample.half_width, sample.half_width)
}

/// `racingLineDistance`: [`racing_line_offset`] without its sign.
pub fn racing_line_distance(line: &RacingLine, track: TrackProgressSample) -> f64 {
    racing_line_offset(line, track).abs()
}

/// `quatFromAxisAngle([0, 1, 0], yaw)`.
pub fn yaw_rotation(yaw: f64) -> Quat {
    let half = yaw / 2.0;
    let scale = sin(half) / 1.0;
    [0.0 * scale, 1.0 * scale, 0.0 * scale, cos(half)]
}

/// The ground height under (x, z) the race places cars on, if it reports one (a non-finite height counts as none).
pub type GroundFn<'a> = dyn Fn(f64, f64) -> Option<f64> + 'a;

fn sample_ground_height(ground: Option<&GroundFn<'_>>, x: f64, z: f64) -> Option<f64> {
    ground
        .and_then(|ground| ground(x, z))
        .filter(|height| height.is_finite())
}

/// `linePlacement`: a car's pose at progress `u`, `lateral_offset` metres off the corridor centre or (`None`) on the
/// racing line, on the ground and facing along the line.
struct Placement {
    position: Vec3,
    forward: Vec3,
    yaw: f64,
    lateral_offset: f64,
}

fn line_placement(line: &RacingLine, u: f64, ground: Option<&GroundFn<'_>>, lateral_offset: Option<f64>) -> Placement {
    let sample = sample_racing_line(line, u, lateral_offset.unwrap_or(0.0), lateral_offset.is_none());
    let mut position = sample.position;
    let forward = sample.forward;
    position[1] = sample_ground_height(ground, position[0], position[2]).unwrap_or(position[1]);
    let length = hypot([forward[0], forward[2]]);
    let heading = if length > 0.0 {
        [forward[0] / length, 0.0, forward[2] / length]
    } else {
        [0.0, 0.0, 1.0]
    };
    Placement {
        position,
        forward: heading,
        yaw: atan2(heading[0], heading[2]),
        lateral_offset: lateral_offset.unwrap_or_else(|| clamp(sample.offset, -sample.half_width, sample.half_width)),
    }
}

/// A race setup the TypeScript constructor rejects, with its `RangeError` message.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RaceError(pub &'static str);

impl std::fmt::Display for RaceError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.0)
    }
}

impl std::error::Error for RaceError {}

/// `TrackProgressSample`: wrapped progress along the line and the signed lateral offset (m) from its centre.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TrackProgressSample {
    pub u: f64,
    pub lateral_offset: f64,
}

/// A race entrant (`RaceEntrant`).
#[derive(Clone, Debug, PartialEq)]
pub struct RaceEntrant {
    pub id: String,
    pub car_id: String,
    pub is_player: bool,
    /// OVERTAKE: the fastest (m/s) this car is placed rolling when recycled.
    pub top_speed: Option<f64>,
}

/// RULES.DAT's limits for the mode, each unlimited when absent.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct RuleLimits {
    pub min_cars: Option<f64>,
    pub max_cars: Option<f64>,
    pub max_laps: Option<f64>,
}

/// One OVERTAKE race's numbers (`OvertakeRules`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct OvertakeRules {
    pub time_limit: f64,
    pub required: f64,
    pub start_spacing: f64,
    pub race_spacing: f64,
    /// `OTMOD`: how hard the rivals block the player (`AiDriverOptions::overtake_block`).
    pub ai_mod: f64,
}

/// `RaceManagerOptions`. [`RaceOptions::new`] gives TypeScript's defaults for everything optional.
pub struct RaceOptions<'a> {
    pub line: RacingLine,
    pub entrants: Vec<RaceEntrant>,
    pub laps: f64,
    pub mode: RaceMode,
    pub rule: Option<RuleLimits>,
    pub ground: Option<Box<GroundFn<'a>>>,
    pub start_u: Option<f64>,
    /// Checkpoints as fractions of the lap measured forward from the finish line (default 0.3 and 0.65).
    pub checkpoints: Option<Vec<f64>>,
    pub intro_seconds: Option<f64>,
    pub countdown_step_seconds: Option<f64>,
    pub boost_charges_per_lap: Option<f64>,
    pub boost_duration: Option<f64>,
    pub overtake: Option<OvertakeRules>,
}

impl<'a> RaceOptions<'a> {
    pub fn new(line: RacingLine, entrants: Vec<RaceEntrant>, laps: f64, mode: RaceMode) -> Self {
        RaceOptions {
            line,
            entrants,
            laps,
            mode,
            rule: None,
            ground: None,
            start_u: None,
            checkpoints: None,
            intro_seconds: None,
            countdown_step_seconds: None,
            boost_charges_per_lap: None,
            boost_duration: None,
            overtake: None,
        }
    }
}

/// A grid slot (`GridPosition`).
#[derive(Clone, Debug, PartialEq)]
pub struct GridPosition {
    pub id: String,
    pub position: Vec3,
    pub forward: Vec3,
    pub rotation: Quat,
    pub track: TrackProgressSample,
    pub progress: f64,
}

/// What the race reads about a car each update (`RaceObservation`, with the parts of `CarTelemetryView` it uses).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RaceObservation<'a> {
    pub id: &'a str,
    pub forward: Vec3,
    pub speed: f64,
    pub track: TrackProgressSample,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RacePhase {
    Intro,
    Countdown,
    Racing,
    Finished,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OvertakeResult {
    Won,
    Lost,
}

/// A row of the standings (`RaceStanding`).
#[derive(Clone, Debug, PartialEq)]
pub struct RaceStanding {
    pub entrant: RaceEntrant,
    /// The entrant's grid slot (its index in the options' entrants).
    pub slot: usize,
    pub place: usize,
    pub progress: f64,
    pub lap: f64,
    pub completed_laps: f64,
    pub lap_time: f64,
    pub best_lap_time: Option<f64>,
    pub total_race_time: f64,
    pub finish_time: Option<f64>,
    pub wrong_way: bool,
    pub boost_charges: f64,
    pub boost_active: bool,
    pub eliminated_on_lap: Option<usize>,
}

/// An ELIMINATION cut (`RaceElimination`).
#[derive(Clone, Debug, PartialEq)]
pub struct RaceElimination {
    pub id: String,
    pub lap: usize,
    pub place: usize,
    pub is_player: bool,
}

/// OVERTAKE's clock, count and result (`OvertakeStatus`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct OvertakeStatus {
    pub time_limit: f64,
    pub time_left: f64,
    pub overtakes: u32,
    pub required: f64,
    pub result: Option<OvertakeResult>,
    pub recycles: u32,
}

/// OVERTAKE: a passed rival moved ahead of the field (`OvertakeRecycle`).
#[derive(Clone, Debug, PartialEq)]
pub struct OvertakeRecycle {
    pub id: String,
    pub u: f64,
    pub progress: f64,
    pub position: Vec3,
    pub forward: Vec3,
    pub yaw: f64,
    pub speed: f64,
}

/// RACELINE: the player's boost energy and line share (`RacelineStatus`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RacelineStatus {
    pub energy: f64,
    pub on_line: bool,
    pub lap_share: f64,
    pub last_lap_share: Option<f64>,
}

/// `CarControlOutput`: driving controls, as the AI and the player produce them.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CarControl {
    pub throttle: f64,
    pub brake: f64,
    pub steer: f64,
    pub handbrake: bool,
    pub boost: bool,
    pub power_multiplier: f64,
    /// 1 or -1.
    pub drive_direction: f64,
}

#[derive(Clone, Debug)]
struct EntrantState {
    entrant: RaceEntrant,
    slot: usize,
    u: f64,
    progress: f64,
    checkpoints_passed: usize,
    completed_laps: f64,
    lap_start: Option<f64>,
    best_lap_time: Option<f64>,
    finish_time: Option<f64>,
    wrong_way: bool,
    negative_time: f64,
    boost_charges: f64,
    boost_until: f64,
    eliminated_on_lap: Option<usize>,
    eliminated_place: Option<usize>,
    energy: f64,
    on_line: bool,
    lap_distance: f64,
    lap_line_distance: f64,
    last_lap_share: Option<f64>,
    speed: f64,
    pass_counted: bool,
}

/// `a - b || c`-style comparator chains: a difference that is 0 or NaN falls through to the next key.
fn by_difference(difference: f64) -> std::cmp::Ordering {
    if difference > 0.0 {
        std::cmp::Ordering::Greater
    } else if difference < 0.0 {
        std::cmp::Ordering::Less
    } else {
        std::cmp::Ordering::Equal
    }
}

/// `(a, b) => b.progress - a.progress || a.slot - b.slot`.
fn by_progress(a: &EntrantState, b: &EntrantState) -> std::cmp::Ordering {
    by_difference(b.progress - a.progress).then(a.slot.cmp(&b.slot))
}

/// The race rules (`RaceManager`).
pub struct RaceManager<'a> {
    line: RacingLine,
    laps: f64,
    mode: RaceMode,
    ground: Option<Box<GroundFn<'a>>>,
    grid: Vec<GridPosition>,
    states: Vec<EntrantState>,
    checkpoints: Vec<f64>,
    intro_seconds: f64,
    countdown_step: f64,
    boost_charges_per_lap: f64,
    boost_duration: f64,
    pre_race_time: f64,
    race_time: f64,
    post_race_time: f64,
    phase: RacePhase,
    frozen_standings: Option<Vec<RaceStanding>>,
    lap_crossings: Vec<Vec<usize>>,
    cut_laps: Vec<usize>,
    knocked_out: Vec<RaceElimination>,
    overtake_config: Option<OvertakeRules>,
    overtakes: u32,
    overtake_result: Option<OvertakeResult>,
    recycle_count: u32,
    pending_recycles: Vec<OvertakeRecycle>,
    replenished: Vec<usize>,
}

impl<'a> RaceManager<'a> {
    /// `new RaceManager(options)`: validates the setup and builds the grid.
    pub fn new(options: RaceOptions<'a>) -> Result<Self, RaceError> {
        validate_circuit(&options.line)?;
        let RaceOptions {
            line,
            entrants,
            laps,
            mode,
            rule,
            ground,
            start_u,
            checkpoints,
            intro_seconds,
            countdown_step_seconds,
            boost_charges_per_lap,
            boost_duration,
            overtake,
        } = options;
        let rule = rule.unwrap_or_default();
        let count = entrants.len() as f64;
        if laps.fract() != 0.0 || !laps.is_finite() || laps < 1.0 || laps > rule.max_laps.unwrap_or(f64::INFINITY) {
            return Err(RaceError("Invalid lap count"));
        }
        let players = entrants.iter().filter(|entrant| entrant.is_player).count();
        let unique = entrants
            .iter()
            .enumerate()
            .all(|(i, entrant)| entrants[..i].iter().all(|other| other.id != entrant.id));
        if count < rule.min_cars.unwrap_or(1.0)
            || count > rule.max_cars.unwrap_or(f64::INFINITY)
            || players != 1
            || !unique
        {
            return Err(RaceError(
                "A race needs unique entrants, exactly one player, and a field within the rule limits",
            ));
        }
        if mode == RaceMode::Elimination && (entrants.len() != ELIMINATION_CARS || laps != ELIMINATION_LAPS) {
            return Err(RaceError("An elimination race runs 6 cars over 3 laps"));
        }
        if mode == RaceMode::Raceline && entrants.len() != RACELINE_CARS {
            return Err(RaceError("A raceline race runs 6 cars"));
        }
        let mut overtake_config = None;
        if mode == RaceMode::Overtake {
            if entrants.len() != OVERTAKE_CARS {
                return Err(RaceError("An overtake race runs 6 cars"));
            }
            let Some(rules) = overtake.filter(|rules| {
                rules.time_limit > 0.0
                    && rules.required >= 1.0
                    && rules.start_spacing.is_finite()
                    && rules.race_spacing.is_finite()
            }) else {
                return Err(RaceError(
                    "An overtake race needs its time limit, required overtakes and spacings",
                ));
            };
            let max_start = OVERTAKE_MAX_GRID_SPREAD * line.length / (count - 1.0);
            overtake_config = Some(OvertakeRules {
                required: js_max(1.0, js_round(rules.required)),
                start_spacing: clamp(rules.start_spacing, js_min(OVERTAKE_MIN_SPACING, max_start), max_start),
                race_spacing: js_max(OVERTAKE_MIN_SPACING, rules.race_spacing),
                ..rules
            });
        }
        // `[...new Set(checkpoints)].sort((a, b) => a - b)`, then every one must lie strictly inside the lap.
        let mut unique_checkpoints: Vec<f64> = Vec::new();
        for checkpoint in checkpoints.unwrap_or_else(|| vec![0.3, 0.65]) {
            if !unique_checkpoints
                .iter()
                .any(|&seen| seen == checkpoint || (seen.is_nan() && checkpoint.is_nan()))
            {
                unique_checkpoints.push(checkpoint);
            }
        }
        if unique_checkpoints
            .iter()
            .any(|&checkpoint| !(checkpoint > 0.0 && checkpoint < 1.0))
        {
            return Err(RaceError("Lap checkpoints must be between zero and one"));
        }
        unique_checkpoints.sort_by(|a, b| a.total_cmp(b));
        let intro_seconds = js_max(0.0, intro_seconds.unwrap_or(2.0));
        let countdown_step = countdown_step_seconds.unwrap_or(1.0);
        if !intro_seconds.is_finite() || !countdown_step.is_finite() || countdown_step <= 0.0 {
            return Err(RaceError("Invalid intro or countdown duration"));
        }
        let boost_charges_per_lap = if mode == RaceMode::RacingBoost {
            js_max(0.0, boost_charges_per_lap.unwrap_or(1.0).floor())
        } else {
            0.0
        };
        let boost_duration = js_max(0.0, boost_duration.unwrap_or(4.0));
        let start = start_u.unwrap_or(0.0);
        if !wrap_track_progress(start).is_finite() {
            // TypeScript reads past the racing line's points here and throws a TypeError.
            return Err(RaceError("The start progress must be finite"));
        }
        let grid_spacing = js_min(9.0, line.length / (2.0 * count + 2.0));
        let mut rival_index = 0.0;
        let mut grid = Vec::with_capacity(entrants.len());
        let mut states = Vec::with_capacity(entrants.len());
        for (slot, entrant) in entrants.into_iter().enumerate() {
            let progress = if let Some(overtake) = &overtake_config {
                let ahead = if entrant.is_player {
                    0.0
                } else {
                    rival_index += 1.0;
                    rival_index * overtake.start_spacing
                };
                -(grid_spacing - ahead) / line.length
            } else {
                -(grid_spacing * (slot as f64 + 1.0)) / line.length
            };
            let u = wrap_track_progress(start + progress);
            let place = if overtake_config.is_some() {
                line_placement(&line, u, ground.as_deref(), None)
            } else {
                let sample = sample_racing_line(&line, u, 0.0, false);
                let side = if slot % 2 == 0 { -1.0 } else { 1.0 };
                let lateral_offset = side * js_min(1.8, js_max(0.0, sample.half_width - 1.0));
                line_placement(&line, u, ground.as_deref(), Some(lateral_offset))
            };
            let checkpoints_passed = unique_checkpoints
                .iter()
                .filter(|&&checkpoint| checkpoint <= progress)
                .count();
            grid.push(GridPosition {
                id: entrant.id.clone(),
                position: place.position,
                forward: place.forward,
                rotation: yaw_rotation(place.yaw),
                track: TrackProgressSample {
                    u,
                    lateral_offset: place.lateral_offset,
                },
                progress,
            });
            states.push(EntrantState {
                entrant,
                slot,
                u,
                progress,
                checkpoints_passed,
                completed_laps: 0.0,
                lap_start: None,
                best_lap_time: None,
                finish_time: None,
                wrong_way: false,
                negative_time: 0.0,
                boost_charges: boost_charges_per_lap,
                boost_until: 0.0,
                eliminated_on_lap: None,
                eliminated_place: None,
                energy: 0.0,
                on_line: false,
                lap_distance: 0.0,
                lap_line_distance: 0.0,
                last_lap_share: None,
                speed: 0.0,
                pass_counted: false,
            });
        }
        Ok(RaceManager {
            line,
            laps,
            mode,
            ground,
            grid,
            states,
            checkpoints: unique_checkpoints,
            intro_seconds,
            countdown_step,
            boost_charges_per_lap,
            boost_duration,
            pre_race_time: 0.0,
            race_time: 0.0,
            post_race_time: 0.0,
            phase: if intro_seconds == 0.0 {
                RacePhase::Countdown
            } else {
                RacePhase::Intro
            },
            frozen_standings: None,
            lap_crossings: Vec::new(),
            cut_laps: Vec::new(),
            knocked_out: Vec::new(),
            overtake_config,
            overtakes: 0,
            overtake_result: None,
            recycle_count: 0,
            pending_recycles: Vec::new(),
            replenished: Vec::new(),
        })
    }

    pub fn grid(&self) -> &[GridPosition] {
        &self.grid
    }

    pub fn line(&self) -> &RacingLine {
        &self.line
    }

    pub fn mode(&self) -> RaceMode {
        self.mode
    }

    pub fn phase(&self) -> RacePhase {
        self.phase
    }

    pub fn laps(&self) -> f64 {
        self.laps
    }

    /// The sorted, deduplicated checkpoints the race runs.
    pub fn checkpoints(&self) -> &[f64] {
        &self.checkpoints
    }

    pub fn can_move(&self) -> bool {
        matches!(self.phase, RacePhase::Racing | RacePhase::Finished)
    }

    pub fn elapsed_race_time(&self) -> f64 {
        self.race_time
    }

    pub fn phase_elapsed(&self) -> f64 {
        match self.phase {
            RacePhase::Intro => self.pre_race_time,
            RacePhase::Countdown => self.pre_race_time - self.intro_seconds,
            RacePhase::Racing => self.race_time,
            RacePhase::Finished => self.post_race_time,
        }
    }

    /// "3", "2", "1" through the countdown, "GO!" for the race's first 0.8 s.
    pub fn countdown_label(&self) -> Option<&'static str> {
        match self.phase {
            RacePhase::Countdown => {
                let step = js_min(2.0, (self.phase_elapsed() / self.countdown_step).floor());
                Some(["3", "2", "1"][step as usize])
            }
            RacePhase::Racing if self.race_time < GO_SECONDS => Some("GO!"),
            _ => None,
        }
    }

    /// The standings: frozen once the race finished, live before.
    pub fn standings(&self) -> Vec<RaceStanding> {
        self.frozen_standings
            .clone()
            .unwrap_or_else(|| self.snapshot_standings())
    }

    pub fn final_standings(&self) -> Option<&[RaceStanding]> {
        self.frozen_standings.as_deref()
    }

    /// ELIMINATION: every car knocked out so far, in the order the cuts removed them.
    pub fn eliminations(&self) -> &[RaceElimination] {
        &self.knocked_out
    }

    pub fn racing_count(&self) -> usize {
        self.states.len() - self.knocked_out.len()
    }

    pub fn overtake_rules(&self) -> Option<OvertakeRules> {
        self.overtake_config
    }

    pub fn overtake(&self) -> Option<OvertakeStatus> {
        let rules = self.overtake_config?;
        Some(OvertakeStatus {
            time_limit: rules.time_limit,
            time_left: js_max(0.0, rules.time_limit - self.race_time),
            overtakes: self.overtakes,
            required: rules.required,
            result: self.overtake_result,
            recycles: self.recycle_count,
        })
    }

    /// OVERTAKE: the rivals the last updates moved ahead, oldest first, each handed out once. The caller must place
    /// each car's body there before the next update.
    pub fn take_recycles(&mut self) -> Vec<OvertakeRecycle> {
        std::mem::take(&mut self.pending_recycles)
    }

    /// The entrants whose boost charges the last [`RaceManager::update`] refilled (`onBoostReplenished`), by grid
    /// slot, with [`RaceManager::boost_charges_per_lap`] charges each.
    pub fn replenished(&self) -> &[usize] {
        &self.replenished
    }

    pub fn boost_charges_per_lap(&self) -> f64 {
        self.boost_charges_per_lap
    }

    fn state(&self, id: &str) -> Option<&EntrantState> {
        self.states.iter().find(|state| state.entrant.id == id)
    }

    pub fn is_eliminated(&self, id: &str) -> bool {
        self.state(id).is_some_and(|state| state.eliminated_on_lap.is_some())
    }

    /// Start a burn for `id` (RACING_BOOST spends a charge, RACELINE a full bar); false when refused.
    pub fn try_boost(&mut self, id: &str) -> bool {
        if !self.can_start_boost(id) {
            return false;
        }
        let (mode, race_time, duration) = (self.mode, self.race_time, self.boost_duration);
        let state = self.states.iter_mut().find(|state| state.entrant.id == id).unwrap();
        if mode == RaceMode::Raceline {
            state.energy = 0.0;
        } else {
            state.boost_charges -= 1.0;
        }
        state.boost_until = race_time + duration;
        true
    }

    pub fn can_start_boost(&self, id: &str) -> bool {
        let Some(state) = self.state(id) else {
            return false;
        };
        if self.phase != RacePhase::Racing
            || state.finish_time.is_some()
            || state.boost_until > self.race_time
            || self.boost_duration == 0.0
        {
            return false;
        }
        if self.mode == RaceMode::Raceline {
            state.entrant.is_player && state.energy >= 1.0
        } else {
            state.boost_charges > 0.0
        }
    }

    /// RACELINE: the player's energy and line share (`None` in other modes and for AI cars).
    pub fn raceline(&self, id: &str) -> Option<RacelineStatus> {
        let state = self.state(id)?;
        if self.mode != RaceMode::Raceline || !state.entrant.is_player {
            return None;
        }
        Some(RacelineStatus {
            energy: state.energy,
            on_line: state.on_line,
            lap_share: if state.lap_distance > 0.0 {
                clamp(state.lap_line_distance / state.lap_distance, 0.0, 1.0)
            } else {
                0.0
            },
            last_lap_share: state.last_lap_share,
        })
    }

    /// The player's controls after finishing, easing into the AI's over 0.6 s.
    pub fn finish_control(&self, player: CarControl, ai: CarControl) -> CarControl {
        if self.phase != RacePhase::Finished {
            return player;
        }
        let t = clamp(self.post_race_time / TAKEOVER_SECONDS, 0.0, 1.0);
        if t == 1.0 {
            return ai;
        }
        let pedal = lerp(player.throttle - player.brake, ai.throttle - ai.brake, t);
        CarControl {
            throttle: js_max(0.0, pedal),
            brake: js_max(0.0, -pedal),
            steer: lerp(player.steer, ai.steer, t),
            power_multiplier: lerp(player.power_multiplier, ai.power_multiplier, t),
            boost: false,
            handbrake: if t < 0.5 { player.handbrake } else { ai.handbrake },
            drive_direction: if t < 0.5 {
                player.drive_direction
            } else {
                ai.drive_direction
            },
        }
    }

    /// Advance the race by `dt` seconds from this frame's observations of the cars.
    pub fn update(&mut self, dt: f64, observations: &[RaceObservation<'_>]) {
        self.replenished.clear();
        let mut elapsed = if dt.is_finite() { js_max(0.0, dt) } else { 0.0 };
        if self.phase == RacePhase::Finished {
            self.post_race_time += elapsed;
            return;
        }
        if !self.can_move() {
            let start_time = self.intro_seconds + self.countdown_step * 3.0;
            let advance = js_min(start_time - self.pre_race_time, elapsed);
            self.pre_race_time += advance;
            elapsed -= advance;
            if self.pre_race_time < start_time {
                self.phase = if self.pre_race_time < self.intro_seconds {
                    RacePhase::Intro
                } else {
                    RacePhase::Countdown
                };
                return;
            }
            self.phase = RacePhase::Racing;
        }
        if elapsed == 0.0 {
            return;
        }

        // Each car still racing with a finite observation (the last one with its id), in grid order.
        let mut steps: Vec<(usize, RaceObservation<'_>, f64)> = Vec::new();
        let mut fraction = 1.0;
        for (index, state) in self.states.iter().enumerate() {
            let Some(observation) = observations.iter().rev().find(|o| o.id == state.entrant.id) else {
                continue;
            };
            if state.finish_time.is_some() || state.eliminated_on_lap.is_some() || !observation.track.u.is_finite() {
                continue;
            }
            let delta = track_progress_delta(state.u, observation.track.u);
            steps.push((index, *observation, delta));
            let remaining = self.laps - state.progress;
            if self.overtake_config.is_none()
                && state.entrant.is_player
                && state.lap_start.is_some()
                && remaining > 0.0
                && delta >= remaining
            {
                fraction = remaining / delta;
            }
        }
        if let Some(rules) = self.overtake_config
            && self.race_time + elapsed > rules.time_limit
        {
            fraction = clamp((rules.time_limit - self.race_time) / elapsed, 0.0, 1.0);
        }
        let before: Option<Vec<f64>> = self
            .overtake_config
            .map(|_| self.states.iter().map(|state| state.progress).collect());
        let start_time = self.race_time;
        let racing_elapsed = elapsed * fraction;
        self.race_time += racing_elapsed;
        let mut replenished = Vec::new();
        let mut crossed = Vec::new();
        for &(index, observation, delta) in &steps {
            let advance = delta * fraction;
            let previous = self.states[index].progress;
            {
                let state = &mut self.states[index];
                state.u = wrap_track_progress(state.u + advance);
                state.progress += advance;
                state.speed = if observation.speed.is_finite() {
                    observation.speed
                } else {
                    0.0
                };
            }
            self.update_wrong_way(index, &observation, advance, racing_elapsed);
            let raceline_step = if self.mode == RaceMode::Raceline && self.states[index].entrant.is_player {
                Some(self.charge_raceline(index, &observation, advance, racing_elapsed))
            } else {
                None
            };
            if advance <= 0.0 {
                continue;
            }
            let crossing_time =
                |distance: f64| start_time + racing_elapsed * clamp((distance - previous) / advance, 0.0, 1.0);
            let checkpoints = &self.checkpoints;
            let state = &mut self.states[index];
            if state.lap_start.is_none() {
                if state.progress < 0.0 {
                    continue;
                }
                state.lap_start = Some(crossing_time(0.0));
            }
            let lap = state.completed_laps;
            // Advance ordered gates once per credited lap. Reversing preserves the gate cursor, and the next credited
            // finish line stays one full lap ahead.
            while state.checkpoints_passed < checkpoints.len() {
                let checkpoint = lap + checkpoints[state.checkpoints_passed];
                if previous > checkpoint || state.progress < checkpoint {
                    break;
                }
                state.checkpoints_passed += 1;
            }
            if state.checkpoints_passed != checkpoints.len() || state.progress < lap + 1.0 - 1e-12 {
                continue;
            }

            let finish = crossing_time(lap + 1.0);
            if let Some(step) = raceline_step {
                close_raceline_lap(state, previous, lap + 1.0, step);
            }
            let lap_time = finish - state.lap_start.unwrap();
            state.best_lap_time = Some(js_min(state.best_lap_time.unwrap_or(f64::INFINITY), lap_time));
            state.completed_laps += 1.0;
            state.checkpoints_passed = 0;
            state.lap_start = Some(finish);
            crossed.push(index);
            if state.completed_laps >= self.laps && self.overtake_config.is_none() {
                state.finish_time = Some(finish);
                state.progress = self.laps;
                state.wrong_way = false;
                state.boost_until = 0.0;
            } else {
                // A single frame may carry the car beyond the first gate of its new lap.
                while state.checkpoints_passed < checkpoints.len()
                    && state.progress >= state.completed_laps + checkpoints[state.checkpoints_passed]
                {
                    state.checkpoints_passed += 1;
                }
                if self.boost_charges_per_lap > 0.0 {
                    state.boost_charges = self.boost_charges_per_lap;
                    replenished.push(index);
                }
            }
        }
        let mut player_finished = steps.iter().any(|&(index, _, _)| {
            let state = &self.states[index];
            state.entrant.is_player && state.finish_time.is_some()
        });
        if self.mode == RaceMode::Elimination {
            self.apply_elimination_cuts(&crossed, player_finished);
        }
        if let Some(before) = before {
            player_finished = self.update_overtake(&before, &steps);
        }
        if player_finished
            || self
                .states
                .iter()
                .any(|state| state.entrant.is_player && state.eliminated_on_lap.is_some())
        {
            self.phase = RacePhase::Finished;
            self.post_race_time = elapsed - racing_elapsed;
            self.frozen_standings = Some(self.snapshot_standings());
        }
        self.replenished = replenished;
    }

    /// ELIMINATION: record this frame's lap crossings, then run every cut that is due, in lap order.
    fn apply_elimination_cuts(&mut self, crossed: &[usize], force: bool) {
        let mut ordered_crossed = crossed.to_vec();
        ordered_crossed.sort_by(|&a, &b| by_progress(&self.states[a], &self.states[b]));
        for index in ordered_crossed {
            let lap = self.states[index].completed_laps as usize - 1;
            if self.lap_crossings.len() <= lap {
                self.lap_crossings.resize(lap + 1, Vec::new());
            }
            self.lap_crossings[lap].push(index);
        }
        let mut lap = 1;
        while (lap as f64) < self.laps {
            if self.cut_laps.contains(&lap) {
                lap += 1;
                continue;
            }
            let racing: Vec<usize> = (0..self.states.len())
                .filter(|&i| self.states[i].eliminated_on_lap.is_none())
                .collect();
            let Some(keep) = racing.len().checked_sub(ELIMINATED_PER_LAP).filter(|&keep| keep >= 1) else {
                return;
            };
            let done: Vec<usize> = self
                .lap_crossings
                .get(lap - 1)
                .map(|crossings| {
                    crossings
                        .iter()
                        .copied()
                        .filter(|&i| self.states[i].eliminated_on_lap.is_none())
                        .collect()
                })
                .unwrap_or_default();
            if !force && done.len() < keep {
                return;
            }
            self.cut_laps.push(lap);
            // Cars that completed the lap rank ahead of those still on it, in crossing order, then progress and slot.
            let mut rest: Vec<usize> = racing.into_iter().filter(|i| !done.contains(i)).collect();
            rest.sort_by(|&a, &b| by_progress(&self.states[a], &self.states[b]));
            let ordered: Vec<usize> = done.into_iter().chain(rest).collect();
            for (offset, &index) in ordered[keep.min(ordered.len())..].iter().enumerate() {
                let state = &mut self.states[index];
                let place = keep + offset + 1;
                state.eliminated_on_lap = Some(lap);
                state.eliminated_place = Some(place);
                state.wrong_way = false;
                state.boost_until = 0.0;
                self.knocked_out.push(RaceElimination {
                    id: state.entrant.id.clone(),
                    lap,
                    place,
                    is_player: state.entrant.is_player,
                });
            }
            lap += 1;
        }
    }

    /// OVERTAKE: count this step's passes, settle the result, then recycle rivals. Returns whether the race is over.
    fn update_overtake(&mut self, before: &[f64], steps: &[(usize, RaceObservation<'_>, f64)]) -> bool {
        let rules = self.overtake_config.unwrap();
        let player = self.states.iter().position(|state| state.entrant.is_player).unwrap();
        let player_before = before[player];
        let player_progress = self.states[player].progress;
        let player_forward = steps.iter().any(|&(index, _, _)| index == player)
            && player_progress > player_before
            && !self.states[player].wrong_way;
        for (index, rival) in self.states.iter_mut().enumerate() {
            if index == player || rival.pass_counted || rival.wrong_way || !player_forward {
                continue;
            }
            if player_before <= before[index] && player_progress > rival.progress {
                rival.pass_counted = true;
                self.overtakes += 1;
            }
        }
        if f64::from(self.overtakes) >= rules.required {
            self.overtake_result = Some(OvertakeResult::Won);
            return true;
        }
        if self.race_time >= rules.time_limit - 1e-9 {
            self.overtake_result = Some(OvertakeResult::Lost);
            return true;
        }
        self.recycle_rivals(player);
        false
    }

    /// OVERTAKE: every rival 40 m or more behind the player, furthest back first, moves `race_spacing` metres ahead of
    /// the frontmost car, at that car's speed (capped at its own top speed), unless that is too far ahead of the player.
    fn recycle_rivals(&mut self, player: usize) {
        let rules = self.overtake_config.unwrap();
        let length = self.line.length;
        let behind = OVERTAKE_RECYCLE_BEHIND / length;
        let mut due: Vec<usize> = (0..self.states.len())
            .filter(|&i| i != player && self.states[player].progress - self.states[i].progress >= behind)
            .collect();
        due.sort_by(|&a, &b| {
            by_difference(self.states[a].progress - self.states[b].progress)
                .then(self.states[a].slot.cmp(&self.states[b].slot))
        });
        for rival in due {
            let mut front = None::<usize>;
            for i in (0..self.states.len()).filter(|&i| i != rival) {
                if front.is_none_or(|f| self.states[i].progress > self.states[f].progress) {
                    front = Some(i);
                }
            }
            let front = &self.states[front.unwrap()];
            let speed = js_min(
                front.speed,
                self.states[rival].entrant.top_speed.unwrap_or(f64::INFINITY),
            );
            let spacing = rules.race_spacing + js_max(0.0, front.speed - speed) * OVERTAKE_RECYCLE_HEADWAY;
            let progress = front.progress + spacing / length;
            if progress - self.states[player].progress > OVERTAKE_MAX_AHEAD {
                continue;
            }
            let race_time = self.race_time;
            let checkpoints = &self.checkpoints;
            let state = &mut self.states[rival];
            state.u = wrap_track_progress(state.u + (progress - state.progress));
            state.progress = progress;
            state.completed_laps = js_max(0.0, progress.floor());
            state.checkpoints_passed = if progress < 0.0 {
                0
            } else {
                checkpoints
                    .iter()
                    .filter(|&&checkpoint| state.completed_laps + checkpoint <= progress)
                    .count()
            };
            if state.lap_start.is_none() && progress >= 0.0 {
                state.lap_start = Some(race_time);
            }
            state.wrong_way = false;
            state.negative_time = 0.0;
            state.pass_counted = false;
            state.speed = speed;
            let u = state.u;
            let id = state.entrant.id.clone();
            self.recycle_count += 1;
            let place = line_placement(&self.line, u, self.ground.as_deref(), None);
            self.pending_recycles.push(OvertakeRecycle {
                id,
                u,
                progress,
                position: place.position,
                forward: place.forward,
                yaw: place.yaw,
                speed,
            });
        }
    }

    /// RACELINE: whether the player is on the line, the energy it charges, and the step's distance for the lap's share.
    fn charge_raceline(
        &mut self,
        index: usize,
        observation: &RaceObservation<'_>,
        advance: f64,
        dt: f64,
    ) -> RacelineStep {
        let on_line = observation.track.lateral_offset.is_finite()
            && racing_line_distance(&self.line, observation.track) <= RACELINE_TOLERANCE;
        let race_time = self.race_time;
        let state = &mut self.states[index];
        state.on_line = on_line;
        let forward = advance > 0.0 && !state.wrong_way && observation.speed >= RACELINE_MIN_SPEED;
        if on_line && forward && state.boost_until <= race_time {
            state.energy = js_min(1.0, state.energy + dt / RACELINE_CHARGE_SECONDS);
        }
        let distance = if advance > 0.0 {
            js_max(0.0, state.progress - js_max(0.0, state.progress - advance))
        } else {
            0.0
        };
        state.lap_distance += distance;
        if on_line {
            state.lap_line_distance += distance;
        }
        RacelineStep { on_line, distance }
    }

    fn update_wrong_way(&mut self, index: usize, observation: &RaceObservation<'_>, delta: f64, dt: f64) {
        let forward = sample_racing_line(&self.line, self.states[index].u, 0.0, false).forward;
        let car = observation.forward;
        let length = hypot([forward[0], forward[2]]) * hypot([car[0], car[2]]);
        let dot = if length > 0.0 {
            (forward[0] * car[0] + forward[2] * car[2]) / length
        } else {
            0.0
        };
        let moving = observation.speed > 1.0;
        let state = &mut self.states[index];
        state.negative_time = if moving && delta < -1e-5 {
            state.negative_time + dt
        } else {
            0.0
        };
        state.wrong_way = moving && (dot < -0.35 || state.negative_time >= 0.45);
    }

    fn snapshot_standings(&self) -> Vec<RaceStanding> {
        let mut out: Vec<&EntrantState> = self.states.iter().filter(|s| s.eliminated_place.is_some()).collect();
        out.sort_by_key(|state| state.eliminated_place);
        let mut racing: Vec<&EntrantState> = self.states.iter().filter(|s| s.eliminated_place.is_none()).collect();
        racing.sort_by(|a, b| {
            by_difference(a.finish_time.unwrap_or(f64::INFINITY) - b.finish_time.unwrap_or(f64::INFINITY))
                .then(by_difference(b.progress - a.progress))
                .then(a.slot.cmp(&b.slot))
        });
        racing
            .into_iter()
            .chain(out)
            .enumerate()
            .map(|(index, state)| RaceStanding {
                entrant: state.entrant.clone(),
                slot: state.slot,
                place: index + 1,
                progress: state.progress,
                completed_laps: state.completed_laps,
                lap: js_min(self.laps, state.completed_laps + 1.0),
                lap_time: match state.lap_start {
                    None => 0.0,
                    Some(start) => state.finish_time.unwrap_or(self.race_time) - start,
                },
                best_lap_time: state.best_lap_time,
                total_race_time: state.finish_time.unwrap_or(self.race_time),
                finish_time: state.finish_time,
                wrong_way: state.wrong_way,
                boost_charges: state.boost_charges,
                boost_active: state.boost_until > self.race_time,
                eliminated_on_lap: state.eliminated_on_lap,
            })
            .collect()
    }
}

#[derive(Clone, Copy, Debug)]
struct RacelineStep {
    on_line: bool,
    distance: f64,
}

/// RACELINE: split a step that crossed the finish line at `boundary` between the lap it closed and the next one.
fn close_raceline_lap(state: &mut EntrantState, previous: f64, boundary: f64, step: RacelineStep) {
    let after = clamp(state.progress - js_max(previous, boundary), 0.0, step.distance);
    let closed_distance = state.lap_distance - after;
    let closed_line = state.lap_line_distance - if step.on_line { after } else { 0.0 };
    state.last_lap_share = Some(if closed_distance > 0.0 {
        clamp(closed_line / closed_distance, 0.0, 1.0)
    } else {
        0.0
    });
    state.lap_distance = after;
    state.lap_line_distance = if step.on_line { after } else { 0.0 };
}

/// `Math.round`: halves round toward +Infinity, and -0 and values in [-0.5, -0] round to -0.
pub fn js_round(x: f64) -> f64 {
    if !x.is_finite() || x.fract() == 0.0 {
        return x;
    }
    let floor = x.floor();
    let rounded = if x - floor >= 0.5 { floor + 1.0 } else { floor };
    if rounded == 0.0 && x < 0.0 { -0.0 } else { rounded }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rounds_like_javascript() {
        assert_eq!(js_round(2.5), 3.0);
        assert_eq!(js_round(-2.5), -2.0);
        assert_eq!(js_round(0.49999999999999994), 0.0);
        assert!(js_round(-0.4).is_sign_negative());
        assert!(js_round(f64::NAN).is_nan());
    }

    #[test]
    fn groups_high_performance_with_performance() {
        assert_eq!(overtake_car_group(Some(" high_performance ")), "PERFORMANCE");
        assert_eq!(overtake_car_group(None), "");
    }
}
