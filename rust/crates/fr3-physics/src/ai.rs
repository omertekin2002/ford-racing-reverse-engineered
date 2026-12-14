//! The AI driver: `AiDriver` and `catchupPower` from `engine/src/game/aiDriver.ts`, and the car limits it plans with
//! (`measureAiCarLimits` from `engine/src/game/aiCarLimits.ts`).
//!
//! Each frame [`AiDriver::update`] reads the car, its place on the racing line and the other cars, and returns the
//! pedals, steering and boost: corner speeds planned from the line's curvature (and its crests), braking points for the
//! corners and the traffic ahead, lane changes to pass, pursuit steering with slide catching and an edge guard, and the
//! stall and blocked timers that back a stuck car out. Every number is computed in TypeScript's order with JavaScript's
//! `Math` semantics, so the controls match the TypeScript engine bit for bit; `tests/ai_oracle.rs` checks that.
// `!(x > 0)` is TypeScript's NaN-aware test, kept as written.
#![allow(clippy::neg_cmp_op_on_partial_ord)]

use fr3_formats::databases::{AiFields, RacingLine, ResolvedCarConfig};

use crate::js::{clamp, js_max, js_min, lerp, pow, sign};
use crate::jsmath::{atan2, expm1, hypot};
use crate::race::{CarControl, RaceError, RaceMode, TrackProgressSample, sample_racing_line, validate_circuit};
use crate::setup::VehicleOptions;
use crate::sim::{DrivingInput, Vehicle, VehicleError, wrap_angle};
use crate::track_spatial::{TrackSpatial, TrackSpatialOptions, track_progress_delta, wrap_track_progress};

type Vec3 = [f64; 3];

/// Forward track progress (m/s) above which a slow AI car counts as advancing rather than stalled.
const STALL_PROGRESS_RATE: f64 = 0.25;
/// Forward-vector rise (sine of pitch, ~5.7°) above which an AI car counts as facing uphill.
const CLIMBING_SLOPE: f64 = 0.1;
/// Stall patience for an uphill car inside its lane that is not advancing.
const CLIMBING_STALL_SECONDS: f64 = 6.0;
/// Uphill feed-forward: throttle per unit grade added to the AI pedal, and its upper bound.
const UPHILL_PEDAL_GAIN: f64 = 2.5;
const UPHILL_PEDAL_MAX: f64 = 0.6;
/// Braking deceleration and lateral grip (m/s²) the AI plans with for a car it knows nothing about, and the most it
/// plans with for any car.
const DEFAULT_PLANNED_DECELERATION: f64 = 8.0;
const DEFAULT_PLANNED_GRIP: f64 = 9.0;
/// Shares of a car's measured limits the AI plans braking points and corner speeds with.
const PLANNED_DECELERATION_SHARE: f64 = 0.6;
const PLANNED_GRIP_SHARE: f64 = 0.85;
/// The simulation's gravity (m/s²).
const GRAVITY: f64 = 12.7530002594;
/// Fastest sideways rate (m/s) at which the AI moves off the authored racing line to pass, or back onto it.
const LANE_CHANGE_SPEED: f64 = 1.5;
/// Seconds of closing speed on a car ahead within which the AI plans to pass it.
const PASS_CLOSING_SECONDS: f64 = 2.0;
/// Share of the road's speed under which following a car ahead counts as being held up by it.
const HELD_UP_SHARE: f64 = 0.8;
/// Clearance (m) the AI keeps between its body and the road edge.
const LANE_EDGE_MARGIN: f64 = 1.0;
/// Speed (m/s) above which the steering gain falls off as 1/speed.
const STEER_GAIN_FADE_SPEED: f64 = 38.0;
/// Extra counter-steer (full lock per radian) per radian of slip.
const SLIDE_COUNTER_STEER: f64 = 2.5;
/// The edge guard (issue #163): full lock per metre past the lane limit, the preview, and the speed it fades in from.
const EDGE_STEER_PER_METRE: f64 = 0.3;
const EDGE_PREVIEW_SECONDS: f64 = 0.5;
const EDGE_GUARD_FROM_SPEED: f64 = 25.0;
/// The edge guard stands down while another car is within this distance along the track.
const EDGE_GUARD_TRAFFIC_RANGE: f64 = 60.0;
/// Slip angle (rad) at which the AI starts lifting off the throttle, and the further slip over which it lifts fully.
const SLIDE_LIFT_START: f64 = 0.1;
const SLIDE_LIFT_RANGE: f64 = 0.2;
/// Speed (m/s) along the nose below which slip is not measured.
const SLIDE_MIN_SPEED: f64 = 3.0;
/// Issue #197: slip-rate damping for a car with a power multiplier above 1, its low-pass rate and its fade-in.
const BOOSTED_SLIP_DAMPING: f64 = 0.8;
const SLIP_RATE_RESPONSE: f64 = 20.0;
const SLIP_DAMPING_FROM: f64 = 0.03;
const SLIP_DAMPING_FULL: f64 = 0.08;
/// OVERTAKE blocking (issue #253), `overtakeBlockRange` and the rest: reimplementation choices, not byte-checked
/// against the game (see [`overtake_block_lane`]).
pub const OVERTAKE_BLOCK_RANGE: f64 = 30.0;
pub const OVERTAKE_BLOCK_FADE_LENGTH: f64 = 10.0;
pub const OVERTAKE_BLOCK_RELEASE_GAP: f64 = 2.0;
pub const OVERTAKE_BLOCK_RELEASE_RAMP: f64 = 4.0;
pub const OVERTAKE_BLOCK_CLOSING_MARGIN: f64 = 2.0;
pub const OVERTAKE_BLOCK_SIDE_GAP: f64 = 2.0;

/// The `GAMEDATA.DAT` difficulty values the AI reads (`GameDataDifficulty`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct AiDifficulty {
    pub line_variation: f64,
    pub overtake_clearance: f64,
    pub catchup_additional_power: f64,
    pub catchup_subtractive_power: f64,
    pub catchup_range_ahead: f64,
    pub catchup_range_behind: f64,
    pub catchup_start_fadeout: f64,
    pub catchup_stop_fadeout: f64,
    pub catchup_pack_spread: f64,
    pub car_base_difficulty_level: f64,
    pub car_difficulty_level_spread: f64,
}

impl From<&AiFields> for AiDifficulty {
    fn from(fields: &AiFields) -> Self {
        // Every field is set once parsed; a missing one reads as TypeScript's `undefined`, NaN in arithmetic.
        let n = |v: Option<f64>| v.unwrap_or(f64::NAN);
        AiDifficulty {
            line_variation: n(fields.difficulty_line_variation),
            overtake_clearance: n(fields.difficulty_overtake_clearance),
            catchup_additional_power: n(fields.catchup_additional_power),
            catchup_subtractive_power: n(fields.catchup_subtractive_power),
            catchup_range_ahead: n(fields.catchup_range_ahead),
            catchup_range_behind: n(fields.catchup_range_behind),
            catchup_start_fadeout: n(fields.catchup_start_fadeout),
            catchup_stop_fadeout: n(fields.catchup_stop_fadeout),
            catchup_pack_spread: n(fields.catchup_pack_spread),
            car_base_difficulty_level: n(fields.car_base_difficulty_level),
            car_difficulty_level_spread: n(fields.car_difficulty_level_spread),
        }
    }
}

/// `catchupPower`: a bounded power adjustment from the gap (m) to the reference racer, with a separate fading window
/// for cars ahead.
pub fn catchup_power(difficulty: &AiDifficulty, gap: f64, pack_slot: f64) -> f64 {
    let shifted_gap = gap - clamp(pack_slot, -1.0, 1.0) * js_max(0.0, difficulty.catchup_pack_spread);
    if shifted_gap <= 0.0 {
        let amount = clamp(-shifted_gap / js_max(0.001, difficulty.catchup_range_behind), 0.0, 1.0);
        return clamp(1.0 + difficulty.catchup_additional_power * amount, 0.0, 2.0);
    }
    let amount = clamp(shifted_gap / js_max(0.001, difficulty.catchup_range_ahead), 0.0, 1.0);
    let fade_start = js_max(0.0, difficulty.catchup_start_fadeout);
    let fade_stop = js_max(fade_start + 0.001, difficulty.catchup_stop_fadeout);
    let fade = 1.0 - clamp((shifted_gap - fade_start) / (fade_stop - fade_start), 0.0, 1.0);
    clamp(
        1.0 - difficulty.catchup_subtractive_power.abs() * amount * fade,
        0.0,
        2.0,
    )
}

/// What the AI reads about its own car (`CarTelemetryView`, without the rotation it does not use).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct CarTelemetry {
    pub position: Vec3,
    pub forward: Vec3,
    /// Speed magnitude in m/s.
    pub speed: f64,
    /// Surface-adjusted lateral acceleration capacity (m/s²).
    pub grip: Option<f64>,
    pub braking_deceleration: Option<f64>,
    pub blocked: bool,
    /// World velocity (m/s); with it the driver catches slides.
    pub velocity: Option<Vec3>,
}

/// Another car, as the AI sees it (`AiObstacle`).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct AiObstacle {
    pub u: f64,
    pub lateral_offset: f64,
    pub speed: Option<f64>,
    pub half_width: Option<f64>,
    pub half_length: Option<f64>,
}

/// One frame of input (`AiDriverFrame`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct AiFrame<'a> {
    pub car: CarTelemetry,
    pub track: TrackProgressSample,
    pub obstacles: &'a [AiObstacle],
    /// Signed gap to the reference racer in metres, positive when ahead.
    pub reference_gap: Option<f64>,
    pub boost_charges: Option<f64>,
    pub boost_active: bool,
    /// The player's car (also one of `obstacles`), for an OVERTAKE rival with `overtake_block` to defend against.
    pub player: Option<AiObstacle>,
}

/// A car's measured braking and cornering limits (`AiCarLimits`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct AiCarLimits {
    pub braking: f64,
    pub cornering: f64,
}

/// `AiDriverOptions`.
#[derive(Clone, Debug, PartialEq)]
pub struct AiDriverOptions {
    pub difficulty: AiDifficulty,
    /// Resolved track grip, top-speed and braking scales.
    pub track_scales: Option<[f64; 3]>,
    pub max_speed: Option<f64>,
    /// Stable position within the pack, in [-1, 1].
    pub pack_slot: Option<f64>,
    pub mode: Option<RaceMode>,
    pub half_width: Option<f64>,
    pub half_length: Option<f64>,
    pub car_limits: Option<AiCarLimits>,
    /// The ground height under each racing-line point (`TrackSpatial::line_heights`).
    pub line_heights: Option<Vec<f64>>,
    /// The car's own power multiplier (RACELINE's AI boost).
    pub power_multiplier: Option<f64>,
    /// OVERTAKE only: how hard this rival blocks the player (`OTMOD.DAT`), see [`overtake_block_lane`].
    pub overtake_block: Option<f64>,
}

impl AiDriverOptions {
    /// Options with TypeScript's defaults for everything but the difficulty.
    pub fn new(difficulty: AiDifficulty) -> Self {
        AiDriverOptions {
            difficulty,
            track_scales: None,
            max_speed: None,
            pack_slot: None,
            mode: None,
            half_width: None,
            half_length: None,
            car_limits: None,
            line_heights: None,
            power_multiplier: None,
            overtake_block: None,
        }
    }
}

/// `overtakeBlockLane`: the lane an OVERTAKE rival prefers with the player behind it. `preferred_lane` blended toward
/// the player's lateral offset (positive `strength`), or out to the side of the player it is already on, `clearance`
/// from it and never closer than it was (negative `strength`), by `|strength|` times the approach weight, capped at 1,
/// and kept within `lane_limit`. `behind` is how far the player's centre is behind the rival's along the line (m),
/// `length` both cars' half lengths. A `strength` of 0 (or NaN) returns `preferred_lane` as it is.
#[allow(clippy::too_many_arguments)]
pub fn overtake_block_lane(
    strength: f64,
    preferred_lane: f64,
    lane_limit: f64,
    behind: f64,
    length: f64,
    player_lateral_offset: f64,
    player_speed: f64,
    speed: f64,
    clearance: f64,
) -> f64 {
    if !(strength.abs() > 0.0) || !(behind > 0.0) || player_speed < speed - OVERTAKE_BLOCK_CLOSING_MARGIN {
        return preferred_lane;
    }
    let gap = behind - length;
    let release = clamp(
        (gap - OVERTAKE_BLOCK_RELEASE_GAP) / OVERTAKE_BLOCK_RELEASE_RAMP,
        0.0,
        1.0,
    );
    let fade = clamp((OVERTAKE_BLOCK_RANGE - gap) / OVERTAKE_BLOCK_FADE_LENGTH, 0.0, 1.0);
    let share = clamp(strength.abs() * release * fade, 0.0, 1.0);
    if !(share > 0.0) {
        return preferred_lane;
    }
    let mut goal = player_lateral_offset;
    if strength < 0.0 {
        let side = preferred_lane - player_lateral_offset;
        // The side it is on; dead level, the side toward the road's centre.
        let away = side > 0.0 || (!(side < 0.0) && !(player_lateral_offset > 0.0));
        goal = if away {
            js_max(preferred_lane, player_lateral_offset + clearance)
        } else {
            js_min(preferred_lane, player_lateral_offset - clearance)
        };
    }
    clamp(lerp(preferred_lane, goal, share), -lane_limit, lane_limit)
}

/// `AiDriver.besideClear`: whether moving from `from` to `to` keeps clear of every car beside this one (overlapping
/// it, or within `OVERTAKE_BLOCK_SIDE_GAP` of overlapping, along the track).
fn beside_clear(obstacles: &[Traffic], from: f64, to: f64) -> bool {
    let low = js_min(from, to);
    let high = js_max(from, to);
    obstacles.iter().all(|other| {
        !(other.distance.abs() < other.length + OVERTAKE_BLOCK_SIDE_GAP
            && (clamp(other.lateral_offset, low, high) - other.lateral_offset).abs() < other.min_clearance)
    })
}

/// `crestCurvatures`: how sharply the ground crests at each line point (1/m, 0 where flat or sagging).
fn crest_curvatures(line: &RacingLine, heights: Option<&[f64]>) -> Option<Vec<f64>> {
    let count = line.points.len();
    let heights = heights.filter(|h| h.len() == count)?;
    let spacing = line.length / count as f64;
    Some(
        (0..count)
            .map(|i| {
                let height = heights[i];
                let before = heights[(i + count - 1) % count];
                let after = heights[(i + 1) % count];
                let curvature = -(before - 2.0 * height + after) / (spacing * spacing);
                if curvature.is_finite() {
                    js_max(0.0, curvature)
                } else {
                    0.0
                }
            })
            .collect(),
    )
}

/// `array[index]` for a whole-number `index` computed in doubles (`undefined` → `None`).
#[inline]
fn at(values: &[f64], index: f64) -> Option<f64> {
    crate::js::element(values, index)
}

/// An obstacle with what `update` derives about it.
#[derive(Clone, Copy)]
struct Traffic {
    lateral_offset: f64,
    speed: Option<f64>,
    distance: f64,
    clearance: f64,
    min_clearance: f64,
    length: f64,
}

/// `[a, b].sort((x, y) => Math.abs(x - from) - Math.abs(y - from))` as V8 sorts two numbers (binary insertion: the
/// second goes first only when the comparator says it is strictly less).
#[inline]
fn sort_two_by_nearest(a: f64, b: f64, from: f64) -> [f64; 2] {
    if (b - from).abs() - (a - from).abs() < 0.0 {
        [b, a]
    } else {
        [a, b]
    }
}

/// The AI driver (`AiDriver`).
#[derive(Clone, Debug)]
pub struct AiDriver<'a> {
    line: &'a RacingLine,
    options: AiDriverOptions,
    crests: Option<Vec<f64>>,
    lane_offset: f64,
    lane_deviation: f64,
    steer: f64,
    pedal: f64,
    previous_error: Option<f64>,
    blocked_time: f64,
    stall_time: f64,
    reverse_time: f64,
    reverse_steer: f64,
    reverse_attempts: f64,
    last_u: Option<f64>,
    last_lateral_offset: Option<f64>,
    last_slip: Option<f64>,
    slip_rate: f64,
}

impl<'a> AiDriver<'a> {
    /// `new AiDriver(line, options)`.
    pub fn new(line: &'a RacingLine, options: AiDriverOptions) -> Result<Self, RaceError> {
        validate_circuit(line)?;
        let crests = crest_curvatures(line, options.line_heights.as_deref());
        Ok(AiDriver {
            line,
            options,
            crests,
            lane_offset: 0.0,
            lane_deviation: 0.0,
            steer: 0.0,
            pedal: 0.0,
            previous_error: None,
            blocked_time: 0.0,
            stall_time: 0.0,
            reverse_time: 0.0,
            reverse_steer: 0.0,
            reverse_attempts: 0.0,
            last_u: None,
            last_lateral_offset: None,
            last_slip: None,
            slip_rate: 0.0,
        })
    }

    pub fn options(&self) -> &AiDriverOptions {
        &self.options
    }

    /// `reset()`: forget everything learned about the car (after a recycle).
    pub fn reset(&mut self) {
        self.lane_offset = 0.0;
        self.lane_deviation = 0.0;
        self.steer = 0.0;
        self.pedal = 0.0;
        self.blocked_time = 0.0;
        self.stall_time = 0.0;
        self.reverse_time = 0.0;
        self.reverse_steer = 0.0;
        self.reverse_attempts = 0.0;
        self.previous_error = None;
        self.last_u = None;
        self.last_lateral_offset = None;
        self.last_slip = None;
        self.slip_rate = 0.0;
    }

    /// The driver's internal state, for the oracle (lane offset, lane deviation, steer, pedal, previous error,
    /// blocked, stall and reverse times, reverse steer and attempts, last u, last lateral offset, last slip, slip
    /// rate; NaN for an undefined value).
    pub fn internals(&self) -> [f64; 15] {
        let o = |v: Option<f64>| v.unwrap_or(f64::NAN);
        [
            self.lane_offset,
            self.lane_deviation,
            self.steer,
            self.pedal,
            o(self.previous_error),
            self.blocked_time,
            self.stall_time,
            self.reverse_time,
            self.reverse_steer,
            self.reverse_attempts,
            o(self.last_u),
            o(self.last_lateral_offset),
            o(self.last_slip),
            self.slip_rate,
            f64::from(u8::from(self.crests.is_some())),
        ]
    }

    /// `update(dt, frame)`: this frame's controls.
    pub fn update(&mut self, dt: f64, frame: &AiFrame<'_>) -> CarControl {
        let elapsed = if dt.is_finite() { js_max(0.0, dt) } else { 0.0 };
        let car = &frame.car;
        let track = frame.track;
        let speed = js_max(0.0, car.speed);
        let difficulty = self.options.difficulty;
        let pack_slot = clamp(self.options.pack_slot.unwrap_or(0.0), -1.0, 1.0);
        let power_multiplier = match frame.reference_gap {
            None => 1.0,
            Some(gap) => catchup_power(&difficulty, gap, pack_slot),
        };
        let [grip_scale, speed_scale, brake_scale] = self.options.track_scales.unwrap_or([1.0, 1.0, 1.0]);
        let skill = clamp(
            difficulty.car_base_difficulty_level + pack_slot * difficulty.car_difficulty_level_spread,
            0.0,
            1.0,
        );
        let limits = self.options.car_limits;
        let planned_grip = js_min(
            DEFAULT_PLANNED_GRIP,
            limits.map_or(f64::INFINITY, |l| l.cornering) * PLANNED_GRIP_SHARE,
        );
        let planned_deceleration = js_min(
            DEFAULT_PLANNED_DECELERATION,
            limits.map_or(f64::INFINITY, |l| l.braking) * PLANNED_DECELERATION_SHARE,
        );
        let grip = js_max(
            0.1,
            car.grip.unwrap_or(planned_grip) * grip_scale * lerp(0.8, 1.1, skill),
        );
        let deceleration = js_max(
            0.5,
            car.braking_deceleration.unwrap_or(planned_deceleration) * brake_scale
                + GRAVITY * js_min(0.0, car.forward[1]),
        );
        let top_speed = js_max(0.0, self.options.max_speed.unwrap_or(65.0) * speed_scale);
        let lookahead = clamp(5.0 + 0.55 * speed, 5.0, 55.0);
        let line = self.line;
        let horizon = js_min(
            line.length,
            js_max(lookahead, speed * speed / (2.0 * deceleration) + 5.0),
        );
        let points = &line.points;
        let count = points.len() as f64;
        let spacing = line.length / count;
        let sample_index = wrap_track_progress(track.u) * count;
        let base_index = sample_index.floor();
        let current_crest = match &self.crests {
            Some(crests) => lerp(
                at(crests, base_index % count).unwrap_or(f64::NAN),
                at(crests, (base_index + 1.0) % count).unwrap_or(f64::NAN),
                sample_index - base_index,
            ),
            None => 0.0,
        };
        let mut target_speed = corner_speed(
            sample_racing_line(line, track.u, 0.0, true).curvature_radius,
            grip,
            top_speed,
            Some(current_crest),
        );
        let mut index = base_index + 1.0;
        while index <= sample_index + horizon / spacing {
            let distance = (index - sample_index) * spacing;
            let i = (index % count) as usize;
            let crest = self.crests.as_ref().map(|c| c[i]);
            let corner = corner_speed(points[i].curvature_radius.abs(), grip, top_speed, crest);
            let braking_distance = js_max(0.0, distance - speed * 0.15);
            target_speed = js_min(
                target_speed,
                (pow(corner, 2.0) + 2.0 * deceleration * braking_distance).sqrt(),
            );
            index += 1.0;
        }

        let target_u = track.u + lookahead / line.length;
        let look = sample_racing_line(line, target_u, 0.0, true);
        let half_width = self.options.half_width.unwrap_or(1.0);
        let half_length = self.options.half_length.unwrap_or(2.2);
        let clearance = js_max(0.0, difficulty.overtake_clearance);
        let lane_limit = js_max(0.0, look.half_width - half_width - LANE_EDGE_MARGIN);
        let mut preferred_lane = clamp(
            look.offset + pack_slot * difficulty.line_variation,
            -lane_limit,
            lane_limit,
        );
        let obstacles: Vec<Traffic> = frame
            .obstacles
            .iter()
            .map(|obstacle| {
                let combined_half_width = half_width + obstacle.half_width.unwrap_or(1.0);
                Traffic {
                    lateral_offset: obstacle.lateral_offset,
                    speed: obstacle.speed,
                    distance: track_progress_delta(track.u, obstacle.u) * line.length,
                    clearance: combined_half_width + clearance,
                    min_clearance: combined_half_width + 0.4,
                    length: half_length + obstacle.half_length.unwrap_or(2.2),
                }
            })
            .collect();
        // OVERTAKE: defend against the player closing from behind, unless another car beside this one is in the way.
        let block = self.options.overtake_block.unwrap_or(0.0);
        if let Some(player) = frame.player
            && self.options.mode == Some(RaceMode::Overtake)
            && block.abs() > 0.0
        {
            let block_lane = overtake_block_lane(
                block,
                preferred_lane,
                lane_limit,
                -track_progress_delta(track.u, player.u) * line.length,
                half_length + player.half_length.unwrap_or(2.2),
                player.lateral_offset,
                player.speed.unwrap_or(0.0),
                speed,
                half_width + player.half_width.unwrap_or(1.0) + clearance,
            );
            if block_lane != preferred_lane && beside_clear(&obstacles, track.lateral_offset, block_lane) {
                preferred_lane = block_lane;
            }
        }
        // Pushed outside the lane (rubbing a barrier, say): aim back toward the centre.
        if lane_limit > 0.0 && track.lateral_offset.abs() > lane_limit {
            let recovery = clamp(
                (track.lateral_offset.abs() - lane_limit) / js_max(1.0, half_width * 2.0),
                0.0,
                1.0,
            );
            preferred_lane = lerp(preferred_lane, 0.0, recovery);
        }
        // A car ahead is worth pulling out for once this car closes on it, or once following it would hold this car
        // well under the speed the road allows.
        let worth_passing = |other: &Traffic| -> bool {
            let gap = other.distance - other.length;
            if gap > horizon {
                return false;
            }
            let other_speed = js_max(0.0, other.speed.unwrap_or(0.0));
            let closing = js_max(0.0, speed - other_speed);
            if gap
                <= js_max(
                    lookahead,
                    (speed * speed - other_speed * other_speed) / (2.0 * deceleration) + closing * PASS_CLOSING_SECONDS,
                )
            {
                return true;
            }
            let following = (pow(other_speed, 2.0) + 2.0 * deceleration * js_max(0.0, gap - 3.0 - speed * 0.3)).sqrt();
            following < HELD_UP_SHARE * target_speed
        };
        let mut target_lane = preferred_lane;
        let mut passing_leader = false;
        // `.filter(...).sort((a, b) => a.distance - a.length - (b.distance - b.length))[0]`: the stable sort's first
        // element is the first candidate with the smallest key.
        let mut leader: Option<Traffic> = None;
        for other in &obstacles {
            if other.distance > -other.length * 0.5
                && worth_passing(other)
                && (other.lateral_offset - preferred_lane).abs() < other.clearance
                && leader.is_none_or(|l| other.distance - other.length - (l.distance - l.length) < 0.0)
            {
                leader = Some(*other);
            }
        }
        if let Some(leader) = leader {
            let pass_horizon = js_max(leader.distance + leader.length + 12.0, lookahead);
            let is_clear = |lane: f64, use_min: bool| {
                obstacles.iter().all(|other| {
                    other.distance < -other.length - speed * 0.4
                        || other.distance > pass_horizon + other.length
                        || (lane - other.lateral_offset).abs()
                            >= if use_min { other.min_clearance } else { other.clearance }
                })
            };
            let preferred_pass = sort_two_by_nearest(
                leader.lateral_offset - leader.clearance,
                leader.lateral_offset + leader.clearance,
                track.lateral_offset,
            )
            .into_iter()
            .find(|&lane| lane.abs() <= lane_limit && is_clear(lane, false));
            let tight_pass = preferred_pass.or_else(|| {
                sort_two_by_nearest(
                    clamp(leader.lateral_offset - leader.clearance, -lane_limit, lane_limit),
                    clamp(leader.lateral_offset + leader.clearance, -lane_limit, lane_limit),
                    track.lateral_offset,
                )
                .into_iter()
                .find(|&lane| lane.abs() <= lane_limit && is_clear(lane, true))
            });
            if let Some(lane) = tight_pass {
                target_lane = lane;
                passing_leader = true;
            }
        }

        // Brake for traffic in the lane this car occupies or crosses while changing lanes.
        let mut pinned_behind_stopped = false;
        for other in &obstacles {
            if other.distance <= other.length * 0.4 || other.distance > horizon + other.length {
                continue;
            }
            let other_speed = other.speed.unwrap_or(0.0);
            let passing_cleanly = (target_lane - other.lateral_offset).abs() >= other.min_clearance;
            if passing_cleanly {
                if (track.lateral_offset - other.lateral_offset).abs() >= other.min_clearance {
                    continue;
                }
                let safe_distance = js_max(0.0, other.distance - other.length - 1.5 - speed * 0.2);
                let braked = (pow(js_max(0.0, other_speed), 2.0) + 2.0 * deceleration * safe_distance).sqrt();
                // Keep enough manoeuvring speed to steer out of the blocked lane instead of deadlocking at 0 m/s.
                let floor = if other.distance > other.length + 0.5 {
                    js_min(target_speed, 5.0)
                } else {
                    0.0
                };
                target_speed = js_min(target_speed, js_max(braked, floor));
            } else {
                let lane_min = js_min(track.lateral_offset, target_lane);
                let lane_max = js_max(track.lateral_offset, target_lane);
                if (clamp(other.lateral_offset, lane_min, lane_max) - other.lateral_offset).abs() >= other.clearance {
                    continue;
                }
                let safe_distance = js_max(0.0, other.distance - other.length - 3.0 - speed * 0.3);
                target_speed = js_min(
                    target_speed,
                    (pow(js_max(0.0, other_speed), 2.0) + 2.0 * deceleration * safe_distance).sqrt(),
                );
            }
            if other.distance < other.length + 2.5
                && (track.lateral_offset - other.lateral_offset).abs() < other.min_clearance
                && other_speed < 1.5
            {
                pinned_behind_stopped = true;
            }
        }

        let lane_rate = if leader.is_some() { 8.0 } else { 4.0 };
        let authored_lane = clamp(look.offset, -lane_limit, lane_limit);
        let deviation_step = lerp(
            self.lane_deviation,
            target_lane - authored_lane,
            -expm1(-lane_rate * elapsed),
        ) - self.lane_deviation;
        let max_lane_step = LANE_CHANGE_SPEED * elapsed;
        self.lane_deviation += clamp(deviation_step, -max_lane_step, max_lane_step);
        self.lane_offset = clamp(authored_lane + self.lane_deviation, -lane_limit, lane_limit);
        let steer_lookahead = match leader {
            Some(leader) if passing_leader && leader.distance > 0.0 => {
                js_min(lookahead, js_max(6.0, leader.distance * 0.75))
            }
            _ => lookahead,
        };
        let target =
            sample_racing_line(line, track.u + steer_lookahead / line.length, self.lane_offset, false).position;
        let dx = target[0] - car.position[0];
        let dz = target[2] - car.position[2];
        let heading = atan2(car.forward[0], car.forward[2]);
        let error = if hypot([dx, dz]) > 1e-6 {
            wrap_angle(atan2(dx, dz) - heading)
        } else {
            0.0
        };
        let derivative = match self.previous_error {
            Some(previous) if elapsed > 0.0 => clamp(wrap_angle(error - previous) / elapsed, -4.0, 4.0),
            _ => 0.0,
        };
        self.previous_error = Some(error);
        let steer_gain = 1.6 * STEER_GAIN_FADE_SPEED / js_max(speed, STEER_GAIN_FADE_SPEED);
        let slip = slip_angle(car);
        let course_error = error - slip;
        let traffic_near = obstacles
            .iter()
            .any(|other| other.distance.abs() < EDGE_GUARD_TRAFFIC_RANGE);
        let mut steer_command = steer_gain * course_error
            + 0.08 * derivative
            + SLIDE_COUNTER_STEER * slip
            + self.edge_steer(car, track, look.lateral, lane_limit, elapsed, traffic_near);
        let slip_rate = self.update_slip_rate(slip, elapsed);
        if self.options.power_multiplier.unwrap_or(1.0) > 1.0 {
            steer_command += BOOSTED_SLIP_DAMPING
                * slip_rate
                * clamp(
                    (slip.abs() - SLIP_DAMPING_FROM) / (SLIP_DAMPING_FULL - SLIP_DAMPING_FROM),
                    0.0,
                    1.0,
                );
        }
        self.steer = lerp(self.steer, clamp(steer_command, -1.0, 1.0), -expm1(-10.0 * elapsed));

        let aligned_speed = target_speed * lerp(1.0, 0.32, clamp(error.abs() / 1.3, 0.0, 1.0));
        let speed_error = aligned_speed - speed;
        // Uphill gravity feed-forward: holding a crawl on a steep grade needs throttle just to stay put.
        let grade = js_max(0.0, car.forward[1]);
        let hold_pedal = if aligned_speed > 0.5 {
            clamp(grade * UPHILL_PEDAL_GAIN, 0.0, UPHILL_PEDAL_MAX)
        } else {
            0.0
        };
        let requested_pedal = clamp(
            speed_error / if speed_error < 0.0 { 6.0 } else { 10.0 }
                + if speed_error > -2.0 { hold_pedal } else { 0.0 },
            -1.0,
            1.0,
        );
        let progress_meters = match self.last_u {
            None => speed * elapsed,
            Some(last) => track_progress_delta(last, track.u) * line.length,
        };
        self.last_u = Some(track.u);

        if self.reverse_time > 0.0 {
            self.reverse_time = js_max(0.0, self.reverse_time - elapsed);
            if self.reverse_time > 0.0 {
                return self.reverse_control(power_multiplier);
            }
            self.blocked_time = 0.0;
            self.stall_time = 0.0;
        } else {
            // A slow car still gaining ground is not stuck; forward track progress tells crawling from pinning.
            let advancing = elapsed > 0.0 && progress_meters > STALL_PROGRESS_RATE * elapsed;
            let climbing = car.forward[1] > CLIMBING_SLOPE
                && !pinned_behind_stopped
                && track.lateral_offset.abs() <= js_max(lane_limit, 0.5);
            let hold_blocked = (car.blocked || pinned_behind_stopped) && speed < 1.5 && !advancing;
            self.blocked_time = if hold_blocked {
                self.blocked_time + elapsed
            } else if advancing {
                0.0
            } else {
                js_max(0.0, self.blocked_time - elapsed)
            };
            let wants_forward = requested_pedal > 0.15 && target_speed > 2.5;
            let stalled = wants_forward
                && !advancing
                && (speed < 1.8 || (speed < 3.5 && elapsed > 0.0 && progress_meters < 0.45 * elapsed));
            if stalled {
                self.stall_time += elapsed;
            } else if speed > 4.0 || (elapsed > 0.0 && progress_meters > elapsed) {
                self.stall_time = 0.0;
                self.reverse_attempts = 0.0;
            } else {
                self.stall_time = js_max(0.0, self.stall_time - elapsed * 0.5);
            }
            let patience = if climbing { CLIMBING_STALL_SECONDS } else { 2.0 };
            if self.blocked_time > patience || self.stall_time > patience {
                self.blocked_time = 0.0;
                self.stall_time = 0.0;
                self.reverse_time = js_min(1.8, 1.1 + self.reverse_attempts * 0.25);
                self.reverse_attempts += 1.0;
                self.reverse_steer = if error.abs() > 0.15 {
                    if error >= 0.0 { -0.75 } else { 0.75 }
                } else if track.lateral_offset.abs() > 0.5 {
                    if track.lateral_offset >= 0.0 { 0.7 } else { -0.7 }
                } else if self.reverse_attempts % 2.0 == 1.0 {
                    -0.65
                } else {
                    0.65
                };
                self.pedal = 0.0;
                return self.reverse_control(power_multiplier);
            }
        }

        // Lift as the tail steps out, but never below the uphill hold pedal.
        let lift = clamp(1.0 - (slip.abs() - SLIDE_LIFT_START) / SLIDE_LIFT_RANGE, 0.0, 1.0);
        let slide_pedal = if requested_pedal > 0.0 {
            js_max(requested_pedal * lift, js_min(requested_pedal, hold_pedal))
        } else {
            requested_pedal
        };
        let rate = if slide_pedal < self.pedal { 12.0 } else { 5.0 };
        self.pedal = lerp(self.pedal, slide_pedal, -expm1(-rate * elapsed));
        let boost = self.options.mode == Some(RaceMode::RacingBoost)
            && frame.boost_charges.unwrap_or(0.0) > 0.0
            && !frame.boost_active
            && speed > 14.0
            && aligned_speed > speed + 6.0
            && self.pedal > 0.65
            && self.steer.abs() < 0.2
            && leader.is_none();
        CarControl {
            throttle: js_max(0.0, self.pedal),
            brake: js_max(0.0, -self.pedal),
            steer: self.steer,
            handbrake: false,
            boost,
            power_multiplier,
            drive_direction: 1.0,
        }
    }

    /// `updateSlipRate`: the low-passed rate of change of the slip angle (rad/s).
    fn update_slip_rate(&mut self, slip: f64, elapsed: f64) -> f64 {
        let raw = match self.last_slip {
            Some(last) if elapsed > 0.0 => clamp((slip - last) / elapsed, -4.0, 4.0),
            _ => 0.0,
        };
        self.last_slip = Some(slip);
        self.slip_rate = lerp(self.slip_rate, raw, -expm1(-SLIP_RATE_RESPONSE * elapsed));
        self.slip_rate
    }

    /// `edgeSteer`: steering back toward the road's centre while the car drifts outward past its lane limit.
    fn edge_steer(
        &mut self,
        car: &CarTelemetry,
        track: TrackProgressSample,
        look_lateral: Vec3,
        lane_limit: f64,
        elapsed: f64,
        traffic_near: bool,
    ) -> f64 {
        let previous = self.last_lateral_offset;
        self.last_lateral_offset = Some(track.lateral_offset);
        let Some(previous) = previous else { return 0.0 };
        if !(elapsed > 0.0) || traffic_near {
            return 0.0;
        }
        let side = sign(track.lateral_offset);
        let outward_rate = (track.lateral_offset - previous) / elapsed * side;
        if !(outward_rate > 0.0) || !((track.lateral_offset - self.lane_offset) * side > 0.0) {
            return 0.0;
        }
        let excess = track.lateral_offset.abs() + outward_rate * EDGE_PREVIEW_SECONDS - lane_limit;
        if !(excess > 0.0) {
            return 0.0;
        }
        let turn = sign(car.forward[2] * look_lateral[0] - car.forward[0] * look_lateral[2]);
        let fade = clamp(
            (car.speed - EDGE_GUARD_FROM_SPEED) / (STEER_GAIN_FADE_SPEED - EDGE_GUARD_FROM_SPEED),
            0.0,
            1.0,
        );
        -side * turn * EDGE_STEER_PER_METRE * excess * fade
    }

    fn reverse_control(&self, power_multiplier: f64) -> CarControl {
        CarControl {
            throttle: 0.65,
            brake: 0.0,
            steer: self.reverse_steer,
            handbrake: false,
            boost: false,
            power_multiplier,
            drive_direction: -1.0,
        }
    }
}

/// `cornerSpeed`: the speed a corner of `radius` allows with `grip`, less over a crest of curvature `crest` (`None`
/// is TypeScript's default of 0).
fn corner_speed(radius: f64, grip: f64, top_speed: f64, crest: Option<f64>) -> f64 {
    if !(radius > 0.0) {
        return top_speed;
    }
    let grip_radius = grip * radius;
    let crest = crest.unwrap_or(0.0);
    js_min(
        top_speed,
        (grip_radius / (1.0 + grip_radius * js_max(0.0, crest) / GRAVITY)).sqrt(),
    )
}

/// `slipAngle`: the signed angle from the nose to the direction of travel; 0 without a velocity, below
/// [`SLIDE_MIN_SPEED`] along the nose, rolling backwards, or facing up a steep grade.
fn slip_angle(car: &CarTelemetry) -> f64 {
    let Some(v) = car.velocity else { return 0.0 };
    if car.forward[1] > CLIMBING_SLOPE {
        return 0.0;
    }
    let length = hypot([car.forward[0], car.forward[2]]);
    if !(length > 1e-6) {
        return 0.0;
    }
    let fx = car.forward[0] / length;
    let fz = car.forward[2] / length;
    let along = v[0] * fx + v[2] * fz;
    if along > SLIDE_MIN_SPEED {
        atan2(v[0] * fz - v[2] * fx, along)
    } else {
        0.0
    }
}

// ---- measureAiCarLimits (aiCarLimits.ts) ----

const LIMITS_DT: f64 = 1.0 / 60.0;
const BRAKE_ENTRY_MPS: f64 = 28.0;
const BRAKE_FROM_MPS: f64 = 25.0;
const BRAKE_TO_MPS: f64 = 12.0;
const SKIDPAD_MPS: f64 = 16.0;
const SKIDPAD_RAMP_SECONDS: f64 = 4.0;
const PHASE_LIMIT_SECONDS: f64 = 30.0;
const ROAD_HALF_LENGTH: f64 = 3000.0;

/// aiCarLimits.ts's `road()`: a straight, level, 2 km-wide road with no geometry.
pub fn limits_road() -> TrackSpatial {
    use fr3_formats::databases::RacingLinePoint;
    let point = |z: f64| RacingLinePoint {
        position: [0.0, 0.0, z],
        lateral: [1.0, 0.0, 0.0],
        forward: [0.0, 0.0, 1.0],
        width: 2000.0,
        offset: 0.0,
        curvature_radius: 0.0,
    };
    let line = RacingLine {
        version: 1.0,
        creation_date: String::new(),
        timestamp: 0.0,
        scene_name: String::new(),
        tolerance: 0.0,
        reverse: false,
        length: 2.0 * ROAD_HALF_LENGTH,
        edge_modifier: 1.0,
        points: vec![point(-ROAD_HALF_LENGTH), point(ROAD_HALF_LENGTH)],
        pit_lane: None,
        garage_line: None,
        flying_lap_start_interpolant: 0.0,
        metadata: Default::default(),
    };
    TrackSpatial::new(&[], None, &line, TrackSpatialOptions::default())
}

fn start_car(config: &ResolvedCarConfig<'_>, road: &TrackSpatial) -> Result<Vehicle, VehicleError> {
    let options = VehicleOptions {
        automatic: Some(true),
        ..VehicleOptions::default()
    };
    Vehicle::new(config, options, road, [0.0, 0.5, 50.0 - ROAD_HALF_LENGTH], 0.0)
}

/// `measureBraking`: the full-pedal stop's deceleration, or `None` when the car cannot reach the entry speed.
fn measure_braking(config: &ResolvedCarConfig<'_>, road: &TrackSpatial) -> Result<Option<f64>, VehicleError> {
    let mut car = start_car(config, road)?;
    let mut braking = false;
    let mut from: Option<f64> = None;
    let mut time = 0.0;
    while time < 2.0 * PHASE_LIMIT_SECONDS {
        let speed = car.state.speed_mps;
        if !braking {
            if time > PHASE_LIMIT_SECONDS {
                return Ok(None);
            }
            braking = speed >= BRAKE_ENTRY_MPS;
        }
        let input = if braking {
            DrivingInput {
                brake: 1.0,
                ..DrivingInput::default()
            }
        } else {
            DrivingInput {
                throttle: 1.0,
                ..DrivingInput::default()
            }
        };
        car.step(road, LIMITS_DT, &input);
        if braking {
            let after = car.state.speed_mps;
            if from.is_none() && after <= BRAKE_FROM_MPS {
                from = Some(time);
            }
            if let Some(from) = from
                && after <= BRAKE_TO_MPS
            {
                return Ok(Some((BRAKE_FROM_MPS - BRAKE_TO_MPS) / js_max(LIMITS_DT, time - from)));
            }
        }
        time += LIMITS_DT;
    }
    Ok(None)
}

/// `measureCornering`: the peak lateral acceleration while the steering winds on at a held speed.
fn measure_cornering(config: &ResolvedCarConfig<'_>, road: &TrackSpatial) -> Result<Option<f64>, VehicleError> {
    let mut car = start_car(config, road)?;
    let mut steer: f64 = 0.0;
    let mut peak = 0.0;
    let mut reached = false;
    let mut time = 0.0;
    while time < PHASE_LIMIT_SECONDS + SKIDPAD_RAMP_SECONDS {
        let speed = car.state.speed_mps;
        if !reached && time > PHASE_LIMIT_SECONDS {
            return Ok(None);
        }
        reached = reached || speed >= SKIDPAD_MPS;
        if reached {
            steer = js_min(1.0, steer + LIMITS_DT / SKIDPAD_RAMP_SECONDS);
        }
        let error = SKIDPAD_MPS - speed;
        let input = DrivingInput {
            throttle: if reached {
                js_max(0.0, js_min(1.0, 0.5 + error / 2.0))
            } else {
                1.0
            },
            brake: if error < -1.0 { js_min(1.0, -error / 5.0) } else { 0.0 },
            steer,
            is_analog_steer: true,
            ..DrivingInput::default()
        };
        car.step(road, LIMITS_DT, &input);
        if reached {
            let v = car.state.linear_velocity;
            let horizontal = hypot([v[0], v[2]]);
            if horizontal > SKIDPAD_MPS * 0.6 {
                peak = js_max(peak, (horizontal * car.state.angular_velocity[1]).abs());
            }
            if steer >= 1.0 {
                break;
            }
        }
        time += LIMITS_DT;
    }
    Ok(if reached && peak > 0.0 { Some(peak) } else { None })
}

/// `measureAiCarLimits(config)` on `road` ([`limits_road`]): the car's braking and cornering limits, or `None` when it
/// could not finish the runs. TypeScript caches the result per car id; callers that race several cars of one model
/// can cache it the same way.
pub fn measure_ai_car_limits(
    config: &ResolvedCarConfig<'_>,
    road: &TrackSpatial,
) -> Result<Option<AiCarLimits>, VehicleError> {
    let braking = measure_braking(config, road)?;
    let cornering = measure_cornering(config, road)?;
    Ok(match (braking, cornering) {
        (Some(braking), Some(cornering)) if braking.is_finite() && cornering.is_finite() => {
            Some(AiCarLimits { braking, cornering })
        }
        _ => None,
    })
}
